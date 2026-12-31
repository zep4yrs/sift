//! The live inbox, observed download states and effective grants for this profile.
use super::*;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoAction {
    pub id: AutoActionId,
    pub label: String,
}
fn action(id: AutoActionId, label: &str) -> AutoAction {
    AutoAction {
        id,
        label: label.into(),
    }
}
pub(super) fn trace_auto(msg: impl AsRef<str>) {
    if std::env::var_os("SIFT_TRACE_AUTO").is_some() {
        eprintln!("[sift-auto] {}", msg.as_ref());
    }
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSource {
    pub path: PathBuf,
    pub name: String,
    pub watching: bool,
    pub available: bool,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoTopic {
    pub anchor: String,
    pub extensions: String,
    pub root: PathBuf,
    pub folder: String,
    pub rename: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoScope {
    pub mode: Mode,
    pub mode_name: String,
    pub auto_allowed: bool,
    pub summary: String,
    pub sources: Vec<AutoSource>,
    pub auto_kinds: Vec<Kind>,
    pub suggest_kinds: Vec<Kind>,
    pub topics: Vec<AutoTopic>,
    pub grace_secs: u32,
    pub conditions: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoFile {
    pub id: String,
    pub name: String,
    pub from: PathBuf,
    pub to: Option<PathBuf>,
    pub kind: Kind,
    pub stage: AutoStage,
    pub condition: AutoCondition,
    pub reason: String,
    pub remaining: u32,
    pub actions: Vec<AutoAction>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoDone {
    pub entry_id: String,
    pub name: String,
    pub destination: PathBuf,
    pub destination_name: String,
    pub place: String,
    pub kind: Kind,
    pub time: i64,
    pub can_undo: bool,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoFocus {
    pub kind: AutoFocusKind,
    pub title: String,
    pub detail: String,
    pub remaining: u32,
    pub item_id: Option<String>,
    pub actions: Vec<AutoAction>,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoHalt {
    pub kind: AutoHaltKind,
    pub reason: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoSort {
    pub caption: String,
    pub scope: AutoScope,
    pub halt: Option<AutoHalt>,
    pub focus: AutoFocus,
    pub items: Vec<AutoFile>,
    pub last: Option<AutoDone>,
    pub legacy_files: usize,
}

impl Engine {
    pub(super) fn inbox_snapshot(&self, active: Option<&Active>) -> (Vec<Item>, Vec<AutoFile>) {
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
        let mut auto_items: Vec<AutoFile> = Vec::new();
        let mut incoming_files: Vec<&Incoming> = self
            .incoming
            .values()
            .filter(|f| !f.stamp.directory)
            .collect();
        incoming_files.sort_by(|a, b| a.path.cmp(&b.path));
        for file in incoming_files {
            let elapsed = ((now() - file.since).max(0) / 1000) as u32;
            let remaining = self.active.as_ref().map_or(0, |a| {
                if file.verified {
                    a.config.grace_secs
                } else {
                    5
                }
                .saturating_sub(elapsed)
            });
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
            item.remaining = remaining;
            let (stage, condition, reason) = if self.paused {
                (
                    AutoStage::Paused,
                    AutoCondition::Paused,
                    "已暂停，恢复后重新检查".to_string(),
                )
            } else if file.verified {
                if remaining > 0 {
                    (
                        AutoStage::Waiting,
                        AutoCondition::WaitingDownload,
                        format!("还需等 {remaining} 秒"),
                    )
                } else {
                    (
                        AutoStage::Checking,
                        AutoCondition::Checking,
                        "等待期已到，正在复查文件、目标和权限".to_string(),
                    )
                }
            } else {
                (
                    AutoStage::Writing,
                    AutoCondition::Downloading,
                    "正在等文件写完".to_string(),
                )
            };
            auto_items.push(AutoFile {
                id: item.id.clone(),
                name: item.name.clone(),
                from: item.from.clone(),
                to: None,
                kind: item.kind,
                stage,
                condition,
                reason,
                remaining,
                actions: if self.paused {
                    vec![
                        action(AutoActionId::Resume, "恢复整理"),
                        action(AutoActionId::Progress, "查看进度"),
                    ]
                } else {
                    vec![action(AutoActionId::Progress, "查看进度")]
                },
            });
            inbox.push(item)
        }
        inbox.sort_by(|a, b| a.name.cmp(&b.name));
        for item in inbox
            .iter()
            .filter(|i| !i.id.starts_with("wait-") && !i.directory && i.scope == "新增")
        {
            let condition = item.condition.unwrap_or(AutoCondition::NeedsReview);
            let (stage, reason, actions) = if self.paused {
                (
                    AutoStage::Paused,
                    "已暂停，恢复后重新检查".to_string(),
                    vec![
                        action(AutoActionId::Resume, "恢复整理"),
                        action(AutoActionId::OpenPending, "查看待核对项"),
                    ],
                )
            } else {
                match condition {
                    AutoCondition::DownloadUnverified => (
                        AutoStage::Blocked,
                        "未检测到下载完成，已保留原位".to_string(),
                        vec![action(AutoActionId::OpenPending, "查看待核对项")],
                    ),
                    AutoCondition::Missed => (
                        AutoStage::Blocked,
                        if item.reason.is_empty() {
                            "未检测到下载完成，已保留原位".to_string()
                        } else {
                            item.reason.clone()
                        },
                        vec![action(AutoActionId::OpenPending, "查看待核对项")],
                    ),
                    AutoCondition::TypeNotAuthorized => (
                        AutoStage::Blocked,
                        "文件类型未开启自动移动，已保留原位".to_string(),
                        vec![
                            action(AutoActionId::AdjustScope, "调整授权"),
                            action(AutoActionId::OpenPending, "查看待核对项"),
                        ],
                    ),
                    AutoCondition::PreviewOnly => (
                        AutoStage::Suggested,
                        "逐批预览只生成建议，未移动文件".to_string(),
                        vec![
                            action(AutoActionId::ViewScope, "查看自动程度和适用范围"),
                            action(AutoActionId::OpenPending, "查看待核对项"),
                        ],
                    ),
                    AutoCondition::Risky => (
                        AutoStage::Blocked,
                        if item.reason.is_empty() {
                            "可能是解压或配套文件，整批保留原位".to_string()
                        } else {
                            item.reason.clone()
                        },
                        vec![action(AutoActionId::OpenPending, "查看待核对项")],
                    ),
                    AutoCondition::Conflict => (
                        AutoStage::Conflict,
                        if item.reason.is_empty() {
                            "目标或来源发生变化，需重新核对".to_string()
                        } else {
                            item.reason.clone()
                        },
                        vec![action(AutoActionId::OpenPending, "查看待核对项")],
                    ),
                    _ => (
                        AutoStage::Blocked,
                        if item.reason.is_empty() {
                            "等待你核对".to_string()
                        } else {
                            item.reason.clone()
                        },
                        vec![action(AutoActionId::OpenPending, "查看待核对项")],
                    ),
                }
            };
            auto_items.push(AutoFile {
                id: item.id.clone(),
                name: item.name.clone(),
                from: item.from.clone(),
                to: item.to.clone(),
                kind: item.kind,
                stage,
                condition,
                reason,
                remaining: item.remaining,
                actions,
            });
        }
        auto_items.sort_by(|a, b| {
            let rank = |i: &AutoFile| match i.stage {
                AutoStage::Writing
                | AutoStage::Waiting
                | AutoStage::Checking
                | AutoStage::Paused => 0,
                AutoStage::Conflict => 1,
                _ => match i.condition {
                    AutoCondition::DownloadUnverified
                    | AutoCondition::TypeNotAuthorized
                    | AutoCondition::PreviewOnly
                    | AutoCondition::Risky
                    | AutoCondition::NeedsReview => 2,
                    AutoCondition::Missed => 3,
                    _ => 2,
                },
            };
            rank(a).cmp(&rank(b)).then_with(|| a.name.cmp(&b.name))
        });
        (inbox, auto_items)
    }
    pub(super) fn manual_pause_reason() -> &'static str {
        "自动整理已暂停，恢复后会重新检查来源和目标"
    }
    fn grace_text(secs: u32) -> String {
        if secs >= 60 && secs.is_multiple_of(60) {
            format!("{} 分钟", secs / 60)
        } else {
            format!("{secs} 秒")
        }
    }
    fn route_auto(c: &Config, kind: Kind) -> bool {
        kind != Kind::Other
            && c.routes
                .iter()
                .any(|r| r.kind == kind && r.enabled && r.auto)
    }
    fn auto_granted(c: &Config, kind: Kind, group: &str) -> bool {
        if c.mode == Mode::Preview {
            return false;
        }
        if Self::route_auto(c, kind) {
            return true;
        }
        c.mode == Mode::Smart
            && !group.is_empty()
            && c.topics.iter().any(|t| t.enabled && t.anchor == group)
    }
    pub(super) fn explain_auto(a: &Active, item: &mut Item) {
        if item.condition.is_none() && !item.automatic {
            item.condition = Some(if item.state == State::Conflict {
                AutoCondition::Conflict
            } else if a.config.mode == Mode::Preview {
                AutoCondition::PreviewOnly
            } else if item.insight.conflict {
                // Conflicting evidence or a negative/excluded sample cannot be fixed
                // by widening permissions, so it is not reported as missing a grant.
                AutoCondition::NeedsReview
            } else if !Self::auto_granted(&a.config, item.kind, &item.group) {
                AutoCondition::TypeNotAuthorized
            } else {
                AutoCondition::NeedsReview
            });
        }
        if item.condition == Some(AutoCondition::TypeNotAuthorized)
            && !item.reason.contains("自动移动")
        {
            item.reason = if item.reason.is_empty() {
                "文件类型未开启自动移动".into()
            } else {
                format!("文件类型未开启自动移动 · {}", item.reason)
            };
        } else if item.condition == Some(AutoCondition::PreviewOnly)
            && !item.reason.contains("逐批预览")
        {
            item.reason = if item.reason.is_empty() {
                "逐批预览只生成建议".into()
            } else {
                format!("逐批预览只生成建议 · {}", item.reason)
            };
        }
    }
    pub(super) fn current_legacy(a: &Active) -> HashMap<String, String> {
        let mut map = HashMap::new();
        for s in &a.config.sources {
            if let Ok(rows) = fs::read_dir(s) {
                for p in rows.flatten().map(|e| e.path()) {
                    let name = label(&p);
                    if guard::is_temp(&name) {
                        continue;
                    }
                    if let Ok(st) = guard::regular(&p) {
                        if !st.directory {
                            map.insert(key(&p), st.object);
                        }
                    }
                }
            }
        }
        map
    }
    pub(super) fn legacy_present(&self, k: &str) -> bool {
        self.legacy
            .get(k)
            .is_some_and(|obj| self.baseline.get(k) == Some(obj))
    }
    pub(super) fn recount_legacy(&mut self) {
        self.legacy_files = self
            .legacy
            .iter()
            .filter(|(k, obj)| self.baseline.get(*k) == Some(*obj))
            .count();
    }
    pub(super) fn place_label(&self, p: &Path) -> String {
        let mut best: Option<&Place> = None;
        for place in &self.places {
            if !place.path.as_os_str().is_empty()
                && child_of(p, &place.path)
                && best.is_none_or(|b| place.path.as_os_str().len() > b.path.as_os_str().len())
            {
                best = Some(place);
            }
        }
        if let Some(place) = best {
            if let Ok(rel) = p.strip_prefix(&place.path) {
                let parts: Vec<String> = rel
                    .components()
                    .filter_map(|c| c.as_os_str().to_str().map(str::to_string))
                    .collect();
                if parts.is_empty() {
                    return place.name.clone();
                }
                return format!("{} / {}", place.name, parts.join(" / "));
            }
        }
        p.to_string_lossy().replace(['\\', '/'], " / ")
    }
    fn source_states(&self, a: &Active) -> Vec<AutoSource> {
        a.config
            .sources
            .iter()
            .map(|s| {
                let check = guard::verify_root(a, s);
                let available = check.is_ok();
                let (watching, reason) = if self.halt.is_some() || self.paused {
                    (
                        false,
                        self.halt
                            .as_ref()
                            .map(|h| h.reason.clone())
                            .unwrap_or_else(|| Self::manual_pause_reason().into()),
                    )
                } else if self.watch.is_none() {
                    (false, "未在监听".to_string())
                } else if let Err(e) = check {
                    (false, e.to_string())
                } else {
                    (true, String::new())
                };
                AutoSource {
                    path: s.clone(),
                    name: label(s),
                    watching,
                    available,
                    reason,
                }
            })
            .collect()
    }
    fn auto_scope(&self, a: &Active, sources: Vec<AutoSource>) -> AutoScope {
        let c = &a.config;
        let mode_name = match c.mode {
            Mode::Smart => "尽量自动",
            Mode::Rules => "规则自动",
            Mode::Preview => "逐批预览",
        };
        let auto_kinds: Vec<Kind> = if c.mode == Mode::Preview {
            Vec::new()
        } else {
            Kind::ALL
                .into_iter()
                .filter(|k| Self::route_auto(c, *k))
                .collect()
        };
        let suggest_kinds: Vec<Kind> = Kind::ALL
            .into_iter()
            .filter(|k| {
                !auto_kinds.contains(k) && c.routes.iter().any(|r| r.kind == *k && r.enabled)
            })
            .collect();
        let topics: Vec<AutoTopic> = if c.mode == Mode::Smart {
            c.topics
                .iter()
                .filter(|t| t.enabled)
                .map(|t| AutoTopic {
                    anchor: t.anchor.clone(),
                    extensions: t.extensions.clone(),
                    root: t.root.clone(),
                    folder: t.folder.clone(),
                    rename: t.rename,
                })
                .collect()
        } else {
            Vec::new()
        };
        let auto_allowed = !auto_kinds.is_empty() || !topics.is_empty();
        let grace = Self::grace_text(c.grace_secs);
        let summary = if auto_allowed {
            let mut parts = vec![mode_name.to_string()];
            if !auto_kinds.is_empty() {
                parts.push(format!(
                    "自动移动：{}",
                    auto_kinds
                        .iter()
                        .map(|k| k.title())
                        .collect::<Vec<_>>()
                        .join("、")
                ));
            }
            if !topics.is_empty() {
                parts.push(format!("{} 条归组样例", topics.len()));
            }
            parts.push(format!("等待 {grace}"));
            parts.join(" · ")
        } else if c.mode == Mode::Preview {
            "逐批预览 · 当前只生成建议".to_string()
        } else {
            "当前只生成建议 · 没有开启自动移动的类型或样例".to_string()
        };
        let software_auto = auto_kinds.contains(&Kind::Software);
        let mut conditions = vec![
            "只处理启用后新到、观察到下载完成（临时文件改名为正式文件）的文件；直接复制和启用前已有的文件不会自动移动".into(),
            format!("下载完成后等待 {grace}，到期后重新检查文件、目标和权限"),
            "移动前再次核对来源与目标，同名不覆盖，跨盘只预览".into(),
            "文件夹、工程、系统文件，以及带有同名字幕、附件或分卷的受保护配套文件保持原位".into(),
        ];
        if software_auto {
            conditions.push("已开启「软件」自动移动：缺少配套文件、分卷或工程标记的压缩包与安装包会按原名移动到软件去向".into());
        } else {
            conditions.push("压缩包与安装包未开启自动移动，只生成建议，等你核对".into());
        }
        conditions.push("其他未授权的类型或未确认的内容只生成建议，等你核对".into());
        AutoScope {
            mode: c.mode,
            mode_name: mode_name.into(),
            auto_allowed,
            summary,
            sources,
            auto_kinds,
            suggest_kinds,
            topics,
            grace_secs: c.grace_secs,
            conditions,
        }
    }
    pub(super) fn auto_sort(
        &self,
        a: &Active,
        entries: &[Entry],
        items: Vec<AutoFile>,
    ) -> AutoSort {
        let scope = self.auto_scope(a, self.source_states(a));
        let halt = self.halt.clone();
        let caption = if let Some(h) = &halt {
            match h.kind {
                AutoHaltKind::WatchLost => "监听中断",
                AutoHaltKind::SourceUnavailable => "来源不可用",
                AutoHaltKind::Interrupted => "待复核",
                AutoHaltKind::LogError | AutoHaltKind::Paused => "已暂停",
            }
        } else if a.config.mode == Mode::Preview {
            "仅预览"
        } else if !scope.auto_allowed {
            "当前只生成建议"
        } else if !self.incoming.is_empty() {
            "正在观察"
        } else {
            "自动整理中"
        };
        let last = entries
            .iter()
            .find(|e| e.automatic && e.status == "moved")
            .map(|e| AutoDone {
                entry_id: e.id.clone(),
                name: label(&e.source),
                destination: e.destination.clone(),
                destination_name: label(&e.destination),
                place: self.place_label(e.destination.parent().unwrap_or(&e.destination)),
                kind: e.kind,
                time: e.time,
                can_undo: e.status == "moved",
            });
        let active_wait = items.iter().find(|i| {
            matches!(
                i.stage,
                AutoStage::Writing | AutoStage::Waiting | AutoStage::Checking
            )
        });
        let conflict_item = items.iter().find(|i| i.stage == AutoStage::Conflict);
        let blocked = items.iter().find(|i| {
            !matches!(
                i.stage,
                AutoStage::Writing | AutoStage::Waiting | AutoStage::Checking
            )
        });
        let pending_count = items
            .iter()
            .filter(|i| {
                !matches!(
                    i.stage,
                    AutoStage::Writing | AutoStage::Waiting | AutoStage::Checking
                )
            })
            .count();
        let focus = if let Some(h) = &halt {
            let title = match h.kind {
                AutoHaltKind::WatchLost => "监听中断，已暂停自动整理",
                AutoHaltKind::SourceUnavailable => "来源不可用，已暂停自动整理",
                AutoHaltKind::Interrupted => "有中断的操作仍需复核",
                AutoHaltKind::LogError | AutoHaltKind::Paused => "自动整理已暂停",
            };
            let mut actions = Vec::new();
            match h.kind {
                AutoHaltKind::Interrupted => {
                    actions.push(action(AutoActionId::Conflicts, "核对记录"));
                }
                AutoHaltKind::Paused => {
                    actions.push(action(AutoActionId::Resume, "恢复整理"));
                }
                _ => {
                    actions.push(action(AutoActionId::CheckSources, "检查来源"));
                    actions.push(action(AutoActionId::Resume, "恢复整理"));
                }
            }
            if pending_count > 0 {
                actions.push(action(AutoActionId::OpenPending, "查看待核对项"));
            }
            AutoFocus {
                kind: AutoFocusKind::Stopped,
                title: title.into(),
                detail: h.reason.clone(),
                remaining: 0,
                item_id: None,
                actions,
            }
        } else if let Some(c) = conflict_item {
            AutoFocus {
                kind: AutoFocusKind::Conflict,
                title: c.reason.clone(),
                detail: String::new(),
                remaining: 0,
                item_id: Some(c.id.clone()),
                actions: c.actions.clone(),
            }
        } else if !scope.auto_allowed {
            let detail = if a.config.mode == Mode::Preview {
                "当前为逐批预览，每一批都要由你确认后才会移动"
            } else {
                "没有开启自动移动的类型，也没有生效的归组样例"
            };
            AutoFocus {
                kind: AutoFocusKind::Scope,
                title: "当前只生成建议".into(),
                detail: detail.into(),
                remaining: 0,
                item_id: None,
                actions: vec![action(AutoActionId::ViewScope, "查看自动程度和适用范围")],
            }
        } else if let Some(w) = active_wait {
            let (kind, detail) = match w.stage {
                AutoStage::Writing => (AutoFocusKind::Writing, "不会把短暂稳定当成下载完成"),
                AutoStage::Waiting => (AutoFocusKind::Waiting, "到期后重新检查文件、目标和权限"),
                _ => (AutoFocusKind::Checking, "到期后重新检查文件、目标和权限"),
            };
            AutoFocus {
                kind,
                title: w.reason.clone(),
                detail: detail.into(),
                remaining: w.remaining,
                item_id: Some(w.id.clone()),
                actions: w.actions.clone(),
            }
        } else if let Some(b) = blocked {
            AutoFocus {
                kind: AutoFocusKind::Blocked,
                title: b.reason.clone(),
                detail: String::new(),
                remaining: b.remaining,
                item_id: Some(b.id.clone()),
                actions: b.actions.clone(),
            }
        } else if let Some(done) = &last {
            AutoFocus {
                kind: AutoFocusKind::Done,
                title: format!("已移入「{}」", done.place),
                detail: done.destination_name.clone(),
                remaining: 0,
                item_id: None,
                actions: vec![
                    action(AutoActionId::Locate, "定位"),
                    action(AutoActionId::Undo, "撤销"),
                ],
            }
        } else if self.legacy_files > 0 {
            AutoFocus {
                kind: AutoFocusKind::Legacy,
                title: format!("还有 {} 份旧文件，确认后才会移动", self.legacy_files),
                detail: "旧文件不会自动搬走，请在存量预览中核对".into(),
                remaining: 0,
                item_id: None,
                actions: vec![action(AutoActionId::PreviewOld, "打开存量预览")],
            }
        } else {
            AutoFocus {
                kind: AutoFocusKind::Idle,
                title: "已准备好接收新文件".into(),
                detail: scope.summary.clone(),
                remaining: 0,
                item_id: None,
                actions: vec![action(AutoActionId::ViewScope, "查看自动程度和适用范围")],
            }
        };
        AutoSort {
            caption: caption.into(),
            scope,
            halt,
            focus,
            items,
            last,
            legacy_files: self.legacy_files,
        }
    }
    pub fn halt_auto(&mut self, kind: AutoHaltKind, reason: String) -> Result<()> {
        self.notice(reason.clone());
        self.halt = Some(AutoHalt { kind, reason });
        self.pause(true)
    }
}
