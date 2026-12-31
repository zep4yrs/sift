pub mod compare;
pub mod indexing;
use crate::{
    archive::{self, Paths, Proposed},
    guard,
    model::*,
    reader, recognition,
    store::Store,
    watcher::{Event, Watch},
};
use anyhow::{anyhow, bail, ensure, Context, Result};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub indexing: indexing::Progress,
    pub config: Config,
    pub draft: Option<Draft>,
    pub places: Vec<Place>,
    pub active: bool,
    pub paused: bool,
    pub lab: bool,
    pub ocr: Vec<String>,
    pub paddle: bool,
    pub semantic: bool,
    pub semantic_error: Option<String>,
    pub entries: Vec<Entry>,
    pub inbox: Vec<Item>,
    pub notices: Vec<String>,
    pub protected_dirs: usize,
    pub old_files: usize,
    pub activated: i64,
    pub revision: u64,
    pub waiting: usize,
    pub sample_ready: bool,
    /// Count of bounded content-preview reads actually started. Rejected
    /// requests (permission, protection, identity) do not increase it.
    pub preview_reads: u64,
}
/// Immutable description of one authorised preview read. No file content is
/// kept by the engine; only this metadata crosses the lock boundary.
#[derive(Clone, Debug)]
pub struct PreviewJob {
    pub id: String,
    pub version: String,
    pub object: String,
    pub path: PathBuf,
    pub stamp: Stamp,
    pub cancel: Arc<AtomicBool>,
    active_revision: String,
    epoch: u64,
    seq: u64,
}
#[derive(Clone, Debug)]
struct PreviewLease {
    id: String,
    version: String,
}
#[derive(Clone)]
struct Incoming {
    stamp: Stamp,
    path: PathBuf,
    since: i64,
    verified: bool,
    risky: bool,
    stable: u8,
}
#[derive(Clone)]
struct Trial {
    token: String,
    config: Config,
    roots: HashMap<String, Binding>,
    time: i64,
}
#[derive(Default)]
struct Analysis<'a> {
    read: bool,
    bundle: Option<&'a String>,
}

pub struct Engine {
    pub managed_vision: Option<PathBuf>,
    pub db: Store,
    pub active: Option<Active>,
    pub paused: bool,
    pub lab: Option<PathBuf>,
    pub places: Vec<Place>,
    pub plans: HashMap<String, Plan>,
    inbox: HashMap<String, String>,
    notices: Vec<String>,
    watch: Option<Watch>,
    incoming: HashMap<String, Incoming>,
    baseline: HashMap<String, String>,
    preexisting_temp: HashSet<String>,
    recent: HashMap<String, Vec<(i64, String, bool)>>,
    trial: Option<Trial>,
    pub revision: u64,
    pub stop: Arc<AtomicBool>,
    pub cancel: Arc<AtomicBool>,
    last_refresh: i64,
    pub protected_dirs: usize,
    pub old_files: usize,
    ocr: Vec<String>,
    semantic: crate::semantic::Semantic,
    holds: HashSet<String>,
    review_only: HashSet<String>,
    cache: HashMap<String, (Stamp, Insight)>,
    index: indexing::Indexing,
    preview_ids: Vec<String>,
    disk_keys: HashSet<String>,
    preview_epoch: u64,
    preview_seq: u64,
    preview: Option<PreviewLease>,
    preview_cancel: Option<Arc<AtomicBool>>,
    preview_reads: u64,
}
impl Engine {
    pub fn open(db_path: &Path, lab: Option<PathBuf>) -> Result<Self> {
        let db = Store::open(db_path)?;
        let interrupted = db.recover()?;
        let active: Option<Active> = db.get("active")?;
        let mut notices = Vec::new();
        if active.is_some() && (!interrupted.is_empty() || db.has_conflicts()?) {
            db.set("paused", &true)?;
            notices.push(Self::INTERRUPTED.into());
        }
        let paused = db.get::<bool>("paused")?.unwrap_or(false) || !notices.is_empty();
        let places = places(lab.as_deref());
        let holds = db.holds()?;
        let review_only = db.get("review_only")?.unwrap_or_default();
        let cache = if active.as_ref().is_some_and(|a| a.config.may_save_titles()) {
            db.headings()?
        } else {
            HashMap::new()
        };
        let mut app = Self {
            managed_vision: None,
            db,
            active,
            paused,
            lab,
            places,
            plans: HashMap::new(),
            inbox: HashMap::new(),
            notices,
            watch: None,
            incoming: HashMap::new(),
            baseline: HashMap::new(),
            preexisting_temp: HashSet::new(),
            recent: HashMap::new(),
            trial: None,
            revision: 1,
            stop: Arc::new(AtomicBool::new(paused)),
            cancel: Arc::new(AtomicBool::new(false)),
            last_refresh: now(),
            protected_dirs: 0,
            old_files: 0,
            ocr: reader::languages(),
            semantic: Default::default(),
            holds,
            review_only,
            index: Default::default(),
            preview_ids: Vec::new(),
            disk_keys: cache.keys().cloned().collect(),
            cache,
            preview_epoch: 0,
            preview_seq: 0,
            preview: None,
            preview_cancel: None,
            preview_reads: 0,
        };
        if app.active.is_some() {
            app.rebaseline(true)?;
        }
        Ok(app)
    }
    pub fn state(&self) -> Result<Snapshot> {
        let active = self.active.as_ref();
        let mut inbox: Vec<Item> = self
            .inbox
            .values()
            .filter_map(|i| {
                self.plans.get(i).map(|p| {
                    let mut item = p.item.clone();
                    item.preview_version = self.version_for(active, &p.item.id, &p.stamp);
                    item.identity = Self::identity_for(&p.item.from, &p.stamp);
                    item
                })
            })
            .collect();
        for file in self.incoming.values() {
            if file.stamp.directory {
                continue;
            }
            let mut item = archive::empty_item(&file.path, &file.stamp);
            item.id = format!("wait-{}", file.stamp.object);
            item.preview_version = self.version_for(active, &item.id, &file.stamp);
            item.identity = Self::identity_for(&file.path, &file.stamp);
            item.scope = "新增".into();
            item.block(
                State::Waiting,
                if self.paused {
                    "已暂停，恢复后留待核对"
                } else if file.verified {
                    "刚下载，暂时保留原位"
                } else {
                    "等待写入完成"
                },
            );
            item.remaining = self.active.as_ref().map_or(0, |a| {
                if file.verified {
                    a.config.grace_secs
                } else {
                    5
                }
                .saturating_sub(((now() - file.since).max(0) / 1000) as u32)
            });
            inbox.push(item)
        }
        inbox.sort_by(|a, b| a.name.cmp(&b.name));
        let active = self.active.as_ref();
        Ok(Snapshot {
            indexing: self.index_progress(),
            config: active
                .map(|a| a.config.clone())
                .unwrap_or_else(|| Config::defaults(&self.places)),
            draft: self.db.get("draft")?,
            places: self.places.clone(),
            active: active.is_some(),
            paused: self.paused,
            lab: self.lab.is_some(),
            ocr: self.ocr.clone(),
            paddle: cfg!(feature = "paddle"),
            semantic: crate::semantic::Semantic::available(),
            semantic_error: self.semantic.error.clone(),
            entries: self
                .db
                .entries(active.is_some_and(|a| a.config.may_save_titles()))?,
            inbox,
            notices: self.notices.clone(),
            protected_dirs: self.protected_dirs,
            old_files: self.old_files,
            activated: active.map_or(0, |a| a.activated),
            revision: self.revision,
            waiting: self.incoming.len(),
            sample_ready: self
                .lab
                .as_ref()
                .is_some_and(|d| !d.join("示例已投递").exists()),
            preview_reads: self.preview_reads,
        })
    }
    /// Per-item preview version. It binds the active permission revision, the
    /// plan item id, the full file stamp and the global list generation, so a
    /// single-item plan edit only changes that item's version while another
    /// item keeps a valid version. It is never derived from scan.token or the
    /// active revision alone.
    fn version_for(&self, active: Option<&Active>, id: &str, stamp: &Stamp) -> String {
        let Some(a) = active else {
            return String::new();
        };
        let mode = match a.config.mode {
            Mode::Rules => "rules",
            Mode::Smart => "smart",
            Mode::Preview => "preview",
        };
        let mut sources: Vec<String> = a.config.sources.iter().map(|p| key(p)).collect();
        sources.sort();
        let input = format!(
            "sift-preview-v1\nactive={}\nglobal={}\nmode={}\nread={}\nid={}\nobject={}\nsize={}\nmodified={}\ncreated={}\ndirectory={}\nsources={}",
            a.revision,
            self.preview_epoch,
            mode,
            a.config.read_content,
            id,
            stamp.object,
            stamp.size,
            stamp.modified,
            stamp.created,
            stamp.directory,
            sources.join(";")
        );
        blake3::hash(input.as_bytes()).to_hex().to_string()
    }
    /// Stable file identity (path + complete Stamp) for selection inheritance.
    /// A same-path replacement (object changes) or an in-place edit (size,
    /// modified or created changes) produces a different identity.
    fn identity_for(path: &Path, stamp: &Stamp) -> String {
        let input = format!(
            "sift-identity-v1\npath={}\nobject={}\nsize={}\nmodified={}\ncreated={}\ndirectory={}",
            key(path),
            stamp.object,
            stamp.size,
            stamp.modified,
            stamp.created,
            stamp.directory
        );
        blake3::hash(input.as_bytes()).to_hex().to_string()
    }
    /// Retire the in-flight preview task, asking its reader process to stop.
    fn cancel_active_preview(&mut self) {
        if let Some(cancel) = self.preview_cancel.take() {
            cancel.store(true, Ordering::Release);
        }
    }
    /// Current on-disk protection that can change after the plan was built
    /// (for example a companion .xmp/.srt appearing later).
    fn live_protection(path: &Path) -> Result<()> {
        ensure!(
            !guard::is_temp(&label(path)) && !label(path).starts_with('.'),
            "文件仍在写入中，暂不读取内容"
        );
        ensure!(
            !guard::dangerous_file(path),
            "工程、系统或配套资源受保护，不读取内容"
        );
        ensure!(
            !guard::has_companion(path),
            "找到同名字幕、歌词、照片附件或分卷，整套保留原位"
        );
        Ok(())
    }
    /// Whole-list invalidation (settings, rescan, pause, commit, undo). Per-item
    /// plan edits must use `replace_plan` / plan removal instead.
    fn invalidate_preview(&mut self) {
        self.cancel_active_preview();
        self.preview = None;
        self.preview_epoch = self.preview_epoch.wrapping_add(1);
        self.preview_seq = self.preview_seq.wrapping_add(1);
    }
    /// Replace one plan item with a newly identified plan (customize, folder
    /// inspection, deep review). The retired id is removed from the plan map
    /// and inbox so late results and old versions are rejected, while every
    /// other item keeps its preview version and active lease.
    fn replace_plan(&mut self, old_id: &str, plan: Plan) -> Item {
        let new_id = plan.item.id.clone();
        self.plans.remove(old_id);
        for value in self.inbox.values_mut() {
            if value == old_id {
                *value = new_id.clone();
            }
        }
        if self.preview.as_ref().is_some_and(|l| l.id == old_id) {
            self.cancel_active_preview();
            self.preview = None;
            self.preview_seq = self.preview_seq.wrapping_add(1);
        }
        let mut item = plan.item.clone();
        item.preview_version = self.version_for(self.active.as_ref(), &new_id, &plan.stamp);
        item.identity = Self::identity_for(&plan.item.from, &plan.stamp);
        self.plans.insert(new_id, plan);
        item
    }
    pub fn notice(&mut self, n: String) {
        if self.notices.last() != Some(&n) {
            self.notices.push(n);
            if self.notices.len() > 8 {
                self.notices.remove(0);
            }
            self.revision += 1
        }
    }
    const INTERRUPTED: &'static str = "有中断的操作仍需复核，点此核对两端";
    pub fn recheck(&mut self, id: &str) -> Result<Entry> {
        let entry = self.db.recheck(id)?;
        if !self.db.has_conflicts()? {
            self.notices.retain(|n| n != Self::INTERRUPTED);
        }
        self.holds = self.db.holds()?;
        self.revision += 1;
        Ok(entry)
    }
    pub fn clear_notices(&mut self) {
        self.notices.clear();
        self.revision += 1
    }
    pub fn save_draft(&mut self, d: Draft) -> Result<()> {
        ensure!(d.step <= 5, "设置步骤无效");
        if self.trial.as_ref().is_some_and(|t| t.config != d.config) {
            self.trial = None;
        }
        self.db.set("draft", &d)
    }
    pub fn discard_draft(&mut self) -> Result<()> {
        self.db.clear("draft")?;
        self.trial = None;
        Ok(())
    }
    fn pause_after_interruption(&mut self) {
        // Even a completely full disk must not prevent us from stopping in memory.
        self.stop.store(true, Ordering::SeqCst);
        self.paused = true;
        self.watch = None;
        if self.index_progress().phase == "running" {
            let _ = self.index_control("pause", "");
        }
        let _ = self.db.set("paused", &true);
        self.notice(if self.db.has_conflicts().unwrap_or(true) {
            Self::INTERRUPTED.into()
        } else {
            "操作日志写入失败，已暂停。请检查磁盘空间和写入权限".into()
        });
    }
    fn check_log(&self) -> Result<()> {
        ensure!(
            !self.db.has_pending()?,
            "上次操作未写完，请先在整理历史中重新核对"
        );
        Ok(())
    }
    pub fn pause(&mut self, paused: bool) -> Result<()> {
        ensure!(self.active.is_some(), "请先完成设置");
        if self.paused == paused {
            return Ok(());
        }
        self.invalidate_preview();
        if !paused {
            self.check_log()?;
        }
        self.db.set("paused", &paused)?;
        if paused && self.index_progress().phase == "running" {
            self.index_control("pause", "")?;
        }
        self.paused = paused;
        self.stop.store(paused, Ordering::SeqCst);
        self.watch = None;
        self.recent.clear();
        if paused {
            self.save_inbox()?;
        } else {
            self.incoming.clear();
            self.rebaseline(true)?;
        }
        self.revision += 1;
        Ok(())
    }
    pub fn discover(&mut self, c: Config) -> Result<Vec<recognition::Recommendation>> {
        ensure!(c.mode != Mode::Rules, "规则自动不使用智能归组");
        self.cancel.store(false, Ordering::Release);
        let roots = guard::bindings(&c, self.lab.as_deref())?;
        let a = Active {
            config: c,
            roots,
            revision: id(),
            activated: 0,
        };
        let scan = self.list(&a, 0, false)?;
        Ok(recognition::discover(&scan.items, &a.config))
    }
    pub fn trial(&mut self, c: Config, read_limit: usize) -> Result<Scan> {
        self.trial = None;
        self.invalidate_preview();
        self.cancel.store(false, Ordering::Release);
        let roots = guard::bindings(&c, self.lab.as_deref())?;
        let a = Active {
            config: c.clone(),
            roots: roots.clone(),
            revision: id(),
            activated: 0,
        };
        // A trial is scoped to its draft permissions. It may not prime
        // a live session with evidence read under a permission not yet enabled.
        let active_cache = std::mem::take(&mut self.cache);
        let trial = self.list(&a, read_limit.min(12), false);
        self.cache = active_cache;
        let mut scan = trial?;
        scan.token = id();
        self.trial = Some(Trial {
            token: scan.token.clone(),
            config: c,
            roots,
            time: now(),
        });
        Ok(scan)
    }
    pub fn activate(&mut self, c: Config, token: &str, confirmed: &[bool]) -> Result<()> {
        self.check_log()?;
        let t = self.trial.as_ref().context("请先完成只读试跑")?;
        ensure!(
            confirmed.len() == 6 && confirmed.iter().all(|b| *b),
            "请完成所有设置"
        );
        ensure!(
            t.config == c && t.token == token && now() - t.time < 30 * 60 * 1000,
            "设置已改变或试跑已过期"
        );
        let roots = guard::bindings(&c, self.lab.as_deref())?;
        ensure!(
            roots.len() == t.roots.len()
                && roots
                    .iter()
                    .all(|(k, v)| t.roots.get(k).is_some_and(|o| o.object == v.object)),
            "目录发生变化，请重新试跑"
        );
        let a = Active {
            config: c,
            roots,
            revision: id(),
            activated: now(),
        };
        let (baseline, folders, old) = Self::baseline(&a)?;
        let remembered = self
            .pending_refs()
            .into_iter()
            .filter(|(p, obj)| baseline.get(&key(p)) == Some(obj) && !a.config.blocked(p))
            .collect::<Vec<_>>();
        let paused = self.active.is_some() && self.paused;
        self.db.install(&a, &baseline, &remembered, paused)?;
        self.active = Some(a.clone());
        self.paused = paused;
        self.stop.store(paused, Ordering::SeqCst);
        self.invalidate_preview();
        self.trial = None;
        self.semantic = Default::default();
        self.plans.clear();
        self.inbox.clear();
        self.incoming.clear();
        self.cache.clear();
        self.index = Default::default();
        self.disk_keys.clear();
        self.recent.clear();
        self.preexisting_temp = baseline
            .keys()
            .filter(|k| guard::download_temp(k))
            .cloned()
            .collect();
        self.baseline = baseline;
        self.protected_dirs = folders;
        self.old_files = old;
        self.notices.clear();
        self.watch = if paused { None } else { Some(Watch::start(&a)) };
        self.revision += 1;
        for (p, _) in remembered {
            if let Err(e) = self.review_later(&a, &p, "设置已更新，等待确认") {
                self.notice(format!("待核对文件需重新检查 · {e}"))
            }
        }
        self.save_inbox()?;
        Ok(())
    }
    fn baseline(a: &Active) -> Result<(HashMap<String, String>, usize, usize)> {
        let mut map = HashMap::new();
        let mut folders = 0;
        let mut files = 0;
        for s in &a.config.sources {
            guard::verify_root(a, s)?;
            for row in fs::read_dir(s)? {
                let path = row?.path();
                if let Ok(st) = guard::regular(&path) {
                    if st.directory {
                        folders += 1
                    } else if !guard::is_temp(&label(&path)) {
                        files += 1
                    }
                    map.insert(key(&path), st.object);
                }
            }
        }
        Ok((map, folders, files))
    }
    fn save_baseline(&self) -> Result<()> {
        self.db.set("baseline", &self.baseline)
    }
    fn pending_refs(&self) -> Vec<(PathBuf, String)> {
        self.inbox
            .values()
            .filter_map(|id| {
                self.plans
                    .get(id)
                    .map(|p| (p.item.from.clone(), p.stamp.object.clone()))
            })
            .chain(
                self.incoming
                    .values()
                    .map(|v| (v.path.clone(), v.stamp.object.clone())),
            )
            .collect()
    }
    fn save_inbox(&self) -> Result<()> {
        self.db.set("inbox", &self.pending_refs())
    }
    fn rebaseline(&mut self, restore: bool) -> Result<()> {
        let Some(a) = self.active.clone() else {
            return Ok(());
        };
        self.watch = None;
        match Self::baseline(&a) {
            Ok((baseline, folders, old)) => {
                self.preexisting_temp = baseline
                    .keys()
                    .filter(|k| guard::download_temp(k))
                    .cloned()
                    .collect();
                self.baseline = baseline;
                self.protected_dirs = folders;
                self.old_files = old;
                if restore {
                    let former = self.db.get::<HashMap<String, String>>("baseline")?;
                    let pending = self
                        .db
                        .get::<Vec<(PathBuf, String)>>("inbox")?
                        .unwrap_or_default();
                    let waiting: HashSet<String> = pending.into_iter().map(|(_, i)| i).collect();
                    let mut backfill = vec![];
                    for s in &a.config.sources {
                        for row in fs::read_dir(s)?.flatten() {
                            let p = row.path();
                            let k = key(&p);
                            if let Some(obj) = self.baseline.get(&k) {
                                if waiting.contains(obj)
                                    || former.as_ref().is_some_and(|f| f.get(&k) != Some(obj))
                                {
                                    backfill.push(p);
                                }
                            }
                        }
                    }
                    for (_, id) in self.inbox.drain() {
                        self.plans.remove(&id);
                    }
                    for p in backfill {
                        self.review_later(&a, &p, "重启或暂停期间到达，保留原位")?
                    }
                }
                if !self.paused {
                    self.watch = Some(Watch::start(&a));
                }
                self.save_baseline()?;
                self.save_inbox()?;
            }
            Err(e) => {
                self.notice(format!("目录授权需复核 · {e}"));
                self.paused = true;
                self.stop.store(true, Ordering::SeqCst);
                self.db.set("paused", &true)?;
            }
        }
        Ok(())
    }
    fn insight(&mut self, a: &Active, path: &Path, s: &Stamp, read: bool) -> Insight {
        if a.config.mode == Mode::Rules {
            return Insight::default();
        }
        if !a.config.read_content {
            return recognition::analyze(path, None);
        }
        let k = key(path);
        if let Some((old, cached)) = self.cache.get(&k) {
            if old == s {
                return cached.clone();
            }
        }
        if read && crate::media::supports(path, a.config.media_tags) && s.size > 0 {
            let value = self.interpret(
                path,
                crate::media::read(path, s, a.config.media_tags, &self.cancel),
            );
            if !self.cancel.load(Ordering::Acquire) {
                self.remember_read(
                    k,
                    s,
                    value.clone(),
                    a.config.may_save_titles()
                        && self
                            .active
                            .as_ref()
                            .is_some_and(|v| v.revision == a.revision),
                );
            }
            return value;
        }
        recognition::analyze(path, None)
    }
    fn is_held(&self, s: &Stamp) -> bool {
        self.holds.contains(&s.object)
    }
    fn prepare(
        &mut self,
        a: &Active,
        path: &Path,
        s: Stamp,
        parents: &[Binding],
        paths: &mut Paths,
        analysis: Analysis<'_>,
    ) -> Plan {
        let mut item = archive::empty_item(path, &s);
        let n = &item.name;
        if s.directory {
            item.block(State::Protected, "文件夹默认保留原位，不读取内部文件")
        } else if a.config.blocked(path) || guard::dangerous_file(path) {
            item.block(State::Protected, "工程、系统或配套资源受保护")
        } else if guard::has_companion(path) {
            item.block(
                State::Protected,
                "找到同名字幕、歌词、照片附件或分卷，整套保留原位",
            )
        } else if guard::is_temp(n) || s.size == 0 {
            item.block(State::Waiting, "临时文件或空占位项，稍后再看")
        } else if n.starts_with('.') || guard::valid_part(n).is_err() {
            item.block(State::Protected, "保留原始名称和位置")
        }
        let blocked = matches!(item.state, State::Protected | State::Waiting);
        let mut plan = Plan::new(item, s.clone(), parents.to_vec(), a);
        if blocked {
            return plan;
        }
        let isolated = self.review_only.contains(&s.object);
        let mut insight = if a.config.mode == Mode::Rules {
            Insight::default()
        } else if isolated || self.is_held(&s) {
            recognition::analyze(path, None)
        } else {
            self.insight(a, path, &s, analysis.read)
        };
        if let Some(anchor) = analysis.bundle.filter(|b| {
            !isolated && a.config.mode != Mode::Rules && !b.is_empty() && insight.bundle.is_empty()
        }) {
            insight.bundle.clone_from(anchor)
        }
        if a.config.mode != Mode::Rules
            && a.config.read_content
            && !insight.title.is_empty()
            && insight.media_folder.is_empty()
            && !insight.conflict
            && insight.bundle.is_empty()
            && !self.is_held(&s)
        {
            let possible = recognition::related_candidates(&a.config.topics, path, &insight);
            insight.related = self.semantic.related(&insight.title, &possible);
        }
        if let Err(e) = plan.propose(a, &self.db, paths, insight) {
            if e.is::<archive::UnboundDirectory>()
                && !plan.item.insight.bundle.is_empty()
                && !plan.item.insight.uncertain
                && !self.is_held(&s)
            {
                if let Some(folder) = plan.item.to.as_ref().and_then(|p| p.parent()) {
                    if let Ok(stamp) = guard::regular(folder) {
                        if stamp.directory {
                            plan.item.existing = true;
                            plan.item.existing_object = stamp.object;
                        }
                    }
                }
            }
            plan.item.block(State::Conflict, e.to_string());
        }
        if plan.item.insight.uncertain && plan.item.state != State::Conflict {
            plan.item
                .block(State::Review, "标题未通过双重核对，确认后才能整理");
        }
        if isolated {
            plan.item.insight.conflict = true;
            plan.item.group.clear();
            plan.item.existing = false;
            plan.item.automatic = false;
            if plan.item.state != State::Conflict {
                plan.item
                    .block(State::Review, "疑似解压或配套文件，已保留原位。请逐份核对");
            }
        }
        if self.is_held(&s) && plan.item.state != State::Conflict {
            plan.item
                .block(State::Held, "你选择过保留或已移回，自动整理会跳过此项");
        }
        plan
    }
    /// Pre-read only the requested page. Both the planner and the group index
    /// then see identical, stamp-checked evidence, including previous pages.
    fn index_batch<'a>(
        &mut self,
        a: &Active,
        files: impl Iterator<Item = (&'a Path, &'a Stamp)>,
        limit: usize,
    ) -> Result<(HashMap<String, String>, usize)> {
        if a.config.mode == Mode::Rules {
            return Ok((HashMap::new(), 0));
        }
        let files: Vec<_> = files
            .filter(|(p, st)| {
                !st.directory
                    && st.size > 0
                    && !self.is_held(st)
                    && !self.review_only.contains(&st.object)
                    && !a.config.blocked(p)
                    && !self.incoming.contains_key(&key(p))
                    && !guard::dangerous_file(p)
                    && !guard::has_companion(p)
                    && !guard::is_temp(&label(p))
                    && guard::valid_part(&label(p)).is_ok()
            })
            .collect();
        let mut reads = 0;
        if a.config.read_content && limit > 0 {
            for &(p, st) in &files {
                if self.cancel.load(Ordering::Acquire) {
                    bail!("已取消识别，文件保持原位")
                }
                if !crate::media::supports(p, a.config.media_tags)
                    || self.cache.get(&key(p)).is_some_and(|(s, _)| s == st)
                {
                    continue;
                }
                self.insight(a, p, st, true);
                reads += 1;
                if reads >= limit {
                    break;
                }
            }
        }
        let groups = recognition::with_titles(files.into_iter().map(|(p, st)| {
            let info = self
                .cache
                .get(&key(p))
                .filter(|(s, _)| a.config.read_content && st == s)
                .map(|(_, i)| i);
            (p, info)
        }));
        Ok((groups, reads))
    }
    fn list(&mut self, a: &Active, read_limit: usize, retain: bool) -> Result<Scan> {
        let mut scan = Scan {
            items: vec![],
            total: 0,
            remaining: 0,
            indexed: 0,
            folders: 0,
            ignored: 0,
            warnings: vec![],
            token: String::new(),
        };
        let mut paths = Paths::default();
        let mut todo = vec![];
        for root in &a.config.sources {
            guard::verify_root(a, root)?;
            let (parents, _) = guard::folders(root, false)?;
            let mut files: Vec<_> = fs::read_dir(root)?
                .filter_map(|r| r.ok())
                .map(|e| e.path())
                .collect();
            files.sort_by_cached_key(|p| {
                (
                    !recognition::generic_name(p),
                    !recognition::opaque_name(p),
                    label(p).to_lowercase(),
                )
            });
            for p in files {
                if self.cancel.load(Ordering::Acquire) {
                    bail!("已取消预演，文件保持原位")
                }
                scan.total += 1;
                let s = match guard::regular(&p) {
                    Ok(s) => s,
                    Err(_) => {
                        scan.ignored += 1;
                        continue;
                    }
                };
                if s.directory {
                    scan.folders += 1;
                }
                todo.push((p, s, parents.clone()));
            }
        }
        let mut names_only;
        let a = if !retain && read_limit == 0 {
            names_only = a.clone();
            names_only.config.read_content = false;
            &names_only
        } else {
            a
        };
        if retain {
            let current: HashMap<_, _> = todo.iter().map(|(p, s, _)| (key(p), s)).collect();
            let mut stale = Vec::new();
            self.cache.retain(|k, (st, _)| {
                let keep = current.get(k).is_some_and(|s| *s == st)
                    && !self.holds.contains(&st.object)
                    && !self.review_only.contains(&st.object);
                if !keep && self.disk_keys.contains(k) {
                    stale.push(k.clone());
                }
                keep
            });
            for k in stale {
                self.db.forget_heading(&k)?;
                self.disk_keys.remove(&k);
            }
        }
        let (bundles, reads) =
            self.index_batch(a, todo.iter().map(|(p, s, _)| (p.as_path(), s)), read_limit)?;
        let mut seen = HashMap::<String, usize>::new();
        if retain {
            let active: HashSet<_> = self.inbox.values().cloned().collect();
            self.plans.retain(|id, _| active.contains(id));
        }
        let mut queue = Vec::new();
        for (p, s, parents) in todo {
            if retain && self.index_candidate(a, &p, &s) {
                if self.cache.get(&key(&p)).is_some_and(|(st, _)| st == &s) {
                    scan.indexed += 1;
                } else {
                    queue.push((p.clone(), s.clone()));
                }
            }
            if self.cancel.load(Ordering::Acquire) {
                bail!("已取消预演，文件保持原位")
            }
            let mut plan = self.prepare(
                a,
                &p,
                s,
                &parents,
                &mut paths,
                Analysis {
                    read: false,
                    bundle: bundles.get(&key(&p)),
                },
            );
            if let Some(incoming) = self.incoming.get(&key(&p)) {
                plan.item.remaining = a
                    .config
                    .grace_secs
                    .saturating_sub(((now() - incoming.since).max(0) / 1000) as u32);
                plan.item.block(State::Waiting, "还在下载后的使用时间内");
            }
            if let Some(dst) = &plan.item.to {
                if let Some(i) = seen.insert(key(dst), scan.items.len()) {
                    let other = &mut scan.items[i];
                    other.block(State::Conflict, "这批文件有相同的目标名，未覆盖");
                    if let Some(prev) = self.plans.get_mut(&other.id) {
                        prev.item = other.clone();
                    }
                    plan.item
                        .block(State::Conflict, "这批文件有相同的目标名，未覆盖");
                }
            }
            if retain
                && plan.item.state == State::Review
                && plan.item.to.is_some()
                && !plan.item.insight.uncertain
                && !plan.item.insight.conflict
            {
                plan.item.state = State::Ready;
            }
            plan.item.identity = Self::identity_for(&plan.item.from, &plan.stamp);
            if retain {
                plan.item.preview_version = self.version_for(Some(a), &plan.item.id, &plan.stamp);
            }
            scan.items.push(plan.item.clone());
            if retain {
                self.plans.insert(plan.item.id.clone(), plan);
            }
        }
        if scan.ignored > 0 {
            scan.warnings.push(format!(
                "已跳过 {} 个隐藏、链接或不可读取的项目",
                scan.ignored
            ))
        }
        if a.config.read_content {
            scan.warnings.push(format!(
                "本次新增 {} 项本地内容分析，其余使用已识别信息或文件名",
                reads
            ));
        }
        if retain {
            scan.remaining = queue.len();
            scan.token = id();
            self.preview_ids = scan.items.iter().map(|i| i.id.clone()).collect();
            self.index.preview = scan.token.clone();
            self.index.candidates = queue;
            self.old_files = scan
                .items
                .iter()
                .filter(|i| !i.directory && i.state != State::Waiting)
                .count();
            self.protected_dirs = scan.folders;
            self.revision += 1;
        }
        Ok(scan)
    }
    pub fn scan(&mut self, limit: usize) -> Result<Scan> {
        self.cancel.store(false, Ordering::Release);
        let a = self.active.clone().context("请先完成设置")?;
        self.invalidate_preview();
        self.list(&a, limit.min(64), true)
    }
    /// Re-plan just the inbox. Refresh does not promote a missed download into an automatic move.
    pub fn refresh_inbox(&mut self, limit: usize) -> Result<()> {
        self.invalidate_preview();
        self.cancel.store(false, Ordering::Release);
        let a = self.active.clone().context("请先完成设置")?;
        let mut files: Vec<_> = self
            .inbox
            .values()
            .filter_map(|id| {
                self.plans
                    .get(id)
                    .map(|v| (v.item.from.clone(), v.stamp.clone()))
            })
            .collect();
        files.sort_by_cached_key(|(p, _)| {
            (
                !recognition::generic_name(p),
                !recognition::opaque_name(p),
                key(p),
            )
        });
        let mut todo = vec![];
        let mut parents = HashMap::new();
        for (p, st) in &files {
            let dir = p.parent().context("来源不可用")?;
            if !parents.contains_key(dir) {
                guard::verify_root(&a, dir)?;
                parents.insert(dir.to_path_buf(), guard::folders(dir, false)?.0);
            }
            if matches!(guard::regular(p),Ok(s) if *st==s)
                && !self.is_held(st)
                && !self.incoming.contains_key(&key(p))
            {
                todo.push((p, st));
            }
        }
        let (groups, _) = self.index_batch(
            &a,
            todo.iter().map(|(p, s)| (p.as_path(), *s)),
            limit.min(64),
        )?;
        let mut paths = Paths::default();
        let mut revised: Vec<Plan> = Vec::new();
        let mut targets = HashMap::<String, usize>::new();
        for (p, st) in todo {
            if self.cancel.load(Ordering::Acquire) {
                bail!("已取消识别，文件保持原位")
            }
            let k = key(p);
            let mut v = self.prepare(
                &a,
                p,
                st.clone(),
                &parents[p.parent().unwrap()],
                &mut paths,
                Analysis {
                    read: false,
                    bundle: groups.get(&k),
                },
            );
            v.item.scope = "新增".into();
            v.item.automatic = false;
            if let Some(to) = &v.item.to {
                if let Some(index) = targets.insert(key(to), revised.len()) {
                    revised[index]
                        .item
                        .block(State::Conflict, "多份文件建议使用同一个名字");
                    v.item.block(State::Conflict, "多份文件建议使用同一个名字");
                }
            }
            revised.push(v);
        }
        for (_, id) in self.inbox.drain() {
            self.plans.remove(&id);
        }
        for p in revised {
            self.enqueue(p)
        }
        self.revision += 1;
        self.save_inbox()
    }
    pub fn inspect_dir(&mut self, item_id: &str, target: PathBuf, folder: String) -> Result<Item> {
        let a = self.active.clone().context("未完成设置")?;
        let mut p = self.plans.get(item_id).context("目录记录已失效")?.clone();
        ensure!(
            p.item.directory && p.item.state == State::Protected,
            "仅供普通目录一次性预检"
        );
        ensure!(
            p.revision == a.revision && guard::regular(&p.item.from)? == p.stamp,
            "目录已改变"
        );
        guard::verify_root(&a, p.item.from.parent().context("无效来源")?)?;
        ensure!(
            !guard::has_project_ancestor(&p.item.from) && !guard::project_marker(&p.item.name),
            "该项目保持原位"
        );
        ensure!(
            a.config
                .routes
                .iter()
                .any(|r| r.enabled && key(&r.root) == key(&target)),
            "请选择已确认的接收位置"
        );
        p.tree = Some(guard::tree_fingerprint(&p.item.from, &a.config)?);
        let name = p.item.name.clone();
        p.target(
            &a,
            &self.db,
            &mut Paths::default(),
            Proposed {
                root: &target,
                folder: &folder,
                name: &name,
                explicit: true,
            },
        )?;
        p.item.id = id();
        p.item.reason = "整目录一次性移动，内部结构保持不变".into();
        p.item.state = State::Review;
        p.item.automatic = false;
        p.expires = now() + 120_000;
        let item = self.replace_plan(item_id, p);
        Ok(item)
    }
    pub fn customize(&mut self, choice: &Choice) -> Result<Item> {
        let a = self.active.clone().context("未完成设置")?;
        let mut p = self
            .plans
            .get(&choice.id)
            .context("此预览已过期")?
            .customize(choice, &a, &self.db)?;
        p.item.id = id();
        let item = self.replace_plan(&choice.id, p);
        Ok(item)
    }
    pub fn keep(&mut self, ids: &[String], hold: bool) -> Result<()> {
        ensure!(!ids.is_empty() && ids.len() <= 10_000, "请重新选择文件");
        let mut files = Vec::with_capacity(ids.len());
        for id in ids {
            let p = self.plans.get(id).context("记录已过期，请刷新")?;
            ensure!(
                !p.stamp.directory && p.item.state != State::Protected,
                "系统保护项不能解锁"
            );
            ensure!(
                p.expires > now() && guard::regular(&p.item.from).is_ok_and(|s| s == p.stamp),
                "文件已经变化，请刷新后再试"
            );
            files.push((p.stamp.object.clone(), key(&p.item.from)));
        }
        self.db.set_holds(&files, hold)?;
        let mut modified = HashSet::new();
        for (object, k) in files {
            if hold {
                self.cache.remove(&k);
                self.disk_keys.remove(&k);
                self.holds.insert(object.clone());
            } else {
                self.holds.remove(&object);
            }
            self.inbox.remove(&k);
            self.incoming.remove(&k);
            modified.insert(object);
        }
        // Retire only the plans of the files that were kept or released;
        // other items in the checklist keep their versions and previews.
        let mut removed = Vec::new();
        self.plans.retain(|id, p| {
            if modified.contains(&p.stamp.object) {
                removed.push(id.clone());
                false
            } else {
                true
            }
        });
        if self
            .preview
            .as_ref()
            .is_some_and(|l| removed.contains(&l.id))
        {
            self.cancel_active_preview();
            self.preview = None;
            self.preview_seq = self.preview_seq.wrapping_add(1);
        }
        self.save_inbox()?;
        self.revision += 1;
        Ok(())
    }
    fn mark_applied(&mut self, p: &Plan) {
        let path = key(&p.item.from);
        self.baseline.remove(&path);
        self.inbox.remove(&path);
        self.incoming.remove(&path);
        self.holds.insert(p.stamp.object.clone());
        self.plans.remove(&p.item.id);
        self.cache.remove(&path);
        if self.disk_keys.remove(&path) && self.db.forget_heading(&path).is_err() {
            self.notice("已归档，旧标题索引待清理".into());
        }
        if p.item.directory {
            self.protected_dirs = self.protected_dirs.saturating_sub(1)
        } else {
            self.old_files = self.old_files.saturating_sub(1)
        }
        self.revision += 1;
    }
    pub fn commit(&mut self, ids: &[String], folder_confirmed: bool) -> Result<Report> {
        self.commit_with_progress(ids, folder_confirmed, |_| {})
    }
    pub fn commit_with_progress(
        &mut self,
        ids: &[String],
        folder_confirmed: bool,
        mut emit: impl FnMut(BatchProgress),
    ) -> Result<Report> {
        self.cancel.store(false, Ordering::Release);
        let a = self.active.clone().context("请先完成设置")?;
        ensure!(
            !ids.is_empty() && ids.len() <= 10000,
            "每次请确认 1 至 10000 项"
        );
        self.check_log()?;
        self.invalidate_preview();
        let mut report = Report {
            batch: id(),
            ..Default::default()
        };
        let mut seen = HashSet::new();
        let plans: Vec<_> = ids
            .iter()
            .map(|i| self.plans.get(i).cloned().context("预览已过期，请重新检查"))
            .collect::<Result<_>>()?;
        ensure!(
            plans.iter().all(|p| !p.item.directory) || (ids.len() == 1 && folder_confirmed),
            "目录必须单独确认"
        );
        let mut checks = guard::BatchChecks::for_count(plans.len());
        for (processed, p) in plans.into_iter().enumerate() {
            emit(BatchProgress {
                processed,
                total: ids.len(),
                done: report.done,
            });
            if self.cancel.load(Ordering::Acquire) {
                report.stopped = ids.len() - processed;
                break;
            }
            if !seen.insert(p.stamp.object.clone()) {
                report
                    .issues
                    .push(format!("{} · 重复的预览项，已跳过", p.item.name));
                continue;
            }
            if self.incoming.contains_key(&key(&p.item.from)) {
                report
                    .issues
                    .push(format!("{} · 文件刚刚发生变化，请稍后刷新", p.item.name));
                continue;
            }
            match archive::apply(&self.db, &p, &a, &report.batch, false, &mut checks) {
                Ok(_) => {
                    report.done += 1;
                    self.mark_applied(&p);
                }
                Err(e) => {
                    report.issues.push(format!("{} · {}", p.item.name, e));
                    if e.is::<archive::Interrupted>() || e.is::<rusqlite::Error>() {
                        self.pause_after_interruption();
                        report.stopped = ids.len() - processed - 1;
                        break;
                    }
                }
            }
        }
        self.save_baseline()?;
        self.save_inbox()?;
        self.revision += 1;
        if report.stopped == 0 {
            emit(BatchProgress {
                processed: ids.len(),
                total: ids.len(),
                done: report.done,
            });
        }
        Ok(report)
    }
    pub fn undo(&mut self, ids: &[String]) -> Result<Report> {
        self.undo_with_progress(ids, |_| {})
    }
    pub fn undo_with_progress(
        &mut self,
        ids: &[String],
        mut emit: impl FnMut(BatchProgress),
    ) -> Result<Report> {
        self.cancel.store(false, Ordering::Release);
        self.check_log()?;
        self.invalidate_preview();
        let a = self.active.clone().context("配置暂不可用")?;
        let mut report = Report::default();
        let mut batches = HashSet::new();
        let mut checks = guard::BatchChecks::for_count(ids.len());
        for (processed, i) in ids.iter().enumerate() {
            emit(BatchProgress {
                processed,
                total: ids.len(),
                done: report.done,
            });
            if self.cancel.load(Ordering::Acquire) {
                report.stopped = ids.len() - processed;
                break;
            }
            let rec = match self.db.record(i) {
                Ok(r) => r,
                Err(e) => {
                    report.issues.push(format!(
                        "第 {} 项 · 未能重新核对撤销记录 · {e}",
                        processed + 1
                    ));
                    continue;
                }
            };
            let object = rec.stamp.object.clone();
            let name = label(&rec.entry.source);
            match archive::undo(&self.db, &a, rec, &mut checks) {
                Ok(e) => {
                    self.baseline.insert(key(&e.source), object.clone());
                    self.holds.insert(object);
                    if e.directory {
                        self.protected_dirs += 1
                    } else {
                        self.old_files += 1
                    }
                    report.done += 1;
                    batches.insert(e.batch);
                }
                Err(e) => {
                    report.issues.push(format!("{name} · {e}"));
                    if e.is::<archive::Interrupted>() || e.is::<rusqlite::Error>() {
                        self.pause_after_interruption();
                        report.stopped = ids.len() - processed - 1;
                        break;
                    }
                }
            }
        }
        drop(checks);
        for b in batches {
            if let Err(e) = archive::tidy_empty(&self.db, &b) {
                report.issues.push(format!("空目录保持原位 · {e}"));
            }
        }
        self.save_baseline()?;
        self.revision += 1;
        if report.stopped == 0 {
            emit(BatchProgress {
                processed: ids.len(),
                total: ids.len(),
                done: report.done,
            });
        }
        Ok(report)
    }
}

impl Engine {
    fn review_later(&mut self, a: &Active, p: &Path, why: &str) -> Result<()> {
        let Ok(s) = guard::regular(p) else {
            return Ok(());
        };
        if s.directory
            || self.is_held(&s)
            || guard::dangerous_file(p)
            || guard::is_temp(&label(p))
            || s.size == 0
            || a.config.blocked(p)
        {
            return Ok(());
        }
        let parents = guard::folders(p.parent().context("来源不可用")?, false)?.0;
        let mut plan = self.prepare(
            a,
            p,
            s,
            &parents,
            &mut Paths::default(),
            Analysis::default(),
        );
        plan.item.scope = "新增".into();
        plan.item.automatic = false;
        if !matches!(plan.item.state, State::Conflict | State::Protected) {
            plan.item.reason = format!("{} · {}", why, plan.item.reason);
        }
        self.enqueue(plan);
        Ok(())
    }
    fn enqueue(&mut self, p: Plan) {
        if let Some(id) = self.inbox.insert(key(&p.item.from), p.item.id.clone()) {
            self.plans.remove(&id);
        }
        self.plans.insert(p.item.id.clone(), p);
        self.revision += 1;
    }
    fn observe(&mut self, a: &Active, p: &Path, verified: bool, at: i64) -> Result<()> {
        let Some(parent) = p.parent() else {
            return Ok(());
        };
        if !a.config.sources.iter().any(|r| key(r) == key(parent)) || a.config.blocked(p) {
            return Ok(());
        }
        if guard::is_temp(&label(p)) {
            return Ok(());
        }
        let Ok(s) = guard::regular(p) else {
            return Ok(());
        };
        let k = key(p);
        let obj = s.object.clone();
        let was = self.baseline.insert(k.clone(), obj.clone());
        if self.is_held(&s) {
            self.incoming.remove(&k);
            return Ok(());
        }
        if s.directory && self.db.managed(p)?.as_deref() == Some(&s.object) {
            return Ok(());
        }
        if let Some(known) = self.incoming.get_mut(&k) {
            if known.stamp.object == s.object {
                if known.stamp != s {
                    known.stamp = s;
                    known.since = at;
                    known.stable = 0;
                }
                known.verified |= verified;
                return Ok(());
            }
        }
        if was.as_deref() == Some(&obj) {
            return Ok(());
        }
        if let Some(old) = self.inbox.remove(&k) {
            self.plans.remove(&old);
            self.cache.remove(&k);
        }
        self.incoming.remove(&k);
        let dir = key(parent);
        let marker = guard::project_marker(&label(p)) || guard::dangerous_file(p);
        let group = self.recent.entry(dir.clone()).or_default();
        group.retain(|(t, _, _)| at - *t < 12_000);
        group.push((at, obj, marker || s.directory));
        let risky = group.iter().any(|x| x.2) || group.len() >= 7;
        if risky {
            for v in self.incoming.values_mut() {
                if v.path.parent().is_some_and(|q| key(q) == dir) {
                    v.risky = true;
                }
            }
        }
        if s.directory {
            self.protected_dirs += 1;
            self.revision += 1;
            return Ok(());
        }
        if marker {
            return Ok(());
        }
        self.old_files += 1;
        self.incoming.insert(
            k,
            Incoming {
                stamp: s,
                path: p.to_owned(),
                since: at,
                verified,
                risky,
                stable: 0,
            },
        );
        self.revision += 1;
        Ok(())
    }
    fn gone(&mut self, p: &Path) {
        let k = key(p);
        self.preexisting_temp.remove(&k);
        self.incoming.remove(&k);
        self.baseline.remove(&k);
        self.cache.remove(&k);
        if let Some(i) = self.inbox.remove(&k) {
            self.plans.remove(&i);
        }
        self.revision += 1;
    }
    pub fn tick(&mut self, at: i64) -> Result<bool> {
        self.semantic.release(at);
        let start = self.revision;
        if self.paused || self.stop.load(Ordering::Acquire) || self.active.is_none() {
            return Ok(false);
        }
        let a = self.active.clone().unwrap();
        // Cancelling a previous foreground preview must not cancel the next download's reader.
        self.cancel.store(false, Ordering::Release);
        let events = self.watch.as_mut().map(Watch::events).unwrap_or_default();
        let changed = !events.is_empty();
        let previous_risks = self.review_only.len();
        if changed {
            for root in &a.config.sources {
                guard::verify_root(&a, root)?;
            }
        }
        for e in events {
            match e {
                Event::New(p) | Event::Change(p) => self.observe(&a, &p, false, at)?,
                Event::Gone(p) => self.gone(&p),
                Event::Pair(prev, p) => {
                    let trusted = guard::download_temp(&label(&prev))
                        && prev.parent() == p.parent()
                        && !guard::is_temp(&label(&p))
                        && !self.preexisting_temp.contains(&key(&prev));
                    self.gone(&prev);
                    self.observe(&a, &p, trusted, at)?;
                }
                Event::Lost(why) => {
                    self.notice(why);
                    self.pause(true)?;
                    return Ok(true);
                }
            }
        }
        if changed {
            // Keep extraction warnings across inbox refreshes and application restarts.
            // Object identity includes the volume, file index and creation time.
            self.review_only.extend(
                self.incoming
                    .values()
                    .filter(|v| v.risky)
                    .map(|v| v.stamp.object.clone()),
            );
            if self.review_only.len() != previous_risks {
                self.db.set("review_only", &self.review_only)?;
            }
        }
        if at - self.last_refresh > 90_000 {
            for root in &a.config.sources {
                guard::verify_root(&a, root)?;
            }
            let (map, folders, files) = Self::baseline(&a)?;
            if map != self.baseline {
                for s in &a.config.sources {
                    for p in fs::read_dir(s)?.flatten().map(|e| e.path()) {
                        if map.get(&key(&p)) != self.baseline.get(&key(&p))
                            && !self.incoming.contains_key(&key(&p))
                        {
                            self.review_later(&a, &p, "补扫发现，未获得下载完成信号")?;
                        }
                    }
                }
                self.inbox.retain(|k, _| map.contains_key(k));
                self.baseline = map;
                self.save_baseline()?;
                self.save_inbox()?;
                self.revision += 1;
            }
            self.protected_dirs = folders;
            self.old_files = files;
            self.last_refresh = at;
        }
        let mut ready = vec![];
        let mut expired = vec![];
        let mut heavy = 0;
        for (k, v) in self.incoming.iter_mut() {
            let Ok(current) = guard::regular(&v.path) else {
                expired.push(k.clone());
                continue;
            };
            if current.object != v.stamp.object {
                expired.push(k.clone());
                continue;
            }
            if current != v.stamp {
                v.stamp = current;
                v.since = at;
                v.stable = 0;
                continue;
            }
            v.stable = v.stable.saturating_add(1);
            if v.stamp.size == 0 {
                if at - v.since > 3_600_000 {
                    expired.push(k.clone())
                }
                continue;
            }
            let delay = if v.verified {
                i64::from(a.config.grace_secs) * 1000
            } else {
                5_000
            };
            if v.stable >= 2 && at - v.since >= delay && ready.len() < 512 {
                let needs_reader = !v.risky
                    && a.config.mode != Mode::Rules
                    && a.config.read_content
                    && crate::media::supports(&v.path, a.config.media_tags);
                if needs_reader && heavy >= 2 {
                    continue;
                }
                if needs_reader {
                    heavy += 1;
                }
                ready.push(k.clone())
            }
        }
        for k in expired {
            self.incoming.remove(&k);
            self.revision += 1;
        }
        let bundles = if ready.is_empty() {
            HashMap::new()
        } else {
            recognition::bundles(
                self.incoming
                    .values()
                    .filter(|v| !v.risky && !self.review_only.contains(&v.stamp.object))
                    .map(|v| v.path.as_path()),
            )
        };
        let mut pending_paths = Paths::default();
        let mut parent_cache = HashMap::new();
        for k in ready {
            if self.stop.load(Ordering::Acquire) {
                break;
            }
            let Some(v) = self.incoming.get(&k).cloned() else {
                continue;
            };
            let dir = v.path.parent().context("来源不可用")?;
            if !parent_cache.contains_key(dir) {
                guard::verify_root(&a, dir)?;
                parent_cache.insert(dir.to_path_buf(), guard::folders(dir, false)?.0);
            }
            let mut plan = self.prepare(
                &a,
                &v.path,
                v.stamp.clone(),
                &parent_cache[dir],
                &mut pending_paths,
                Analysis {
                    read: !v.risky,
                    bundle: bundles.get(&k),
                },
            );
            plan.item.scope = "新增".into();
            self.incoming.remove(&k);
            if matches!(
                plan.item.state,
                State::Protected | State::Held | State::Waiting
            ) {
                self.revision += 1;
                continue;
            }
            if !v.verified || v.risky {
                let why = if v.risky {
                    "可能是解压或配套文件，整批保留原位"
                } else {
                    "未观察到完整的下载收尾过程，等待确认"
                };
                if v.risky {
                    plan.item.insight.conflict = true;
                }
                if plan.item.state != State::Conflict {
                    let reason = if v.risky || plan.item.insight.uncertain {
                        why.to_string()
                    } else {
                        format!("{} · {why}", plan.item.reason)
                    };
                    plan.item.block(State::Review, reason);
                }
            }
            if plan.item.automatic && guard::stable_read(&v.path, &v.stamp).is_err() {
                plan.item
                    .block(State::Review, "文件当前正在使用，已保留原位")
            }
            if self.stop.load(Ordering::Acquire) {
                plan.item.block(State::Review, "自动整理已暂停")
            }
            if plan.item.automatic && self.watch.as_mut().is_some_and(|w| w.risky_changes(dir)) {
                plan.item
                    .block(State::Review, "识别期间来源又出现变化，暂存原位核对");
            }
            // An event during OCR may be a late project marker, so defer this write when
            // the root acquired development markers, even if the file itself did not change.
            if plan.item.automatic && guard::has_project_ancestor(dir) {
                plan.item
                    .block(State::Review, "周围出现工程文件，整批保留原位");
            }
            if plan.item.automatic {
                match archive::apply(
                    &self.db,
                    &plan,
                    &a,
                    &id(),
                    true,
                    &mut guard::BatchChecks::default(),
                ) {
                    Ok(_) => {
                        self.mark_applied(&plan);
                        continue;
                    }
                    Err(e) if e.is::<archive::Interrupted>() || e.is::<rusqlite::Error>() => {
                        self.pause_after_interruption();
                        break;
                    }
                    Err(e) => plan.item.block(State::Conflict, e.to_string()),
                }
            }
            self.enqueue(plan);
        }
        if self.revision != start {
            self.save_inbox()?;
        }
        if self.revision != start || changed {
            self.save_baseline()?;
        }
        Ok(self.revision != start)
    }
    pub fn locate(&self, id: &str, history: bool) -> Result<PathBuf> {
        let (p, s) = if let Some(obj) = id.strip_prefix("wait-").filter(|_| !history) {
            let f = self
                .incoming
                .values()
                .find(|v| v.stamp.object == obj)
                .context("观察已结束，请刷新")?;
            (f.path.clone(), f.stamp.clone())
        } else if history {
            let r = self.db.record(id)?;
            let p = if r.entry.status == "undone" {
                r.entry.source
            } else {
                r.entry.destination
            };
            (p, r.stamp)
        } else {
            let plan = self.plans.get(id).context("预览已失效，请刷新")?;
            (plan.item.from.clone(), plan.stamp.clone())
        };
        guard::folders(p.parent().context("无效路径")?, false)?;
        let st = guard::stamp(&p).context("文件可能已被移走，原路径仍保留在历史记录里")?;
        ensure!(st.object == s.object, "该路径已被其他文件占用");
        Ok(p)
    }
}
impl Engine {
    pub fn vision_dir(&self) -> Result<Option<PathBuf>> {
        Ok(self
            .db
            .get::<PathBuf>("vision")?
            .filter(|p| p.join("sift-vision.exe").is_file())
            .or_else(|| {
                self.managed_vision
                    .clone()
                    .filter(|p| p.join("sift-vision.exe").is_file())
            })
            .or_else(crate::vision::autodetect))
    }
    pub fn set_vision(&mut self, dir: &Path) -> Result<()> {
        self.cancel.store(false, Ordering::Release);
        let _pins = crate::vision::verify(dir, &self.cancel)?;
        self.db.set("vision", &dir.to_path_buf())?;
        self.revision += 1;
        Ok(())
    }
    pub fn deep_review(&mut self, item_id: &str) -> Result<Item> {
        self.cancel.store(false, Ordering::Release);
        let a = self.active.clone().context("请先完成设置")?;
        ensure!(
            a.config.mode != Mode::Rules && a.config.read_content,
            "请先允许本机内容识别"
        );
        let old = self
            .plans
            .get(item_id)
            .context("预览已失效，请刷新")?
            .clone();
        let p = &old.item.from;
        ensure!(
            !old.stamp.directory
                && !matches!(
                    old.item.state,
                    State::Protected | State::Waiting | State::Held
                )
                && !guard::dangerous_file(p)
                && !guard::has_companion(p)
                && !a.config.blocked(p),
            "此文件受保护，无法识别"
        );
        ensure!(
            old.revision == a.revision
                && !self.incoming.contains_key(&key(p))
                && !self.review_only.contains(&old.stamp.object)
                && !self.is_held(&old.stamp),
            "文件状态已改变，请刷新"
        );
        let dir = p.parent().context("来源不可用")?;
        ensure!(
            a.config.sources.iter().any(|r| key(r) == key(dir)),
            "来源未授权"
        );
        guard::verify_root(&a, dir)?;
        let parents = guard::folders(dir, false)?.0;
        let _locks = guard::HeldDirs::lock(&parents)?;
        let pack = self
            .vision_dir()?
            .context("请先在设置里选择 GLM-OCR 增强包")?;
        let reading = crate::vision::read(&pack, p, &old.stamp, &self.cancel)?;
        let mut insight = recognition::analyze(p, Some(&reading));
        if !insight.conflict && insight.topic.is_empty() {
            if let Some(label) = self.semantic.suggest(&insight.title) {
                insight.topic = label;
                insight.origin.push_str(" · BGE 中文语义");
            }
        }
        self.cache.insert(key(p), (old.stamp.clone(), insight));
        let mut new = self.prepare(
            &a,
            p,
            old.stamp.clone(),
            &parents,
            &mut Paths::default(),
            Analysis {
                read: false,
                bundle: Some(&old.item.insight.bundle),
            },
        );
        new.item.scope = old.item.scope.clone();
        new.item.automatic = false;
        if !matches!(new.item.state, State::Conflict | State::Protected) {
            new.item.block(
                State::Review,
                "GLM-OCR 的建议需要你确认，本次复核没有移动文件",
            );
        }
        let item = self.replace_plan(&old.item.id, new);
        Ok(item)
    }
    /// Read-only preview begins here. Only a plan item id and the current
    /// preview version are accepted; the client never supplies a path.
    pub fn preview_begin(&mut self, id: &str, version: &str) -> Result<PreviewJob> {
        // Any new request cancels the previous reader task, releases its lease
        // and invalidates its job.
        self.cancel_active_preview();
        self.preview = None;
        self.preview_seq = self.preview_seq.wrapping_add(1);
        let a = self.active.clone().context("请先完成设置")?;
        ensure!(
            a.config.mode != Mode::Rules,
            "规则自动模式只使用文件名和类型，不读取内容"
        );
        ensure!(
            a.config.read_content,
            "本机内容读取已关闭，无法查看原件。可在设置中开启「本机内容识别」"
        );
        if let Some(object) = id.strip_prefix("wait-") {
            let file = self
                .incoming
                .values()
                .find(|v| v.stamp.object == object)
                .context("文件观察已结束，请刷新后再查看")?;
            let wait_id = format!("wait-{object}");
            let expected = self.version_for(Some(&a), &wait_id, &file.stamp);
            ensure!(version == expected, "清单已更新，请重新打开这份文件");
            bail!("文件仍在下载或写入中，暂不读取内容");
        }
        let p = self
            .plans
            .get(id)
            .context("此文件已不在当前清单中，请刷新后再查看")?
            .clone();
        ensure!(
            p.item.state != State::Protected,
            "受保护对象不读取内容 · {}",
            p.item.reason
        );
        ensure!(
            p.item.state != State::Waiting,
            "文件仍在写入或等待中，暂不读取 · {}",
            p.item.reason
        );
        ensure!(!p.stamp.directory, "文件夹默认保留原位，不读取内部内容");
        let path = p.item.from.clone();
        // Companion files, risky names or write-in-progress names may have
        // changed since the plan was built; re-check them before any read.
        Self::live_protection(&path)?;
        let ext = extension(&path);
        ensure!(
            matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "txt" | "pdf"),
            "暂不支持预览此格式 · 仅支持 JPG、PNG、TXT 和 PDF 首页"
        );
        // Size/budget failures are reported by the reader stage and count as
        // read attempts; permission, protection and identity are refused here
        // before any content read is attempted.
        ensure!(p.stamp.size > 0, "空文件没有可预览的内容");
        let dir = path.parent().context("来源不可用")?;
        ensure!(
            a.config.sources.iter().any(|s| key(s) == key(dir)),
            "来源已撤销授权，未读取原件"
        );
        guard::verify_root(&a, dir).map_err(|e| anyhow!("来源当前不可用，未读取原件 · {e}"))?;
        ensure!(!a.config.blocked(&path), "该位置已排除，不读取内容");
        let current = guard::regular(&path)
            .map_err(|e| anyhow!("文件已不在原位或无法核验身份，未读取原件 · {e}"))?;
        ensure!(
            current == p.stamp,
            "文件身份已变化（可能已被替换或修改），未读取原件"
        );
        ensure!(
            p.revision == a.revision && now() < p.expires,
            "设置或清单已更新，请重新打开这份文件"
        );
        let expected = self.version_for(Some(&a), &p.item.id, &p.stamp);
        ensure!(
            version == expected,
            "清单或整理计划已更新，请重新打开这份文件"
        );
        self.preview_reads += 1;
        let seq = self.preview_seq;
        let cancel = Arc::new(AtomicBool::new(false));
        self.preview_cancel = Some(cancel.clone());
        self.preview = Some(PreviewLease {
            id: p.item.id.clone(),
            version: version.to_owned(),
        });
        Ok(PreviewJob {
            id: p.item.id.clone(),
            version: version.to_owned(),
            object: p.stamp.object.clone(),
            path,
            stamp: p.stamp,
            cancel,
            active_revision: a.revision,
            epoch: self.preview_epoch,
            seq,
        })
    }
    fn check_preview(&self, job: &PreviewJob) -> Result<()> {
        ensure!(
            self.preview_seq == job.seq,
            "预览已切换、关闭或失效，结果已丢弃"
        );
        let a = self.active.as_ref().context("设置已变化，预览结果已丢弃")?;
        ensure!(
            a.config.mode != Mode::Rules && a.config.read_content,
            "内容读取已关闭或处于规则模式，预览结果已丢弃"
        );
        ensure!(
            a.revision == job.active_revision && self.preview_epoch == job.epoch,
            "设置或清单已更新，预览结果已丢弃"
        );
        let dir = job.path.parent().context("来源不可用，预览结果已丢弃")?;
        ensure!(
            a.config.sources.iter().any(|s| key(s) == key(dir)),
            "来源已撤销授权，预览结果已丢弃"
        );
        guard::verify_root(a, dir).map_err(|e| anyhow!("来源当前不可用，预览结果已丢弃 · {e}"))?;
        ensure!(!a.config.blocked(&job.path), "该位置已排除，预览结果已丢弃");
        // A companion or protected name may appear while the reader runs.
        if let Err(e) = Self::live_protection(&job.path) {
            return Err(anyhow!("{e}，预览结果已丢弃"));
        }
        let p = self
            .plans
            .get(&job.id)
            .context("文件已不在当前清单中，预览结果已丢弃")?;
        ensure!(
            p.revision == a.revision
                && p.stamp == job.stamp
                && p.stamp.object == job.object
                && p.item.id == job.id,
            "文件或整理计划已变化，预览结果已丢弃"
        );
        ensure!(
            self.version_for(Some(a), &job.id, &job.stamp) == job.version,
            "文件或整理计划已变化，预览结果已丢弃"
        );
        ensure!(
            p.item.state != State::Protected && p.item.state != State::Waiting,
            "文件状态已变化，预览结果已丢弃"
        );
        ensure!(
            guard::regular(&job.path).is_ok_and(|s| s == job.stamp),
            "文件身份在读取期间发生变化，预览结果已丢弃"
        );
        Ok(())
    }
    /// Re-validate under the session lock before any bytes are returned. A
    /// late result from a closed, switched or revoked preview is discarded.
    pub fn preview_finish(
        &mut self,
        job: &PreviewJob,
        outcome: Result<reader::Preview>,
    ) -> Result<reader::Preview> {
        if self.preview_seq != job.seq {
            return Err(anyhow!("预览已切换、关闭或失效，结果已丢弃"));
        }
        self.preview_cancel = None;
        if let Err(e) = self.check_preview(job) {
            self.preview = None;
            return Err(e);
        }
        match outcome {
            Ok(result) => Ok(result),
            Err(e) => {
                self.preview = None;
                Err(e)
            }
        }
    }
    /// Closing or switching cancels the reader task and releases the lease.
    /// Mismatched late releases are ignored so they can never clear or cancel
    /// a newer preview of another file.
    pub fn preview_release(&mut self, id: &str, version: &str) {
        if self
            .preview
            .as_ref()
            .is_some_and(|l| l.id == id && l.version == version)
        {
            self.cancel_active_preview();
            self.preview = None;
            self.preview_seq = self.preview_seq.wrapping_add(1);
        }
    }
    pub fn preview_active(&self) -> bool {
        self.preview.is_some()
    }
}
