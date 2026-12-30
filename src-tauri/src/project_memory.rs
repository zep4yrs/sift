//! Suggest a previous destination using only successful, manually confirmed
//! moves. No directory crawling, extra file reads, or new automatic permissions.
use crate::{guard, model::*, recognition, store::Store};
use anyhow::{ensure, Result};
use std::{collections::HashMap, path::Path};

#[derive(Default)]
pub(crate) struct Suggestions {
    history: Option<HashMap<Scope, Pattern>>,
    nearby: HashMap<String, Vec<String>>,
}

type Scope = (String, String, String);
fn scope_id(scope: &Scope) -> String {
    let input = format!("{}\0{}\0{}", scope.0, scope.1, scope.2);
    blake3::hash(input.as_bytes()).to_hex().to_string()
}
#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Habit {
    pub id: String,
    pub project: String,
    pub source: std::path::PathBuf,
    pub extension: String,
    pub target: std::path::PathBuf,
    pub count: usize,
    pub split: bool,
    pub style: Option<ReportStyle>,
}

struct Pattern {
    source: std::path::PathBuf,
    project: String,
    dest: Binding,
    count: usize,
    split: bool,
    style: Option<ReportStyle>,
}

pub(crate) struct Destination {
    pub project: String,
    pub folder: String,
    pub reason: String,
    pub pinned: Option<Binding>,
}

impl Suggestions {
    fn load(&mut self, db: &Store) -> Result<()> {
        if self.history.is_some() {
            return Ok(());
        }
        let mut map = HashMap::new();
        let cutoffs: HashMap<String, i64> = db.get("habit_cutoffs")?.unwrap_or_default();
        for (rowid, rec) in db.project_records()? {
            let e = &rec.entry;
            if e.directory || e.automatic || e.status != "moved" || e.project.is_empty() {
                continue;
            }
            let (Some(src), Some(dest)) = (e.source.parent(), e.destination.parent()) else {
                continue;
            };
            let Some(binding) = rec.parents.iter().find(|b| key(&b.path) == key(dest)) else {
                continue;
            };
            let k = (
                key(src),
                extension(&e.source),
                recognition::compact(&e.project),
            );
            if !cutoffs.is_empty()
                && cutoffs
                    .get(&scope_id(&k))
                    .is_some_and(|&limit| rowid <= limit)
            {
                continue;
            }
            let style = recognition::annual::infer_style(&e.destination, &e.project);
            let row = map.entry(k).or_insert_with(|| Pattern {
                project: e.project.clone(),
                source: src.to_owned(),
                dest: binding.clone(),
                count: 0,
                split: false,
                style,
            });
            row.split |= key(&row.dest.path) != key(dest) || row.dest.object != binding.object;
            if row.style != style {
                row.style = None;
            }
            row.count += 1;
        }
        self.history = Some(map);
        Ok(())
    }
    fn recall(&mut self, db: &Store, item: &Item) -> Result<Option<&Pattern>> {
        let Some(source) = item.from.parent() else {
            return Ok(None);
        };
        self.load(db)?;
        let index = self.history.as_ref().unwrap();
        if index.is_empty() {
            return Ok(None);
        }
        let terms = if item.insight.bundle.is_empty() {
            recognition::project_terms(&item.from, &item.insight)
        } else {
            vec![recognition::compact(&item.insight.bundle)]
        };
        let mut hits = terms.into_iter().filter_map(|name| {
            index
                .get(&(key(source), extension(&item.from), name))
                .filter(|p| p.count >= 2 && !p.split)
        });
        Ok(hits.next().filter(|_| hits.next().is_none()))
    }
    pub(crate) fn name(
        &mut self,
        c: &Config,
        db: &Store,
        item: &mut Item,
        authorized: bool,
    ) -> Result<()> {
        if !c.smart_names || item.insight.topic != "年度报告" || item.insight.suggestion.is_empty()
        {
            return Ok(());
        }
        let style = match c.report_style {
            // Automatically learned abbreviations never change a standing authorization.
            ReportStyle::Adaptive if c.use_history && !authorized => self
                .recall(db, item)?
                .and_then(|p| p.style)
                .unwrap_or_default(),
            style => style,
        };
        recognition::annual::style_name(&mut item.insight, style);
        Ok(())
    }
    pub(crate) fn route(
        &mut self,
        a: &Active,
        db: &Store,
        docs: &Route,
        item: &Item,
    ) -> Result<Option<Destination>> {
        if item.insight.uncertain
            || item.insight.conflict
            || item.directory
            || !matches!(
                item.kind,
                Kind::Document | Kind::Image | Kind::Music | Kind::Video
            )
        {
            return Ok(None);
        }
        if a.config.use_history {
            if let Some(pattern) = self.recall(db, item)? {
                if let Ok(relative) = pattern.dest.path.strip_prefix(&docs.root) {
                    let folder = relative.to_string_lossy().to_string();
                    ensure!(
                        !a.config.blocked(&pattern.dest.path)
                            && guard::relative(&docs.root, &folder).is_ok(),
                        "历史目标已受保护，请重新选择"
                    );
                    return Ok(Some(Destination {
                        project: pattern.project.clone(),
                        folder,
                        reason: format!(
                            "历史中同来源有 {} 份「{}」放在这里，待你确认",
                            pattern.count, pattern.project
                        ),
                        pinned: Some(pattern.dest.clone()),
                    }));
                }
            }
        }
        let anchor = &item.insight.bundle;
        if anchor.is_empty() {
            return Ok(None);
        }
        let default = if item.insight.topic == "年度报告" {
            format!(r"公司研究\{anchor}")
        } else {
            format!(r"项目资料\{anchor}")
        };
        let lookup = key(&docs.root) + "\0" + &default.to_lowercase();
        if !self.nearby.contains_key(&lookup) {
            // Probe exact names only. Never enumerate an unselected directory or
            // pass a user-controlled link on the way to the candidate.
            let mut found = Vec::new();
            let mut guesses = vec![anchor.clone(), default.clone()];
            if !docs.folder.is_empty() {
                guesses.push(format!(r"{}\{}", docs.folder, anchor));
            }
            if label(&docs.root).eq_ignore_ascii_case(anchor) {
                guesses.push(String::new());
            }
            if docs
                .folder
                .rsplit(['\\', '/'])
                .next()
                .is_some_and(|s| s.eq_ignore_ascii_case(anchor))
            {
                guesses.push(docs.folder.clone());
            }
            let mut seen = std::collections::HashSet::new();
            for folder in guesses {
                let Ok(dest) = guard::relative(&docs.root, &folder) else {
                    continue;
                };
                if !seen.insert(key(&dest)) || a.config.blocked(&dest) {
                    continue;
                }
                if guard::folders(&dest, false).is_ok()
                    && guard::regular(&dest).is_ok_and(|s| s.directory)
                    && !guard::has_project_ancestor(&dest)
                {
                    found.push(folder);
                }
            }
            self.nearby.insert(lookup.clone(), found);
        }
        let choices = &self.nearby[&lookup];
        ensure!(
            choices.len() < 2,
            "发现多个「{anchor}」目录，请核对后选择目标"
        );
        let source =
            if recognition::compact(&item.insight.title).contains(&recognition::compact(anchor)) {
                "标题"
            } else {
                "文件名"
            };
        let reason = if !choices.is_empty() {
            format!("{source}与已有目录「{anchor}」一致，待你确认")
        } else if item.insight.topic == "年度报告" {
            item.insight.evidence.clone()
        } else {
            format!("{source}含「{anchor}」，同一来源有相关资料")
        };
        Ok(Some(Destination {
            project: anchor.clone(),
            folder: choices.first().cloned().unwrap_or(default),
            reason,
            pinned: None,
        }))
    }
}

pub(crate) fn check_destination(pin: &Binding, parents: &[Binding], target: &Path) -> Result<()> {
    ensure!(
        target.parent().is_some_and(|p| key(p) == key(&pin.path))
            && parents
                .iter()
                .any(|b| key(&b.path) == key(&pin.path) && b.object == pin.object),
        "历史目录已移动或被替换，请重新选择"
    );
    Ok(())
}

impl crate::engine::Engine {
    pub fn habits(&self) -> Result<Vec<Habit>> {
        let mut suggestions = Suggestions::default();
        suggestions.load(&self.db)?;
        let mut items: Vec<_> = suggestions
            .history
            .unwrap_or_default()
            .into_iter()
            .filter(|(_, p)| p.count >= 2)
            .map(|(scope, p)| Habit {
                id: scope_id(&scope),
                project: p.project,
                source: p.source,
                extension: scope.1,
                target: p.dest.path,
                count: p.count,
                split: p.split,
                style: p.style,
            })
            .collect();
        items.sort_by(|a, b| {
            b.count
                .cmp(&a.count)
                .then_with(|| a.project.cmp(&b.project))
                .then_with(|| a.id.cmp(&b.id))
        });
        Ok(items)
    }
    pub fn forget_habit(&mut self, id: &str) -> Result<()> {
        ensure!(
            self.habits()?.iter().any(|h| h.id == id),
            "这条习惯已更改，请重新查看"
        );
        let mut cutoffs: HashMap<String, i64> = self.db.get("habit_cutoffs")?.unwrap_or_default();
        cutoffs.insert(id.to_owned(), self.db.last_journal_row()?);
        self.db.set("habit_cutoffs", &cutoffs)?;
        self.refresh_inbox(0)?;
        Ok(())
    }
}
