use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
pub fn id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}
pub fn key(path: &Path) -> String {
    path.to_string_lossy()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_lowercase()
}
pub fn child_of(child: &Path, parent: &Path) -> bool {
    let p = key(parent);
    let c = key(child);
    c == p || c.starts_with(&(p + "\\"))
}
pub fn label(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_string()
}
pub fn extension(p: &Path) -> String {
    p.extension()
        .and_then(|f| f.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Document,
    Image,
    Video,
    Software,
    Music,
    Other,
}
impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Document,
        Self::Image,
        Self::Video,
        Self::Software,
        Self::Music,
        Self::Other,
    ];
    pub fn title(self) -> &'static str {
        match self {
            Self::Document => "文档",
            Self::Image => "图片",
            Self::Video => "视频",
            Self::Software => "软件",
            Self::Music => "音乐",
            Self::Other => "其他",
        }
    }
    pub fn of(p: &Path) -> Self {
        match extension(p).as_str() {
            "pdf" | "doc" | "docx" | "txt" | "rtf" | "csv" | "xlsx" | "xls" | "ppt" | "pptx"
            | "md" | "epub" | "mobi" | "odt" | "ods" | "odp" | "pages" | "key" | "wps"
            | "xmind" | "tex" | "azw3" => Self::Document,
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tiff" | "tif" | "svg" | "avif"
            | "heic" | "heif" | "ico" | "dng" | "raw" | "cr2" | "nef" | "psd" => Self::Image,
            "mp4" | "mov" | "mkv" | "avi" | "webm" | "m4v" | "flv" | "wmv" | "mpeg" | "mpg"
            | "3gp" | "mts" | "m2ts" => Self::Video,
            "mp3" | "ogg" | "aac" | "wav" | "m4a" | "flac" | "wma" | "ape" | "opus" | "aiff"
            | "alac" | "mid" => Self::Music,
            "exe" | "msi" | "msix" | "apk" | "appx" | "dmg" | "pkg" | "zip" | "7z" | "tar"
            | "gz" | "rar" | "xz" | "bz2" | "iso" | "deb" | "rpm" => Self::Software,
            _ => Self::Other,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Rules,
    Smart,
    Preview,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Route {
    pub kind: Kind,
    pub root: PathBuf,
    pub folder: String,
    pub enabled: bool,
    pub auto: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Topic {
    pub source: PathBuf,
    pub anchor: String,
    pub exclude: String,
    pub extensions: String,
    pub root: PathBuf,
    pub folder: String,
    pub rename: bool,
    pub enabled: bool,
}
impl Topic {
    pub fn allows_ext(&self, p: &Path) -> bool {
        let ext = extension(p);
        self.extensions
            .split([',', '，', ' ', '/', ';', '、'])
            .any(|s| !ext.is_empty() && s.trim_start_matches('.').eq_ignore_ascii_case(&ext))
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Config {
    #[serde(default)]
    pub keep_index: bool,
    #[serde(default)]
    pub auto_index: bool,
    #[serde(default)]
    pub media_tags: bool,
    #[serde(default)]
    pub report_style: ReportStyle,
    pub sources: Vec<PathBuf>,
    pub routes: Vec<Route>,
    pub topics: Vec<Topic>,
    pub excluded: Vec<PathBuf>,
    pub mode: Mode,
    pub read_content: bool,
    #[serde(default)]
    pub use_history: bool,
    pub smart_names: bool,
    pub grace_secs: u32,
    pub tray: bool,
    pub reduce_motion: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub path: PathBuf,
    pub available: bool,
}
pub fn places(lab: Option<&Path>) -> Vec<Place> {
    let defaults = if lab.is_none() {
        vec![
            dirs::download_dir(),
            dirs::desktop_dir(),
            dirs::document_dir(),
            dirs::picture_dir(),
            dirs::audio_dir(),
            dirs::video_dir(),
        ]
    } else {
        vec![None; 6]
    };
    ["下载", "桌面", "文档", "图片", "音乐", "视频"]
        .into_iter()
        .enumerate()
        .map(|(i, name)| {
            let path = lab
                .map(|p| p.join(name))
                .or_else(|| defaults[i].clone())
                .unwrap_or_default();
            Place {
                name: name.into(),
                available: path.is_dir(),
                path,
            }
        })
        .collect()
}
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReportStyle {
    #[default]
    Company,
    Year,
    Short,
    Adaptive,
}
impl Config {
    pub fn defaults(ps: &[Place]) -> Self {
        let routes = Kind::ALL
            .into_iter()
            .zip([2, 3, 5, 0, 4, 0])
            .map(|(kind, i)| {
                let folder = match kind {
                    Kind::Software => "安装包与压缩包",
                    Kind::Other => "其他文件",
                    _ => "来自下载",
                };
                Route {
                    kind,
                    root: ps[i].path.clone(),
                    folder: folder.into(),
                    enabled: ps[i].available && kind != Kind::Other,
                    auto: matches!(kind, Kind::Image | Kind::Music | Kind::Video),
                }
            })
            .collect();
        Self {
            sources: if ps[0].available {
                vec![ps[0].path.clone()]
            } else {
                vec![]
            },
            routes,
            topics: vec![],
            excluded: vec![],
            mode: Mode::Smart,
            read_content: false,
            use_history: true,
            keep_index: false,
            auto_index: false,
            media_tags: false,
            report_style: ReportStyle::Adaptive,
            smart_names: false,
            grace_secs: 300,
            tray: true,
            reduce_motion: false,
        }
    }
    pub fn may_save_titles(&self) -> bool {
        self.keep_index && self.read_content && self.mode != Mode::Rules
    }
    pub fn blocked(&self, path: &Path) -> bool {
        self.excluded.iter().any(|d| child_of(path, d))
    }
    pub fn validate_shape(&self) -> Result<()> {
        ensure!(
            !self.sources.is_empty() && self.sources.len() <= 24,
            "请选择 1 至 24 个来源目录"
        );
        ensure!(
            self.routes.len() == 6
                && self
                    .routes
                    .iter()
                    .map(|r| r.kind)
                    .collect::<HashSet<_>>()
                    .len()
                    == 6,
            "每个文件类型只允许一条默认去向"
        );
        ensure!(
            self.sources
                .iter()
                .map(|p| key(p))
                .collect::<HashSet<_>>()
                .len()
                == self.sources.len(),
            "来源重复，请移除重复目录"
        );
        ensure!(
            self.topics.len() <= 200 && self.excluded.len() <= 500,
            "规则或保护目录过多"
        );
        ensure!(
            self.grace_secs >= 10 && self.grace_secs <= 86400,
            "使用缓冲时间应为 10 秒至 24 小时"
        );
        ensure!(
            !self.smart_names || self.read_content,
            "开启标题命名需要允许本机读取内容"
        );
        ensure!(
            self.routes.iter().any(|r| r.enabled) || self.topics.iter().any(|t| t.enabled),
            "请至少开启一个去向"
        );
        for t in self.topics.iter().filter(|t| t.enabled) {
            ensure!(
                self.sources.iter().any(|s| key(s) == key(&t.source)),
                "样例来源已经停用，请调整样例"
            );
            ensure!(
                (2..=64).contains(&t.anchor.trim().chars().count())
                    && !t.anchor.contains(['\\', '/', '*', '?', '|']),
                "主题词需要 2 至 64 个字符，不含路径或通配符"
            );
            ensure!(
                !t.extensions.trim().is_empty()
                    && t.extensions.len() <= 240
                    && t.exclude.len() <= 512,
                "请填写有限的适用格式和排除词"
            );
            ensure!(
                !t.rename || (self.smart_names && self.read_content),
                "此样例需要先开启本地读取和标题命名"
            );
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stamp {
    pub object: String,
    pub size: u64,
    pub modified: u64,
    pub created: u64,
    pub directory: bool,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub path: PathBuf,
    pub object: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Active {
    pub config: Config,
    pub roots: HashMap<String, Binding>,
    pub revision: String,
    pub activated: i64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Draft {
    pub config: Config,
    pub step: u8,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Insight {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub media_folder: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
    pub title: String,
    pub origin: String,
    pub topic: String,
    #[serde(default)]
    pub evidence: String,
    pub bundle: String,
    #[serde(skip)]
    pub related: Option<usize>,
    pub suggestion: String,
    pub conflict: bool,
    pub uncertain: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Ready,
    Review,
    Protected,
    Waiting,
    Conflict,
    Held,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoStage {
    Writing,
    Waiting,
    Checking,
    Paused,
    Blocked,
    Conflict,
    Suggested,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoCondition {
    Downloading,
    WaitingDownload,
    Checking,
    Paused,
    DownloadUnverified,
    Missed,
    TypeNotAuthorized,
    PreviewOnly,
    Risky,
    Conflict,
    NeedsReview,
    Protected,
    Held,
    WaitingTemp,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoActionId {
    PreviewOld,
    ViewScope,
    AdjustScope,
    OpenPending,
    Progress,
    Resume,
    CheckSources,
    Locate,
    Undo,
    Conflicts,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoFocusKind {
    Stopped,
    Writing,
    Waiting,
    Checking,
    Scope,
    Conflict,
    Blocked,
    Done,
    Legacy,
    Idle,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AutoHaltKind {
    Interrupted,
    LogError,
    Paused,
    WatchLost,
    SourceUnavailable,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    #[serde(default)]
    pub existing: bool,
    #[serde(skip)]
    pub existing_object: String,
    pub id: String,
    pub name: String,
    pub from: PathBuf,
    pub to: Option<PathBuf>,
    pub kind: Kind,
    pub reason: String,
    pub insight: Insight,
    pub group: String,
    pub state: State,
    pub size: u64,
    pub directory: bool,
    pub scope: String,
    pub automatic: bool,
    pub remaining: u32,
    /// Kernel-classified reason why an automatic move did not happen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<AutoCondition>,
    #[serde(default)]
    pub preview_version: String,
    /// Kernel-computed stable identity of this file at its path: path key plus
    /// the complete file Stamp (object, size, modified, created, directory).
    /// Frontends use it to carry a selection across rescans only for the same
    /// unchanged file.
    #[serde(default)]
    pub identity: String,
}
impl Item {
    pub fn block(&mut self, s: State, why: impl ToString) {
        self.state = s;
        self.reason = why.to_string();
        self.automatic = false;
    }
}
#[derive(Clone, Debug)]
pub struct Plan {
    pub item: Item,
    pub stamp: Stamp,
    pub parents: Vec<Binding>,
    pub missing: Vec<PathBuf>,
    pub tree: Option<String>,
    pub revision: String,
    pub expires: i64,
}
/// Stable recovery hints. Journals written before this field keep their original error text.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UndoCause {
    Occupied,
    Changed,
    TreeChanged,
    DigestChanged,
    Companion,
    ReadPermission,
}

impl std::fmt::Display for UndoCause {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Occupied => "原名被占用，两份文件都已保留",
            Self::Changed => "归档后文件已被编辑或替换，保留现状",
            Self::TreeChanged => "目录内部已变化，保留现状",
            Self::DigestChanged => "文件内容已变化，已停止恢复",
            Self::Companion => "归档后出现同名配套文件，保持原位",
            Self::ReadPermission => "需要读取授权才能核对文件内容",
        })
    }
}
impl std::error::Error for UndoCause {}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub heading: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tone: String,
    pub id: String,
    pub batch: String,
    pub source: PathBuf,
    pub destination: PathBuf,
    pub kind: Kind,
    pub reason: String,
    pub group: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub project: String,
    pub time: i64,
    pub automatic: bool,
    pub status: String,
    pub note: String,
    pub directory: bool,
    pub size: u64,
    #[serde(default)]
    pub reverted: Option<i64>,
    /// Most recent undo failure that kept this archived entry in place.
    /// Missing in older journals; an empty string means no pending failure.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub undo_error: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_cause: Option<UndoCause>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undo_failed_at: Option<i64>,
}
impl Entry {
    pub fn needs_recheck(&self) -> bool {
        matches!(self.status.as_str(), "conflict" | "prepared" | "restoring")
    }

    pub fn clear_undo_failure(&mut self) {
        self.undo_error.clear();
        self.undo_cause = None;
        self.undo_failed_at = None;
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Record {
    pub entry: Entry,
    pub stamp: Stamp,
    pub parents: Vec<Binding>,
    pub tree: Option<String>,
    pub revision: String,
    #[serde(default)]
    pub digest: Option<String>,
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub done: usize,
    #[serde(default)]
    pub stopped: usize,
    pub issues: Vec<String>,
    pub batch: String,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchProgress {
    pub processed: usize,
    pub total: usize,
    pub done: usize,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    pub items: Vec<Item>,
    pub total: usize,
    pub remaining: usize,
    pub indexed: usize,
    pub folders: usize,
    pub ignored: usize,
    pub warnings: Vec<String>,
    pub token: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choice {
    pub id: String,
    pub keep_name: bool,
    pub custom_name: Option<String>,
    pub target: Option<PathBuf>,
    pub folder: Option<String>,
}
impl Choice {
    pub fn original(id: String) -> Self {
        Self {
            id,
            keep_name: false,
            custom_name: None,
            target: None,
            folder: None,
        }
    }
}
