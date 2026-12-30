//! One user-requested, read-only queue per profile. The blocking OCR worker
//! owns no database, engine, or move capability. Only its stamped inputs cross
//! the lock boundary. A stale result cannot change an on-screen preview.
use super::*;
use std::collections::VecDeque;

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub phase: &'static str,
    pub total: usize,
    pub processed: usize,
    pub skipped: usize,
    pub saved: usize,
}

#[derive(Default)]
pub(super) struct Indexing {
    pub(super) preview: String,
    pub(super) candidates: Vec<(PathBuf, Stamp)>,
    pending: VecDeque<(PathBuf, Stamp)>,
    current: Option<(PathBuf, Stamp)>,
    cancel: Arc<AtomicBool>,
    status: Progress,
}
impl Drop for Indexing {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
    }
}

pub struct Job {
    media_tags: bool,
    path: PathBuf,
    stamp: Stamp,
    parents: Vec<Binding>,
    cancel: Arc<AtomicBool>,
}
pub struct Outcome {
    job: Job,
    reading: Result<crate::media::Evidence>,
}
impl Job {
    pub fn run(self) -> Outcome {
        let read = || -> Result<crate::media::Evidence> {
            ensure!(!self.cancel.load(Ordering::Acquire), "已停止识别");
            let _pinned = guard::HeldDirs::lock(&self.parents)?;
            ensure!(guard::regular(&self.path)? == self.stamp, "文件已更改");
            crate::media::read(&self.path, &self.stamp, self.media_tags, &self.cancel)
        };
        let reading = read();
        Outcome { job: self, reading }
    }
}

impl Engine {
    pub fn index_progress(&self) -> Progress {
        let mut progress = self.index.status.clone();
        if progress.phase.is_empty() {
            progress.phase = "idle";
        }
        progress.saved = self.disk_keys.len();
        progress
    }
    pub fn index_control(&mut self, action: &str, token: &str) -> Result<Progress> {
        let a = self.active.as_ref().context("请先完成设置")?;
        let q = &mut self.index;
        match action {
            "start" => {
                ensure!(
                    !self.paused && a.config.mode != Mode::Rules && a.config.read_content,
                    "请先启用本机内容识别并恢复整理"
                );
                ensure!(
                    !token.is_empty() && q.preview == token,
                    "预览已变化，请刷新后重试"
                );
                ensure!(
                    !matches!(q.status.phase, "running" | "paused"),
                    "已有识别任务正在处理"
                );
                ensure!(!q.candidates.is_empty(), "没有需要继续识别的文件");
                q.cancel.store(true, Ordering::Release);
                q.pending = std::mem::take(&mut q.candidates).into();
                q.preview.clear();
                q.cancel = Arc::new(AtomicBool::new(false));
                q.status = Progress {
                    phase: "running",
                    total: q.pending.len(),
                    ..Default::default()
                };
            }
            "pause" => {
                ensure!(q.status.phase == "running", "当前没有运行中的识别任务");
                q.cancel.store(true, Ordering::Release);
                if let Some(current) = q.current.take() {
                    q.pending.push_front(current);
                }
                q.status.phase = "paused";
            }
            "resume" => {
                ensure!(
                    !self.paused && q.status.phase == "paused",
                    "请先恢复整理或刷新任务"
                );
                q.cancel = Arc::new(AtomicBool::new(false));
                q.status.phase = "running";
            }
            "stop" | "clear" | "dismiss" => {
                if action == "dismiss" {
                    ensure!(q.status.phase == "finished", "请先停止识别");
                }
                self.index = Indexing::default();
                if action == "clear" {
                    self.db.clear_headings()?;
                    self.cache.clear();
                    self.disk_keys.clear();
                }
            }
            _ => bail!("未知的识别操作"),
        }
        self.revision += 1;
        Ok(self.index_progress())
    }

    pub(super) fn index_candidate(&self, a: &Active, p: &Path, s: &Stamp) -> bool {
        a.config.mode != Mode::Rules
            && a.config.read_content
            && !s.directory
            && s.size > 0
            && (s.size <= reader::MAX_BYTES
                || matches!(
                    extension(p).as_str(),
                    "txt" | "md" | "csv" | "tex" | "mp3" | "flac"
                )
                || a.config.media_tags && matches!(extension(p).as_str(), "jpg" | "jpeg"))
            && crate::media::supports(p, a.config.media_tags)
            && !a.config.blocked(p)
            && !guard::dangerous_file(p)
            && !guard::has_companion(p)
            && !guard::is_temp(&label(p))
            && guard::valid_part(&label(p)).is_ok()
            && !self.incoming.contains_key(&key(p))
            && !self.review_only.contains(&s.object)
            && !self.is_held(s)
    }
    pub fn next_index_job(&mut self) -> Option<Job> {
        if self.paused
            || self.stop.load(Ordering::Acquire)
            || self.index.status.phase != "running"
            || self.index.current.is_some()
            || self.incoming.values().any(|v| {
                v.verified
                    && v.stable >= 2
                    && now() - v.since
                        >= self
                            .active
                            .as_ref()
                            .map_or(0, |a| i64::from(a.config.grace_secs) * 1000)
            })
        {
            return None;
        }
        let a = self.active.as_ref()?;
        let (path, stamp) = self.index.pending.pop_front()?;
        let check = || -> Result<Vec<Binding>> {
            let root = path.parent().context("来源不可用")?;
            ensure!(
                a.config.sources.iter().any(|s| key(s) == key(root))
                    && self.index_candidate(a, &path, &stamp),
                "已跳过"
            );
            ensure!(
                !self
                    .cache
                    .get(&key(&path))
                    .is_some_and(|(s, _)| s == &stamp),
                "已读取"
            );
            guard::verify_root(a, root)?;
            ensure!(guard::regular(&path)? == stamp, "文件已改变");
            Ok(guard::folders(root, false)?.0)
        };
        if let Ok(parents) = check() {
            self.index.current = Some((path.clone(), stamp.clone()));
            Some(Job {
                media_tags: a.config.media_tags,
                path,
                stamp,
                parents,
                cancel: self.index.cancel.clone(),
            })
        } else {
            self.advance_index(true);
            None
        }
    }

    fn advance_index(&mut self, skipped: bool) {
        self.index.status.processed += 1;
        self.index.status.skipped += usize::from(skipped);
        if self.index.pending.is_empty() {
            self.index.status.phase = "finished";
        }
    }
    pub fn accept_index(&mut self, outcome: Outcome) {
        let Outcome { job, reading } = outcome;
        if job.cancel.load(Ordering::Acquire)
            || !Arc::ptr_eq(&job.cancel, &self.index.cancel)
            || self.index.status.phase != "running"
        {
            return;
        }
        let Some((path, stamp)) = self.index.current.take() else {
            return;
        };
        let Some(a) = self.active.as_ref() else {
            return;
        };
        if !self.index_candidate(a, &path, &stamp)
            || !guard::regular(&path).is_ok_and(|s| s == stamp)
            || !path
                .parent()
                .is_some_and(|p| guard::verify_root(a, p).is_ok())
        {
            self.advance_index(true);
            return;
        }
        let persist = a.config.may_save_titles();
        let result = self.interpret(&path, reading);
        let skipped = result.title.is_empty() || result.conflict || result.uncertain;
        self.remember_read(key(&path), &stamp, result, persist);
        self.advance_index(skipped);
    }

    pub(super) fn interpret(
        &mut self,
        path: &Path,
        reading: Result<crate::media::Evidence>,
    ) -> Insight {
        match reading {
            Ok(crate::media::Evidence::Tags(info)) => info,
            Ok(crate::media::Evidence::Heading(r)) => {
                let mut info = recognition::analyze(path, Some(&r));
                if info.topic.is_empty() && !info.conflict {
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
        }
    }
    pub(super) fn remember_read(&mut self, k: String, st: &Stamp, value: Insight, persist: bool) {
        if self.cache.len() >= 16_384 {
            self.cache
                .retain(|path, (s, _)| self.baseline.get(path) == Some(&s.object));
        }
        if self.cache.len() >= 16_384 && !self.cache.contains_key(&k) {
            return;
        }
        if persist && !value.uncertain && !value.conflict && recognition::indexable(&value.title) {
            match self.db.cache_heading(&k, st, &value) {
                Ok(()) => {
                    self.disk_keys.insert(k.clone());
                }
                Err(_) => self.notice("标题索引保存失败，本次识别仍可查看".into()),
            }
        }
        self.cache.insert(k, (st.clone(), value));
    }
}
