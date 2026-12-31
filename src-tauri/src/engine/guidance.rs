//! First-run guidance reads the same snapshot as the home screen. It never grants permission.
use super::*;

pub(super) const GUIDE_KEY: &str = "guide";
fn guide_version() -> u32 {
    1
}
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GuideStatus {
    #[default]
    NotStarted,
    Skipped,
    Completed,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Guide {
    #[serde(default = "guide_version")]
    pub version: u32,
    #[serde(default)]
    pub status: GuideStatus,
    #[serde(default)]
    pub legacy: bool,
    #[serde(default)]
    pub located: bool,
    #[serde(default)]
    pub searched: bool,
}
impl Default for Guide {
    fn default() -> Self {
        Self {
            version: guide_version(),
            status: GuideStatus::NotStarted,
            legacy: false,
            located: false,
            searched: false,
        }
    }
}
impl Guide {
    pub fn dismissed(&self) -> bool {
        self.legacy || self.status != GuideStatus::NotStarted
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideAction {
    pub id: String,
    pub label: String,
}
fn gaction(id: &str, label: &str) -> GuideAction {
    GuideAction {
        id: id.into(),
        label: label.into(),
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuideView {
    pub version: u32,
    pub status: GuideStatus,
    pub dismissed: bool,
    pub skipped: bool,
    pub completed: bool,
    pub legacy: bool,
    pub located: bool,
    pub searched: bool,
    pub step: String,
    pub title: String,
    pub detail: String,
    pub actions: Vec<GuideAction>,
    pub entry_id: Option<String>,
    pub old_name: String,
    pub new_name: String,
    pub place: String,
    pub restored_place: String,
    pub destination: PathBuf,
    pub source: PathBuf,
}

impl Engine {
    fn auto_has_new(auto: Option<&AutoSort>) -> bool {
        auto.is_some_and(|a| {
            !a.items.is_empty()
                || matches!(
                    a.focus.kind,
                    AutoFocusKind::Writing
                        | AutoFocusKind::Waiting
                        | AutoFocusKind::Checking
                        | AutoFocusKind::Blocked
                        | AutoFocusKind::Scope
                        | AutoFocusKind::Conflict
                        | AutoFocusKind::Stopped
                )
        })
    }
    fn fill_guide_entry(&self, out: &mut GuideView, e: &Entry) {
        out.entry_id = Some(e.id.clone());
        out.old_name = label(&e.source);
        out.new_name = label(&e.destination);
        out.source = e.source.clone();
        out.destination = e.destination.clone();
        out.place = self.place_label(e.destination.parent().unwrap_or(&e.destination));
        out.restored_place = self.place_label(e.source.parent().unwrap_or(&e.source));
    }
    pub(super) fn guide_view(
        &self,
        active: Option<&Active>,
        entries: &[Entry],
        auto: Option<&AutoSort>,
        sample_ready: bool,
    ) -> GuideView {
        let mut out = GuideView {
            version: self.guide.version,
            status: self.guide.status,
            dismissed: self.guide.dismissed(),
            skipped: self.guide.status == GuideStatus::Skipped,
            completed: self.guide.status == GuideStatus::Completed,
            legacy: self.guide.legacy,
            located: self.guide.located,
            searched: self.guide.searched,
            step: "welcome".into(),
            title: "先选一种开始方式".into(),
            detail: "「开始设置」只访问你选择的个人目录与去向；「用样本体验」只在独立体验区使用样本，不读取个人目录。"
                .into(),
            actions: Vec::new(),
            entry_id: None,
            old_name: String::new(),
            new_name: String::new(),
            place: String::new(),
            restored_place: String::new(),
            destination: PathBuf::new(),
            source: PathBuf::new(),
        };
        if active.is_none() {
            return out;
        }
        let failures: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.status == "conflict" || (e.status == "moved" && !e.undo_error.is_empty()))
            .collect();
        if !failures.is_empty() {
            let undo_count = failures
                .iter()
                .filter(|e| e.status == "moved" && !e.undo_error.is_empty())
                .count();
            let conflict_count = failures.iter().filter(|e| e.status == "conflict").count();
            out.step = "conflict".into();
            out.title = match (undo_count, conflict_count) {
                (u, 0) => format!("有 {u} 项撤销未完成"),
                (0, c) => format!("有 {c} 项需要复核"),
                (u, c) => format!("有 {} 项撤销未完成或需复核", u + c),
            };
            out.detail = if undo_count > 0 && conflict_count > 0 {
                "整理历史已逐条保留失败原因，可重试撤销或重新核对两端。".into()
            } else if undo_count > 0 {
                "整理历史已逐条保留失败原因，可查看后重试撤销。".into()
            } else {
                "请核对原位置与归档位置，保留两端文件后再继续。".into()
            };
            out.actions = vec![gaction("review_conflict", "去复核")];
            self.fill_guide_entry(&mut out, failures[0]);
            return out;
        }
        if self.paused || !self.notices.is_empty() || auto.is_some_and(|a| a.halt.is_some()) {
            out.step = "yield".into();
            out.title.clear();
            out.detail.clear();
            return out;
        }
        let yield_out = |out: &mut GuideView| {
            out.step = "yield".into();
            out.title.clear();
            out.detail.clear();
            out.actions.clear();
        };
        let archived = |out: &mut GuideView, e: &Entry| {
            self.fill_guide_entry(out, e);
            out.step = "archived".into();
            out.title = format!("已归档到「{}」", out.place);
            out.detail = if out.old_name != out.new_name {
                format!(
                    "{} → {} · 可定位、按旧名找回或撤销",
                    out.old_name, out.new_name
                )
            } else {
                format!("{} · 可定位、按旧名找回或撤销", out.old_name)
            };
            out.actions = vec![
                gaction("locate", "定位"),
                gaction("search_old", "按旧名找回"),
                gaction("undo", "撤销"),
            ];
        };
        let restored = |out: &mut GuideView, e: &Entry| {
            self.fill_guide_entry(out, e);
            out.step = "restored".into();
            out.title = format!("已恢复到「{}」", out.restored_place);
            out.detail = if out.old_name != out.new_name {
                format!(
                    "原名和原位置已恢复：{}（归档时的名称为 {}）",
                    out.old_name, out.new_name
                )
            } else {
                format!("原名和原位置已恢复：{}", out.old_name)
            };
            out.actions = vec![
                gaction("finish_guide", "完成引导"),
                gaction("locate", "定位原件"),
            ];
        };
        if self.lab.is_some() {
            let sample = entries
                .iter()
                .find(|e| label(&e.source).eq_ignore_ascii_case("004.pdf"));
            if sample_ready {
                out.step = "lab_download".into();
                out.title = "在体验区模拟下载 D 卷".into();
                out.detail =
                    "只向独立体验区投放 004.pdf，不会接触个人目录。等待期结束后核对名称和去向。"
                        .into();
                out.actions = vec![gaction("inject", "模拟下载 D 卷")];
                return out;
            }
            match sample {
                None => yield_out(&mut out),
                Some(e) if e.status == "undone" => restored(&mut out, e),
                Some(e) => archived(&mut out, e),
            }
            return out;
        }
        if Self::auto_has_new(auto) {
            yield_out(&mut out);
            return out;
        }
        let event_time = |e: &Entry| {
            let t = if e.status == "undone" {
                e.reverted.unwrap_or(e.time)
            } else {
                e.time
            };
            (t, if e.status == "undone" { 1 } else { 0 })
        };
        let latest = entries
            .iter()
            .filter(|e| e.status == "moved" || e.status == "undone")
            .max_by_key(|e| event_time(e));
        match latest {
            Some(e) if e.status == "undone" => restored(&mut out, e),
            Some(e) => archived(&mut out, e),
            None => {
                let legacy = auto.map_or(0, |a| a.legacy_files);
                if legacy > 0 {
                    out.step = "preview_old".into();
                    out.title = format!("还有 {legacy} 份旧文件，先预览一份");
                    out.detail = "旧文件仍在原位。从存量预览选一份，先看原名、建议名和去向；不想移动可以保留原位。".into();
                    out.actions = vec![gaction("open_preview", "打开存量预览")];
                } else {
                    out.step = "empty_inbox".into();
                    out.title = "没有旧文件，准备好接收新下载".into();
                    let summary = auto
                        .map(|a| a.scope.summary.clone())
                        .unwrap_or_else(|| "只处理设置中允许的新下载".into());
                    out.detail = format!(
                        "没有旧文件需要预览。新下载：{summary}。只有观察到下载完成并复查通过后才会移动。"
                    );
                    out.actions = vec![gaction("try_lab", "用样本体验")];
                }
            }
        }
        out
    }
    pub fn guide_action(&mut self, action: &str) -> Result<Guide> {
        match action {
            "skip" => self.guide.status = GuideStatus::Skipped,
            "reopen" => {
                self.guide.status = GuideStatus::NotStarted;
                self.guide.legacy = false;
                self.guide.located = false;
                self.guide.searched = false;
            }
            "complete" => self.guide.status = GuideStatus::Completed,
            "locate" => self.guide.located = true,
            "search_old" => self.guide.searched = true,
            _ => bail!("未知的新手引导操作"),
        }
        self.guide.version = guide_version();
        self.db.set(GUIDE_KEY, &self.guide)?;
        self.revision += 1;
        Ok(self.guide.clone())
    }
}
