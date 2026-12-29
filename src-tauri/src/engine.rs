use crate::{
    archive::{self, Paths, Proposed},
    guard,
    model::*,
    reader, recognition,
    store::Store,
    watcher::{Event, Watch},
};
use anyhow::{bail, ensure, Context, Result};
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
    cache: HashMap<String, (Stamp, Insight)>,
}
impl Engine {
    pub fn open(db_path: &Path, lab: Option<PathBuf>) -> Result<Self> {
        let db = Store::open(db_path)?;
        let mut notices = db.recover()?;
        let active: Option<Active> = db.get("active")?;
        if active.is_some()
            && db
                .records(false)?
                .iter()
                .any(|r| r.entry.status == "conflict")
        {
            notices.push("有中断的操作仍需复核，请检查整理历史".into())
        }
        let paused = db.get::<bool>("paused")?.unwrap_or(false) || !notices.is_empty();
        let places = places(lab.as_deref());
        let holds = db.holds()?;
        let mut app = Self {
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
            cache: HashMap::new(),
        };
        if app.active.is_some() {
            app.rebaseline(true)?;
        }
        Ok(app)
    }
    pub fn state(&self) -> Result<Snapshot> {
        let mut inbox: Vec<Item> = self
            .inbox
            .values()
            .filter_map(|i| self.plans.get(i).map(|p| p.item.clone()))
            .collect();
        for file in self.incoming.values() {
            if file.stamp.directory {
                continue;
            }
            let mut item = archive::empty_item(&file.path, &file.stamp);
            item.id = format!("wait-{}", file.stamp.object);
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
                .records(false)?
                .into_iter()
                .map(|r| r.entry)
                .collect(),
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
        })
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
    pub fn pause(&mut self, paused: bool) -> Result<()> {
        ensure!(self.active.is_some(), "请先完成设置");
        if self.paused == paused {
            return Ok(());
        }
        self.db.set("paused", &paused)?;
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
        self.cancel.store(false, Ordering::Release);
        let roots = guard::bindings(&c, self.lab.as_deref())?;
        let a = Active {
            config: c.clone(),
            roots: roots.clone(),
            revision: id(),
            activated: 0,
        };
        let mut scan = self.list(&a, read_limit.min(12), false)?;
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
        self.trial = None;
        self.semantic = Default::default();
        self.plans.clear();
        self.inbox.clear();
        self.incoming.clear();
        self.cache.clear();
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
        if read && reader::supported(path) && s.size > 0 {
            let value = match reader::read(path, s) {
                Ok(r) => {
                    let mut info = recognition::analyze(path, Some(&r));
                    if a.config.mode != Mode::Rules && info.topic.is_empty() && !info.conflict {
                        if let Some(label) = self.semantic.suggest(&info.title) {
                            info.topic = label;
                            info.origin.push_str(" · BGE 中文语义");
                        }
                    }
                    info
                }
                Err(e) => {
                    let mut out = recognition::analyze(path, None);
                    out.origin = e.to_string();
                    out
                }
            };
            if self.cache.len() >= 16_384 {
                self.cache
                    .retain(|path, (st, _)| self.baseline.get(path) == Some(&st.object));
            }
            if self.cache.len() >= 16_384 {
                return value;
            }
            self.cache.insert(k, (s.clone(), value.clone()));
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
        let mut insight = if a.config.mode == Mode::Rules {
            Insight::default()
        } else if self.is_held(&s) {
            recognition::analyze(path, None)
        } else {
            self.insight(a, path, &s, analysis.read)
        };
        if let Some(anchor) = analysis.bundle.filter(|_| a.config.mode != Mode::Rules) {
            insight.bundle.clone_from(anchor)
        }
        if a.config.mode != Mode::Rules
            && a.config.read_content
            && !insight.title.is_empty()
            && !insight.conflict
            && insight.bundle.is_empty()
            && !self.is_held(&s)
        {
            let possible = recognition::related_candidates(&a.config.topics, path, &insight);
            insight.related = self.semantic.related(&insight.title, &possible);
        }
        if let Err(e) = plan.propose(a, &self.db, paths, insight) {
            plan.item.block(State::Conflict, e.to_string());
        }
        if plan.item.insight.uncertain && plan.item.state != State::Conflict {
            plan.item
                .block(State::Review, "标题未通过双重核对，确认后才能整理");
        }
        if self.is_held(&s) && plan.item.state != State::Conflict {
            plan.item
                .block(State::Held, "你选择过保留或已移回，自动整理会跳过此项");
        }
        plan
    }
    fn list(&mut self, a: &Active, read_limit: usize, retain: bool) -> Result<Scan> {
        let mut scan = Scan {
            items: vec![],
            total: 0,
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
            files.sort_by_key(|p| {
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
        let bundles = recognition::bundles(
            todo.iter()
                .filter(|(p, s, _)| {
                    !s.directory && s.size > 0 && !a.config.blocked(p) && !self.is_held(s)
                })
                .map(|(p, _, _)| p.as_path()),
        );
        if !retain && read_limit == 0 {
            self.cache.clear();
        }
        let mut reads = 0;
        let mut seen = HashMap::<String, usize>::new();
        if retain {
            let active: HashSet<_> = self.inbox.values().cloned().collect();
            self.plans.retain(|id, _| active.contains(id));
        }
        for (p, s, parents) in todo {
            if self.cancel.load(Ordering::Acquire) {
                bail!("已取消预演，文件保持原位")
            }
            let read = reads < read_limit
                && !self.is_held(&s)
                && !self.incoming.contains_key(&key(&p))
                && a.config.read_content
                && a.config.mode != Mode::Rules
                && !s.directory
                && reader::supported(&p)
                && !guard::dangerous_file(&p)
                && !guard::is_temp(&label(&p))
                && !a.config.blocked(&p)
                && s.size > 0;
            if read && !self.cache.get(&key(&p)).is_some_and(|(st, _)| st == &s) {
                reads += 1;
            }
            let mut plan = self.prepare(
                a,
                &p,
                s,
                &parents,
                &mut paths,
                Analysis {
                    read,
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
        self.list(&a, limit.min(64), true)
    }
    /// Re-plan just the inbox. Refresh does not promote a missed download into an automatic move.
    pub fn refresh_inbox(&mut self, limit: usize) -> Result<()> {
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
        files.sort_by_key(|(p, _)| {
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
        let groups = recognition::bundles(todo.iter().map(|(p, _)| p.as_path()));
        let mut paths = Paths::default();
        let mut reads = 0;
        let mut revised: Vec<Plan> = Vec::new();
        let mut targets = HashMap::<String, usize>::new();
        for (p, st) in todo {
            if self.cancel.load(Ordering::Acquire) {
                bail!("已取消识别，文件保持原位")
            }
            let read = reads < limit.min(64)
                && a.config.read_content
                && a.config.mode != Mode::Rules
                && reader::supported(p);
            let k = key(p);
            if read && !self.cache.get(&k).is_some_and(|(s, _)| s == st) {
                reads += 1;
            }
            let mut v = self.prepare(
                &a,
                p,
                st.clone(),
                &parents[p.parent().unwrap()],
                &mut paths,
                Analysis {
                    read,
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
        let item = p.item.clone();
        self.plans.insert(item.id.clone(), p);
        Ok(item)
    }
    pub fn customize(&mut self, choice: &Choice) -> Result<Item> {
        let a = self.active.as_ref().context("未完成设置")?;
        let mut p = self
            .plans
            .get(&choice.id)
            .context("此预览已过期")?
            .customize(choice, a, &self.db)?;
        p.item.id = id();
        let item = p.item.clone();
        self.plans.insert(item.id.clone(), p);
        Ok(item)
    }
    pub fn keep(&mut self, ids: &[String], hold: bool) -> Result<()> {
        for id in ids {
            let p = self.plans.get(id).context("记录已过期，请刷新")?;
            ensure!(
                !p.stamp.directory && p.item.state != State::Protected,
                "系统保护项不能解锁"
            );
            if hold {
                self.db.hold(&p.stamp.object, "用户选择保留")?;
                self.holds.insert(p.stamp.object.clone());
            } else {
                self.db.unhold(&p.stamp.object)?;
                self.holds.remove(&p.stamp.object);
            }
            self.inbox.remove(&key(&p.item.from));
            self.incoming.remove(&key(&p.item.from));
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
        if p.item.directory {
            self.protected_dirs = self.protected_dirs.saturating_sub(1)
        } else {
            self.old_files = self.old_files.saturating_sub(1)
        }
        self.revision += 1;
    }
    pub fn commit(&mut self, ids: &[String], folder_confirmed: bool) -> Result<Report> {
        let a = self.active.clone().context("请先完成设置")?;
        ensure!(
            !ids.is_empty() && ids.len() <= 10000,
            "每次请确认 1 至 10000 项"
        );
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
        for p in plans {
            if !seen.insert(p.stamp.object.clone()) {
                continue;
            }
            if self.incoming.contains_key(&key(&p.item.from)) {
                report
                    .issues
                    .push(format!("{} · 文件刚刚发生变化，请稍后刷新", p.item.name));
                continue;
            }
            match archive::apply(&self.db, &p, &a, &report.batch, false) {
                Ok(_) => {
                    report.done += 1;
                    self.mark_applied(&p);
                }
                Err(e) => {
                    report.issues.push(format!("{} · {}", p.item.name, e));
                }
            }
        }
        self.save_baseline()?;
        self.save_inbox()?;
        self.revision += 1;
        Ok(report)
    }
    pub fn undo(&mut self, ids: &[String]) -> Result<Report> {
        let a = self.active.as_ref().context("配置暂不可用")?;
        let mut report = Report::default();
        let mut batches = HashSet::new();
        for i in ids {
            let rec = self.db.record(i)?;
            match archive::undo(&self.db, a, i) {
                Ok(e) => {
                    self.baseline
                        .insert(key(&e.source), rec.stamp.object.clone());
                    self.holds.insert(rec.stamp.object.clone());
                    if e.directory {
                        self.protected_dirs += 1
                    } else {
                        self.old_files += 1
                    }
                    report.done += 1;
                    batches.insert(e.batch);
                }
                Err(e) => {
                    report
                        .issues
                        .push(format!("{} · {}", label(&rec.entry.source), e));
                }
            }
        }
        for b in batches {
            if let Err(e) = archive::tidy_empty(&self.db, &b) {
                report.issues.push(format!("空目录保持原位 · {e}"));
            }
        }
        self.save_baseline()?;
        self.revision += 1;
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
        let events = self.watch.as_mut().map(Watch::events).unwrap_or_default();
        let changed = !events.is_empty();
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
                    && reader::supported(&v.path);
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
            recognition::bundles(self.incoming.values().map(|v| v.path.as_path()))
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
                match archive::apply(&self.db, &plan, &a, &id(), true) {
                    Ok(_) => {
                        self.mark_applied(&plan);
                        continue;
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
                && !a.config.blocked(p),
            "此文件受保护，无法识别"
        );
        ensure!(
            old.revision == a.revision
                && !self.incoming.contains_key(&key(p))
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
        let item = new.item.clone();
        if old.item.scope == "新增" {
            self.enqueue(new)
        } else {
            self.plans.insert(item.id.clone(), new);
        }
        Ok(item)
    }
}
