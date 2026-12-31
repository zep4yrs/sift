use crate::{
    guard::{self, HeldDirs, Moving},
    model::*,
    recognition::{self, Match},
    store::Store,
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug)]
pub(crate) struct Interrupted;
impl std::fmt::Display for Interrupted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("操作结果需复核，已暂停后续整理。请检查磁盘空间及整理历史")
    }
}
impl std::error::Error for Interrupted {}
#[derive(Debug)]
pub(crate) struct UnboundDirectory;
impl std::fmt::Display for UnboundDirectory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("发现未获授权的同名目录，请先确认去向")
    }
}
impl std::error::Error for UnboundDirectory {}
pub fn empty_item(path: &Path, s: &Stamp) -> Item {
    Item {
        id: id(),
        existing: false,
        existing_object: String::new(),
        name: label(path),
        from: path.to_owned(),
        to: None,
        kind: Kind::of(path),
        reason: String::new(),
        insight: Insight::default(),
        group: String::new(),
        state: State::Review,
        size: s.size,
        directory: s.directory,
        scope: "存量".into(),
        automatic: false,
        remaining: 0,
        condition: None,
        preview_version: String::new(),
        identity: String::new(),
    }
}
type TargetChain = (Vec<Binding>, Vec<PathBuf>);
#[derive(Default)]
pub struct Paths {
    cache: HashMap<(String, String, bool), TargetChain>,
    suggestions: crate::project_memory::Suggestions,
}
impl Paths {
    fn target(
        &mut self,
        root: &Path,
        dest: &Path,
        a: &Active,
        store: &Store,
        explicit: bool,
    ) -> Result<(Vec<Binding>, Vec<PathBuf>)> {
        let k = (key(root), key(dest), explicit);
        if let Some(value) = self.cache.get(&k) {
            return Ok(value.clone());
        }
        guard::verify_root(a, root)?;
        ensure!(
            child_of(dest, root) && !a.config.blocked(dest),
            "去向超出许可范围"
        );
        ensure!(
            !a.config.sources.iter().any(|s| key(s) == key(dest)),
            "不能写入另一处监听来源"
        );
        let (chain, missing) = guard::folders(dest, true)?;
        let parent = chain.last().context("目标不可用")?;
        ensure!(
            !guard::has_project_ancestor(&parent.path),
            "目标位于工程内部"
        );
        for b in &chain {
            if let Some(old) = a.roots.get(&key(&b.path)) {
                ensure!(old.object == b.object, "目录身份已改变，需重新授权")
            } else if child_of(&b.path, root) && !explicit {
                ensure!(
                    store.managed(&b.path)?.is_some_and(|o| o == b.object),
                    UnboundDirectory
                );
            }
        }
        for d in &missing {
            ensure!(
                !a.roots.contains_key(&key(d)) && store.managed(d)?.is_none(),
                "接收目录被移动，请重新选择"
            );
        }
        self.cache.insert(k, (chain.clone(), missing.clone()));
        Ok((chain, missing))
    }
}
pub struct Proposed<'a> {
    pub root: &'a Path,
    pub folder: &'a str,
    pub name: &'a str,
    pub explicit: bool,
}
impl Plan {
    pub fn new(item: Item, s: Stamp, parents: Vec<Binding>, a: &Active) -> Self {
        Self {
            item,
            stamp: s,
            parents,
            missing: vec![],
            tree: None,
            revision: a.revision.clone(),
            expires: now() + 30 * 60 * 1000,
        }
    }
    pub fn target(
        &mut self,
        a: &Active,
        store: &Store,
        cache: &mut Paths,
        proposal: Proposed<'_>,
    ) -> Result<()> {
        let Proposed {
            root,
            folder,
            name,
            explicit,
        } = proposal;
        let dest = guard::relative(root, folder)?;
        guard::valid_part(name)?;
        let target = dest.join(name);
        ensure!(
            target.as_os_str().to_string_lossy().encode_utf16().count() < 259,
            "目标路径太长"
        );
        ensure!(
            self.item.directory || extension(&target) == extension(&self.item.from),
            "不允许更改文件扩展名"
        );
        ensure!(
            !self.item.directory || self.item.name == name,
            "整目录移动必须保留目录原名"
        );
        self.item.to = Some(target.clone());
        ensure!(
            guard::same_volume(&self.item.from, &target),
            "跨盘仅供预览，未移动"
        );
        ensure!(!child_of(&target, &self.item.from), "禁止移入自身或子目录");
        let (chain, missing) = cache.target(root, &dest, a, store, explicit)?;
        self.parents.extend(chain);
        self.missing = missing;
        if a.config.blocked(&target) {
            bail!("该目标已被排除")
        }
        guard::absent(&target)?;
        Ok(())
    }
    pub fn propose(
        &mut self,
        a: &Active,
        store: &Store,
        cache: &mut Paths,
        insight: Insight,
    ) -> Result<()> {
        let item = &mut self.item;
        let c = &a.config;
        item.insight = insight;
        if c.read_content
            && c.media_tags
            && c.mode != Mode::Rules
            && !item.insight.media_folder.is_empty()
        {
            if let Some(r) = c.routes.iter().find(|r| r.enabled && r.kind == item.kind) {
                item.group.clone_from(&item.insight.topic);
                item.automatic = false;
                item.reason = format!("{} · 建议归组，待你确认", item.insight.origin);
                let folder = item.insight.media_folder.clone();
                let name = if c.smart_names && !item.insight.suggestion.is_empty() {
                    item.insight.suggestion.clone()
                } else {
                    item.name.clone()
                };
                return self.target(
                    a,
                    store,
                    cache,
                    Proposed {
                        root: &r.root,
                        folder: &folder,
                        name: &name,
                        explicit: false,
                    },
                );
            }
        }
        // A content hypothesis is not a batch selection. Only the route that
        // actually supplies the destination may attach a group.
        item.group.clear();
        let mut matches = vec![];
        let mut negative = false;
        for t in c.topics.iter().filter(|_| c.mode != Mode::Rules) {
            match recognition::applies(t, &item.from, &item.insight) {
                Match::Yes => matches.push(t),
                Match::Blocked => negative = true,
                Match::None => {}
            }
        }
        // A negative example or two competing rules must also block bulk selection.
        item.insight.conflict |= negative || matches.len() > 1;
        cache
            .suggestions
            .name(c, store, item, !matches.is_empty())?;
        let p = &item.from;
        let route = c.routes.iter().find(|r| r.kind == item.kind && r.enabled);
        let mut proposed_name = item.name.clone();
        let (root, folder, grant, why) =
            if matches.len() == 1 && !negative && !item.insight.conflict {
                let t = matches[0];
                if t.rename {
                    proposed_name.clone_from(&item.insight.suggestion)
                }
                item.group = t.anchor.clone();
                (
                    &t.root,
                    t.folder.clone(),
                    c.mode == Mode::Smart,
                    format!("符合已确认的样例「{}」", t.anchor),
                )
            } else if let Some(t) = item
                .insight
                .related
                .and_then(|index| c.topics.get(index))
                .filter(|t| {
                    matches.is_empty()
                        && !negative
                        && t.enabled
                        && !t.rename
                        && c.mode != Mode::Rules
                        && !item.insight.conflict
                })
            {
                item.group.clone_from(&t.anchor);
                item.reason = format!("与已确认的「{}」含义相近，需核对", t.anchor);
                if !item.insight.origin.contains("BGE") {
                    item.insight.origin.push_str(" · BGE 样例匹配");
                }
                if c.smart_names && !item.insight.suggestion.is_empty() {
                    proposed_name.clone_from(&item.insight.suggestion)
                }
                item.automatic = false;
                return self.target(
                    a,
                    store,
                    cache,
                    Proposed {
                        root: &t.root,
                        folder: &t.folder,
                        name: &proposed_name,
                        explicit: false,
                    },
                );
            } else if let Some(r) = route {
                let unnamed = recognition::generic_name(p)
                    && matches!(item.kind, Kind::Document | Kind::Image);
                let topic_conflict = matches.len() > 1 || negative || item.insight.conflict;
                let ambiguous = topic_conflict || unnamed;
                let mut grant = r.auto && !ambiguous;
                let mut why = if topic_conflict {
                    "内容与样例存在冲突或命中排除条件".to_string()
                } else if unnamed && item.insight.title.is_empty() {
                    "名称信息不足，保留原位待核对".into()
                } else {
                    format!("{} · 按已选类型归档", r.kind.title())
                };
                let mut folder = r.folder.clone();
                if !topic_conflict
                    && c.mode != Mode::Rules
                    && (!item.insight.bundle.is_empty() || c.use_history)
                {
                    if let Some(docs) = c
                        .routes
                        .iter()
                        .find(|r| r.enabled && r.kind == Kind::Document)
                    {
                        if let Some(choice) = cache.suggestions.route(a, store, docs, item)? {
                            item.group.clone_from(&choice.project);
                            item.insight.bundle.clone_from(&choice.project);
                            item.reason = choice.reason;
                            if c.smart_names && !item.insight.suggestion.is_empty() {
                                proposed_name.clone_from(&item.insight.suggestion);
                            }
                            item.automatic = false;
                            self.target(
                                a,
                                store,
                                cache,
                                Proposed {
                                    root: &docs.root,
                                    folder: &choice.folder,
                                    name: &proposed_name,
                                    explicit: choice.pinned.is_some(),
                                },
                            )?;
                            if let Some(pin) = choice.pinned {
                                crate::project_memory::check_destination(
                                    &pin,
                                    &self.parents,
                                    self.item.to.as_deref().context("无历史去向")?,
                                )?;
                            }
                            return Ok(());
                        }
                    }
                }
                if !topic_conflict
                    && (!r.auto || unnamed || c.smart_names && !item.insight.suggestion.is_empty())
                    && c.mode != Mode::Rules
                    && !item.insight.topic.is_empty()
                    && matches!(item.kind, Kind::Image | Kind::Document)
                {
                    let suggest = recognition::suggest_group(&item.insight);
                    if let Some(docs) = c
                        .routes
                        .iter()
                        .find(|r| r.enabled && r.kind == Kind::Document)
                    {
                        folder = suggest;
                        item.group.clone_from(&item.insight.topic);
                        why = if !item.insight.evidence.is_empty() {
                            item.insight.evidence.clone()
                        } else if item.insight.origin.contains("BGE") {
                            format!("本机语义匹配「{}」", item.group)
                        } else {
                            format!("建议与「{}」资料成组", item.group)
                        };
                        if c.smart_names && !item.insight.suggestion.is_empty() {
                            proposed_name.clone_from(&item.insight.suggestion)
                        }
                        item.reason = why;
                        item.automatic = false;
                        let folder_root = docs.root.clone();
                        return self.target(
                            a,
                            store,
                            cache,
                            Proposed {
                                root: &folder_root,
                                folder: &folder,
                                name: &proposed_name,
                                explicit: false,
                            },
                        );
                    }
                }
                if !topic_conflict
                    && c.mode != Mode::Rules
                    && c.smart_names
                    && !item.insight.suggestion.is_empty()
                {
                    proposed_name.clone_from(&item.insight.suggestion);
                    grant = false;
                    why = "建议按本机读取的标题命名，需确认".into();
                }
                if !topic_conflict && item.kind == Kind::Software && c.mode != Mode::Rules {
                    let ext = extension(p);
                    item.group = match ext.as_str() {
                        "zip" | "7z" | "tar" | "gz" | "rar" | "xz" | "bz2" => "压缩包",
                        "iso" | "dmg" => "磁盘映像",
                        "exe" => "可执行程序",
                        _ => "安装包",
                    }
                    .to_owned();
                    why = format!(".{ext} · {}", item.group);
                }
                if matches!(item.kind, Kind::Other) {
                    grant = false;
                }
                (&r.root, folder, grant, why)
            } else {
                item.reason = "没有启用此类型的去向，可保留原位或选择目标".into();
                return Ok(());
            };
        item.reason = why;
        item.automatic = grant && c.mode != Mode::Preview;
        self.target(
            a,
            store,
            cache,
            Proposed {
                root,
                folder: &folder,
                name: &proposed_name,
                explicit: false,
            },
        )
    }
    pub fn customize(&self, c: &Choice, a: &Active, db: &Store) -> Result<Self> {
        ensure!(
            c.id == self.item.id && self.revision == a.revision,
            "计划版本已失效，请重新预演"
        );
        ensure!(
            self.item.state != State::Waiting && self.item.state != State::Protected,
            "该项目暂时不能操作"
        );
        ensure!(
            !self.item.directory || self.tree.is_some(),
            "文件夹需要单独预检"
        );
        if c.target.is_none() && c.custom_name.is_none() && !c.keep_name {
            ensure!(
                self.item.state != State::Conflict,
                "请先解决冲突或改选其他去向"
            );
            ensure!(self.item.to.is_some(), "请先选定去向");
            return Ok(self.clone());
        }
        let mut new = self.clone();
        let original = self.item.from.parent().context("来源不可用")?;
        new.parents.retain(|b| child_of(original, &b.path));
        new.missing.clear();
        let name = if c.keep_name {
            self.item.name.clone()
        } else {
            c.custom_name
                .clone()
                .or_else(|| self.item.to.as_ref().map(|p| label(p)))
                .unwrap_or_else(|| self.item.name.clone())
        };
        let root;
        let folder;
        if let Some(d) = &c.target {
            root = d.to_owned();
            folder = c.folder.clone().unwrap_or_default();
            ensure!(
                a.config
                    .routes
                    .iter()
                    .any(|r| r.enabled && key(&r.root) == key(d))
                    || a.config
                        .topics
                        .iter()
                        .any(|r| r.enabled && key(&r.root) == key(d)),
                "只能选择设置中已授权的接收位置"
            );
        } else {
            let dest = self
                .item
                .to
                .as_ref()
                .and_then(|p| p.parent())
                .context("请先选择去向")?;
            root = a
                .config
                .routes
                .iter()
                .filter(|r| r.enabled)
                .map(|r| &r.root)
                .chain(
                    a.config
                        .topics
                        .iter()
                        .filter(|t| t.enabled)
                        .map(|t| &t.root),
                )
                .filter(|r| child_of(dest, r))
                .max_by_key(|r| r.as_os_str().len())
                .context("目标未获授权")?
                .clone();
            folder = dest.strip_prefix(&root)?.to_string_lossy().into_owned();
        }
        new.target(
            a,
            db,
            &mut Paths::default(),
            Proposed {
                root: &root,
                folder: &folder,
                name: &name,
                explicit: true,
            },
        )?;
        if new.item.to.as_deref().and_then(Path::parent)
            != self.item.to.as_deref().and_then(Path::parent)
        {
            new.item.group.clear();
        }
        new.item.existing = false;
        new.item.existing_object.clear();
        new.item.reason = "手动确认本次名称和去向".into();
        new.item.state = State::Review;
        new.item.automatic = false;
        Ok(new)
    }
}
fn make_parents(
    db: &Store,
    locks: &mut HeldDirs,
    plan: &Plan,
    batch: &str,
) -> Result<Vec<Binding>> {
    let mut parents = plan.parents.clone();
    for path in &plan.missing {
        match fs::create_dir(path) {
            Ok(()) => {
                let st = guard::stamp(path)?;
                ensure!(st.directory, "新建目录不可用");
                let b = Binding {
                    path: path.clone(),
                    object: st.object,
                };
                locks.add(&b)?;
                db.created(&b, batch)?;
                parents.push(b);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let object = db.managed(path)?.context("同名目录已出现，未自动合并")?;
                let b = Binding {
                    path: path.clone(),
                    object,
                };
                locks.add(&b)?;
                parents.push(b);
            }
            Err(e) => return Err(e).context("未能创建目标目录"),
        }
    }
    Ok(parents)
}
pub(crate) fn apply(
    db: &Store,
    plan: &Plan,
    a: &Active,
    batch: &str,
    automatic: bool,
    checks: &mut guard::BatchChecks,
) -> Result<Entry> {
    let item = &plan.item;
    let from = &item.from;
    ensure!(
        now() < plan.expires && plan.revision == a.revision,
        "计划已过期，请重新预演"
    );
    ensure!(
        item.state != State::Protected
            && item.state != State::Waiting
            && item.state != State::Conflict,
        "此项目暂不能移动"
    );
    ensure!(
        !automatic || item.automatic && !item.directory && a.config.mode != Mode::Preview,
        "没有自动归档许可"
    );
    ensure!(!item.directory || plan.tree.is_some(), "目录必须单独预检");
    let to = item.to.as_ref().context("没有可用去向")?;
    let parent = from.parent().context("来源目录不可用")?;
    ensure!(
        a.config.sources.iter().any(|s| key(s) == key(parent)),
        "来源未授权"
    );
    ensure!(
        !a.config.blocked(from) && !a.config.blocked(to) && guard::same_volume(from, to),
        "来源或目标已受保护"
    );
    let mut locks = HeldDirs::lock(&plan.parents)?;
    guard::verify_batch_root(a, parent, checks)?;
    ensure!(
        !checks.has_project(to.parent().context("目标目录不可用")?, Some(parent)),
        "发现工程标志"
    );
    ensure!(guard::regular(from)? == plan.stamp, "原文件已变化，请刷新");
    ensure!(
        item.directory || !guard::has_companion(from),
        "出现同名配套文件，整套保留原位"
    );
    guard::absent(to)?;
    if let Some(expected) = &plan.tree {
        ensure!(
            guard::tree_fingerprint(from, &a.config)? == *expected,
            "文件夹内容已改变，需重新检查"
        )
    }
    let readable = !item.directory
        && a.config.mode != Mode::Rules
        && a.config.read_content
        && plan.stamp.size <= 64 * 1024 * 1024
        && crate::reader::supported(from);
    let mut moving = Moving::lock(from, &plan.stamp, readable)?;
    let digest = if readable {
        Some(moving.digest()?)
    } else {
        None
    };
    let parents = make_parents(db, &mut locks, plan, batch)?;
    let evidence = if item.insight.title.is_empty() || item.insight.origin.is_empty() {
        item.reason.clone()
    } else {
        format!("{} · {}", item.reason, item.insight.origin)
    };
    let entry = Entry {
        tone: String::new(),
        heading: String::new(),
        id: id(),
        batch: batch.into(),
        source: from.clone(),
        destination: to.to_path_buf(),
        kind: item.kind,
        reason: evidence,
        group: item.group.clone(),
        project: item.insight.bundle.clone(),
        time: now(),
        automatic,
        status: "prepared".into(),
        note: String::new(),
        directory: item.directory,
        size: plan.stamp.size,
        reverted: None,
        undo_error: String::new(),
        undo_failed_at: None,
    };
    let mut rec = Record {
        entry,
        stamp: plan.stamp.clone(),
        parents,
        tree: plan.tree.clone(),
        revision: a.revision.clone(),
        digest,
    };
    db.save(&rec).context(Interrupted)?;
    if let Err(e) = moving.rename(to) {
        rec.entry.status = "cancelled".into();
        rec.entry.note = e.to_string();
        db.save(&rec).context(Interrupted)?;
        return Err(e);
    }
    if !guard::stamp(to).is_ok_and(|s| s == plan.stamp) || guard::absent(from).is_err() {
        rec.entry.status = "conflict".into();
        rec.entry.note = "移动后两端状态发生变化，需检查".into();
        db.finish(&rec, None).context(Interrupted)?;
        return Err(Interrupted.into());
    }
    rec.entry.status = "moved".into();
    db.finish(&rec, a.config.may_save_titles().then_some(&item.insight))
        .context(Interrupted)?;
    Ok(rec.entry)
}
pub(crate) fn undo(
    db: &Store,
    a: &Active,
    mut rec: Record,
    checks: &mut guard::BatchChecks,
) -> Result<Entry> {
    ensure!(rec.entry.status == "moved", "该记录已撤销或需要人工核实");
    let from = rec.entry.destination.clone();
    let to = rec.entry.source.clone();
    ensure!(
        !a.config.blocked(&from) && !a.config.blocked(&to),
        "已被保护设置排除"
    );
    guard::root_ok(from.parent().context("路径无效")?)?;
    guard::root_ok(to.parent().context("路径无效")?)?;
    let _locks = HeldDirs::lock(&rec.parents)?;
    ensure!(
        !checks.has_project(to.parent().unwrap(), None)
            && !checks.has_project(from.parent().unwrap(), to.parent()),
        "目录已成为工程，不能自动恢复"
    );
    guard::absent(&to).context("原名被占用，两份文件都已保留")?;
    let current = guard::regular(&from).context("原归档件已不在记录位置")?;
    ensure!(
        rec.entry.directory || !guard::has_companion(&from),
        "归档后出现同名配套文件，保持原位"
    );
    ensure!(current == rec.stamp, "归档后文件已被编辑或替换，保留现状");
    if let Some(expected) = &rec.tree {
        ensure!(
            guard::tree_fingerprint(&from, &a.config)? == *expected,
            "目录内部已变化，保留现状"
        )
    }
    ensure!(
        rec.digest.is_none() || (a.config.read_content && a.config.mode != Mode::Rules),
        "需要读取授权才能核对文件内容"
    );
    let mut moving = Moving::lock(&from, &rec.stamp, rec.digest.is_some())?;
    if let Some(digest) = &rec.digest {
        ensure!(moving.digest()? == *digest, "文件内容已变化，已停止恢复")
    }
    rec.entry.status = "restoring".into();
    rec.entry.undo_error.clear();
    rec.entry.undo_failed_at = None;
    db.save(&rec).context(Interrupted)?;
    if let Err(e) = moving.rename(&to) {
        rec.entry.status = "moved".into();
        db.save(&rec).context(Interrupted)?;
        return Err(e);
    }
    if !guard::stamp(&to).is_ok_and(|s| s == rec.stamp) || guard::absent(&from).is_err() {
        rec.entry.status = "conflict".into();
        rec.entry.note = "恢复后两端状态发生变化，需检查".into();
        rec.entry.undo_error.clear();
        rec.entry.undo_failed_at = None;
        db.finish(&rec, None).context(Interrupted)?;
        return Err(Interrupted.into());
    }
    rec.entry.status = "undone".into();
    rec.entry.reverted = Some(now());
    rec.entry.note.clear();
    rec.entry.undo_error.clear();
    rec.entry.undo_failed_at = None;
    db.finish(&rec, None).context(Interrupted)?;
    Ok(rec.entry)
}
pub fn tidy_empty(db: &Store, batch: &str) -> Result<()> {
    for d in db.managed_in(batch)? {
        if let Ok((chain, _)) = guard::folders(&d.path, false) {
            let ancestors = chain
                .iter()
                .take(chain.len().saturating_sub(1))
                .cloned()
                .collect::<Vec<_>>();
            let _held = HeldDirs::lock(&ancestors)?;
            if guard::remove_created_empty(&d)? {
                db.forget_folder(&d)?;
            }
        }
    }
    Ok(())
}
