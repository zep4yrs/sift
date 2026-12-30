//! Explicit, read-only comparison. No extraction, execution or deletion.
//! Candidate work is bounded; skipped files must never be reported as unique.
use super::*;
use std::io::Read;

#[derive(Debug, Default, Serialize)]
pub struct Comparison {
    pub groups: Vec<Vec<String>>,
    pub checked: usize,
    pub skipped: usize,
    pub bytes: u64,
}
const BUDGET: u64 = 2 * 1024 * 1024 * 1024;
impl Engine {
    pub fn compare_copies(&self, token: &str) -> Result<Comparison> {
        let a = self.active.as_ref().context("请先完成设置")?;
        ensure!(
            a.config.read_content && a.config.mode != Mode::Rules,
            "请先授权本机内容识别"
        );
        ensure!(
            !token.is_empty() && self.index.preview == token,
            "请刷新存量预览"
        );
        self.cancel.store(false, Ordering::Release);
        let mut buckets = std::collections::BTreeMap::<(u64, String, String), Vec<&Plan>>::new();
        let mut out = Comparison::default();
        for id in &self.preview_ids {
            let Some(p) = self.plans.get(id) else {
                continue;
            };
            let file = &p.item.from;
            let Some(src) = file.parent() else {
                continue;
            };
            if p.stamp.directory
                || p.stamp.size == 0
                || self.is_held(&p.stamp)
                || self.review_only.contains(&p.stamp.object)
                || self.incoming.contains_key(&key(file))
                || a.config.blocked(file)
                || guard::dangerous_file(file)
                || guard::is_temp(&p.item.name)
                || matches!(
                    p.item.state,
                    State::Held | State::Protected | State::Waiting
                )
                || !a.config.sources.iter().any(|s| key(s) == key(src))
            {
                continue;
            }
            buckets
                .entry((p.stamp.size, key(src), extension(file)))
                .or_default()
                .push(p);
        }
        let mut buffer = vec![0u8; 128 * 1024];
        for ((size, _, _), plans) in buckets.into_iter().filter(|(_, v)| v.len() > 1) {
            let mut sets = HashMap::<blake3::Hash, Vec<&Plan>>::new();
            for p in plans {
                if self.cancel.load(Ordering::Acquire) {
                    bail!("已取消比对，文件保持原位");
                }
                if size > BUDGET - out.bytes {
                    out.skipped += 1;
                    continue;
                }
                let mut hash = || -> Result<blake3::Hash> {
                    let path = &p.item.from;
                    let root = path.parent().context("找不到来源")?;
                    let _lock = guard::HeldDirs::lock(&guard::folders(root, false)?.0)?;
                    guard::verify_root(a, root)?;
                    ensure!(
                        p.revision == a.revision
                            && p.expires > now()
                            && guard::regular(path)? == p.stamp,
                        "文件已经改变"
                    );
                    let mut f = guard::stable_read(path, &p.stamp)?;
                    let mut h = blake3::Hasher::new();
                    let mut len = 0;
                    loop {
                        ensure!(!self.cancel.load(Ordering::Acquire), "已取消");
                        let n = f.read(&mut buffer)?;
                        if n == 0 {
                            break;
                        }
                        h.update(&buffer[..n]);
                        len += n as u64;
                        out.bytes += n as u64;
                    }
                    ensure!(len == size, "文件大小变化");
                    Ok(h.finalize())
                };
                if let Ok(key) = hash() {
                    sets.entry(key).or_default().push(p);
                    out.checked += 1;
                } else {
                    out.skipped += 1;
                }
            }
            for group in sets.into_values().filter(|v| v.len() > 1) {
                let mut matches = Vec::new();
                for plan in group {
                    if guard::regular(&plan.item.from).is_ok_and(|s| s == plan.stamp) {
                        matches.push(plan.item.id.clone());
                    } else {
                        out.skipped += 1;
                        out.checked -= 1;
                    }
                }
                if matches.len() > 1 {
                    out.groups.push(matches);
                }
            }
        }
        ensure!(!self.cancel.load(Ordering::Acquire), "已取消比对，原件未动");
        out.groups.sort_by_key(|v| std::cmp::Reverse(v.len()));
        Ok(out)
    }

    /// An existing, previously unbound folder requires its own consent. Always
    /// derive the destination and files from server-side plans. The UI cannot
    /// provide a target path. Never create any directory during this check.
    pub fn confirm_existing(&mut self, ids: &[String]) -> Result<Vec<Item>> {
        let a = self.active.as_ref().context("设置已失效")?;
        ensure!(!ids.is_empty() && ids.len() <= 10_000, "请重新检查文件数量");
        let mut seen = HashSet::new();
        let mut scope = None;
        let mut checked = Vec::new();
        let mut paths = Paths::default();
        let docs = a
            .config
            .routes
            .iter()
            .find(|r| r.kind == Kind::Document && r.enabled)
            .context("文档接收位置未启用")?;
        for id in ids {
            let old = self.plans.get(id).context("预览已过期")?;
            let i = &old.item;
            ensure!(
                i.existing
                    && i.state == State::Conflict
                    && !i.insight.conflict
                    && !i.insight.uncertain
                    && !i.directory
                    && !self.is_held(&old.stamp)
                    && !self.review_only.contains(&old.stamp.object)
                    && !self.incoming.contains_key(&key(&i.from))
                    && !i.group.is_empty()
                    && a.revision == old.revision
                    && old.expires > now(),
                "仅限同一批待确认的已有目录"
            );
            let dest = i.to.as_ref().context("缺少目标")?;
            ensure!(seen.insert(key(dest)), "这批文件有同名目标，请逐份核对");
            let parent = dest.parent().context("目标无效")?;
            let source = i.from.parent().context("来源无效")?;
            let current = (key(source), key(parent), i.group.clone());
            ensure!(
                scope.get_or_insert_with(|| current.clone()) == &current,
                "不能合并不同来源、项目或去向"
            );
            guard::verify_root(a, source)?;
            ensure!(
                guard::regular(&i.from)? == old.stamp,
                "文件已变化，需重新预览"
            );
            let relative = parent
                .strip_prefix(&docs.root)?
                .to_str()
                .context("目录无效")?;
            let mut plan = old.clone();
            plan.item.automatic = false;
            plan.item.existing = false;
            plan.item.state = State::Review;
            plan.item.reason = "已核对已有目录，仅限本次".into();
            plan.item.id = crate::model::id();
            plan.target(
                a,
                &self.db,
                &mut paths,
                Proposed {
                    root: &docs.root,
                    folder: relative,
                    name: &label(dest),
                    explicit: true,
                },
            )?;
            ensure!(
                plan.missing.is_empty() && plan.item.to.as_ref() == Some(dest),
                "已有目录已改变"
            );
            ensure!(
                plan.parents
                    .iter()
                    .any(|b| key(&b.path) == key(parent) && b.object == i.existing_object),
                "目录已被替换，请重新核对"
            );
            checked.push(plan)
        }
        Ok(checked
            .into_iter()
            .map(|plan| {
                let item = plan.item.clone();
                self.plans.insert(item.id.clone(), plan);
                item
            })
            .collect())
    }
}
