//! Bounded read-only preview leases and file identity across plan refreshes.
use super::*;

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
pub(super) struct PreviewLease {
    lease: String,
    id: String,
    version: String,
}

impl Engine {
    /// Per-item preview version. It binds the active permission revision, the
    /// plan item id, the full file stamp and the global list generation, so a
    /// single-item plan edit only changes that item's version while another
    /// item keeps a valid version. It is never derived from scan.token or the
    /// active revision alone.
    pub(super) fn version_for(&self, active: Option<&Active>, id: &str, stamp: &Stamp) -> String {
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
    pub(super) fn identity_for(path: &Path, stamp: &Stamp) -> String {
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
    pub(super) fn invalidate_preview(&mut self) {
        self.cancel_active_preview();
        self.preview = None;
        self.preview_epoch = self.preview_epoch.wrapping_add(1);
        self.preview_seq = self.preview_seq.wrapping_add(1);
    }
    pub(super) fn release_removed_previews(&mut self, removed: &[String]) {
        if self
            .preview
            .as_ref()
            .is_some_and(|l| removed.contains(&l.id))
        {
            self.cancel_active_preview();
            self.preview = None;
            self.preview_seq = self.preview_seq.wrapping_add(1);
        }
    }

    /// Replace one plan item with a newly identified plan (customize, folder
    /// inspection, deep review). The retired id is removed from the plan map
    /// and inbox so late results and old versions are rejected, while every
    /// other item keeps its preview version and active lease.
    pub(super) fn replace_plan(&mut self, old_id: &str, plan: Plan) -> Item {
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
    /// The client supplies a plan item, its version and a per-opening identifier.
    /// The identifier only scopes cancellation. It never authorises a path or a read.
    pub fn preview_begin(&mut self, id: &str, version: &str, lease: &str) -> Result<PreviewJob> {
        ensure!(
            !lease.is_empty() && lease.len() <= 64,
            "预览请求已失效，请重新打开"
        );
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
            lease: lease.to_owned(),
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
    /// The same unchanged file can be reopened before its old close arrives.
    pub fn preview_release(&mut self, id: &str, version: &str, lease: &str) {
        if self
            .preview
            .as_ref()
            .is_some_and(|l| l.id == id && l.version == version && l.lease == lease)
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
