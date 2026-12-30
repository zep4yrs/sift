//! Minimal Windows file authority. Never call MoveFileEx with replace or cross-volume copying.
use crate::model::*;
use anyhow::{bail, ensure, Context, Result};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    mem::{offset_of, size_of},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Component, Path, PathBuf, Prefix},
};
use windows_sys::Win32::{Foundation::FILETIME, Storage::FileSystem::*};

fn time(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
pub(crate) fn info(f: &File) -> Result<Stamp> {
    let mut i: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut i) } == 0 {
        return Err(io::Error::last_os_error().into());
    }
    ensure!(
        !special(i.dwFileAttributes),
        "链接、占位文件或脱机文件受保护"
    );
    let directory = i.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0;
    ensure!(directory || i.nNumberOfLinks == 1, "多硬链接文件保持原位");
    let ino = (u64::from(i.nFileIndexHigh) << 32) | u64::from(i.nFileIndexLow);
    ensure!(ino != 0, "无法取得稳定的文件标识");
    let created = time(i.ftCreationTime);
    Ok(Stamp {
        object: format!(
            "{:08x}-{:016x}-{:016x}",
            i.dwVolumeSerialNumber, ino, created
        ),
        size: (u64::from(i.nFileSizeHigh) << 32) | u64::from(i.nFileSizeLow),
        modified: time(i.ftLastWriteTime),
        created,
        directory,
    })
}
pub fn special(a: u32) -> bool {
    a & (FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
        != 0
}
fn open(p: &Path, access: u32, share: u32) -> Result<File> {
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(share)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
        .open(p)
        .with_context(|| format!("无法访问「{}」，请确认文件仍在且未占用", label(p)))?;
    Ok(file)
}
pub fn stamp(p: &Path) -> Result<Stamp> {
    info(&open(
        p,
        FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
    )?)
}
pub fn regular(p: &Path) -> Result<Stamp> {
    let meta = fs::symlink_metadata(p)?;
    ensure!(!special(meta.file_attributes()), "链接或云端占位项受保护");
    ensure!(
        meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) == 0,
        "隐藏和系统文件受保护"
    );
    stamp(p)
}
pub fn stable_read(p: &Path, s: &Stamp) -> Result<File> {
    let f = open(p, FILE_GENERIC_READ, FILE_SHARE_READ)?;
    ensure!(info(&f)? == *s && !s.directory, "读取前文件已变化");
    Ok(f)
}
pub fn valid_part(v: &str) -> Result<()> {
    ensure!(
        !v.is_empty()
            && v.encode_utf16().count() <= 200
            && v.trim() == v
            && !v.ends_with('.')
            && v != "."
            && v != "..",
        "名称空白、过长或末尾带点"
    );
    ensure!(
        !v.chars().any(|c| c.is_control()
            || "<>:\"/\\|?*".contains(c)
            || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')),
        "名称包含不支持的路径或字符"
    );
    let base = v
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        base.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$" | "CLOCK$"
    ) || (base.starts_with("COM") || base.starts_with("LPT"))
        && base.chars().count() == 4
        && base
            .chars()
            .last()
            .is_some_and(|c| "0123456789¹²³".contains(c));
    ensure!(!device, "名称属于 Windows 保留设备");
    Ok(())
}
pub fn relative(root: &Path, folder: &str) -> Result<PathBuf> {
    let mut dest = root.to_path_buf();
    if !folder.is_empty() {
        ensure!(folder.split(['\\', '/']).count() <= 8, "子目录层级过深");
        for part in folder.split(['\\', '/']) {
            valid_part(part)?;
            ensure!(!protect_component(part), "该目录名称受保护");
            dest.push(part);
        }
    }
    ensure!(dest.as_os_str().encode_wide().count() < 240, "目标目录太长");
    Ok(dest)
}
pub fn is_temp(n: &str) -> bool {
    let s = n.to_ascii_lowercase();
    s.starts_with("~$")
        || s.starts_with(".~")
        || [
            ".crdownload",
            ".tmp",
            ".part",
            ".partial",
            ".download",
            ".aria2",
            ".!qb",
            ".opdownload",
            ".td",
            ".temp",
            ".filepart",
        ]
        .iter()
        .any(|v| s.ends_with(v))
}
pub fn download_temp(n: &str) -> bool {
    let s = n.to_ascii_lowercase();
    [
        ".crdownload",
        ".part",
        ".partial",
        ".opdownload",
        ".download",
        ".filepart",
    ]
    .iter()
    .any(|v| s.ends_with(v))
}
// Use the same fixed-name markers at selection, preview, move and undo.
const PROJECT_NAMES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "package.json",
    "cargo.toml",
    "go.mod",
    "go.work",
    "pyproject.toml",
    "pom.xml",
    "cmakelists.txt",
    "pnpm-lock.yaml",
    "yarn.lock",
    "package-lock.json",
    "build.gradle",
    "project.godot",
    "node_modules",
    "unityplayer.dll",
    "steam_api64.dll",
    "steam_api.dll",
    "projectsettings",
    "unins000.dat",
    "electron.asar",
    "gameinfo.txt",
    "manifest.vdf",
    "gradlew",
    ".venv",
    "venv",
    "composer.json",
    "gemfile",
];
pub fn project_marker(n: &str) -> bool {
    let x = n.to_ascii_lowercase();
    PROJECT_NAMES.contains(&x.as_str())
        || [
            ".sln",
            ".csproj",
            ".vcxproj",
            ".uproject",
            ".xcodeproj",
            ".unity",
            ".blend",
            ".prproj",
            ".aep",
            ".slnx",
        ]
        .iter()
        .any(|s| x.ends_with(s))
}
fn protect_component(n: &str) -> bool {
    matches!(
        n.to_ascii_lowercase().as_str(),
        "windows"
            | "windowsapps"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "$recycle.bin"
            | "system volume information"
            | "onedrive"
            | "dropbox"
            | "icloud drive"
            | "icloudrive"
            | "google drive"
            | "wps云盘"
            | "baidusyncdisk"
            | ".git"
            | ".svn"
            | "node_modules"
            | "steamapps"
            | ".venv"
            | ".ssh"
            | ".gnupg"
    ) || n.to_ascii_lowercase().starts_with("onedrive - ")
}
fn volume_suffix(low: &str) -> bool {
    let Some((base, ext)) = low.rsplit_once('.') else {
        return false;
    };
    let digits = |s: &str| (2..=5).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_digit());
    if (ext.starts_with(['r', 'z']) && digits(&ext[1..]))
        || (digits(ext)
            && ext.len() >= 3
            && ([".rar", ".zip", ".7z", ".tar", ".gz", ".iso", ".xz"]
                .iter()
                .any(|s| base.ends_with(s))
                || matches!(ext, "001" | "002")))
    {
        return true;
    }
    matches!(ext, "rar" | "zip" | "7z")
        && base.rsplit_once(".part").is_some_and(|(_, index)| {
            !index.is_empty() && index.bytes().all(|c| c.is_ascii_digit())
        })
}
/// Probe matching names on this level only. Avoid recursive walks, opening
/// sidecars or following links. A missing or incomplete listing is not consent.
pub fn has_companion(p: &Path) -> bool {
    use windows_sys::Win32::Foundation::{
        ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_FILES, INVALID_HANDLE_VALUE,
    };
    let ext = extension(p);
    let candidates: &[&str] = match ext.as_str() {
        "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" | "flv" | "wmv" | "mpeg" | "mpg" | "mts"
        | "m2ts" | "3gp" => &[
            "srt", "ass", "ssa", "vtt", "sub", "idx", "sup", "lrc", "nfo", "heic", "heif", "jpg",
            "jpeg", "aae",
        ],
        "mp3" | "flac" | "ogg" | "m4a" | "wav" | "ape" | "wma" | "aac" | "opus" | "aiff"
        | "alac" => &["lrc", "krc", "cue", "srt", "vtt", "m3u", "m3u8"],
        "jpg" | "jpeg" | "dng" | "raw" | "cr2" | "nef" | "heic" | "heif" | "tif" | "tiff"
        | "png" | "psd" | "webp" | "avif" | "gif" => &["xmp", "aae", "pp3", "dop", "mov", "thm"],
        "zip" => &["z01", "z00", "001"],
        "rar" => &["r00", "r01", "001", "rev"],
        "7z" | "iso" | "tar" | "gz" => &["001", "002", "cue"],
        _ => return false,
    };
    let Some(stem) = p.file_stem().and_then(|v| v.to_str()) else {
        return true;
    };
    if stem.contains(['*', '?']) {
        return true;
    }
    let pattern = p.with_file_name(format!("{stem}.*"));
    let wide: Vec<u16> = pattern.as_os_str().encode_wide().chain([0]).collect();
    let mut data: WIN32_FIND_DATAW = unsafe { std::mem::zeroed() };
    // FindFirstFileW writes a single WIN32_FIND_DATAW, using our terminated name.
    let handle = unsafe { FindFirstFileW(wide.as_ptr(), &mut data) };
    if handle == INVALID_HANDLE_VALUE {
        return io::Error::last_os_error().raw_os_error() != Some(ERROR_FILE_NOT_FOUND as i32);
    }
    let mut protected = true;
    for _ in 0..128 {
        let len = data
            .cFileName
            .iter()
            .position(|c| *c == 0)
            .unwrap_or(data.cFileName.len());
        let name = String::from_utf16_lossy(&data.cFileName[..len]);
        let lower = name.to_ascii_lowercase();
        if lower
            .rsplit_once('.')
            .is_some_and(|(_, suffix)| candidates.contains(&suffix))
        {
            break;
        }
        if unsafe { FindNextFileW(handle, &mut data) } == 0 {
            protected =
                io::Error::last_os_error().raw_os_error() != Some(ERROR_NO_MORE_FILES as i32);
            break;
        }
    }
    unsafe {
        FindClose(handle);
    }
    protected
}
pub fn dangerous_file(p: &Path) -> bool {
    let name = label(p);
    let low = name.to_lowercase();
    project_marker(&name)
        || low.starts_with('.')
        || low.starts_with('~')
        || low == "thumbs.db"
        || low == "desktop.ini"
        || matches!(
            extension(p).as_str(),
            "lnk"
                | "url"
                | "dll"
                | "sys"
                | "pdb"
                | "dylib"
                | "so"
                | "ini"
                | "reg"
                | "bat"
                | "cmd"
                | "ps1"
                | "vbs"
                | "js"
                | "ts"
                | "jsx"
                | "tsx"
                | "py"
                | "c"
                | "cpp"
                | "rs"
                | "java"
                | "go"
                | "class"
                | "hpp"
                | "h"
                | "json"
                | "toml"
                | "yaml"
                | "yml"
                | "lock"
                | "db"
                | "sqlite"
                | "sqlite3"
                | "db3"
                | "sqlite-wal"
                | "sqlite-shm"
                | "cfg"
                | "cue"
                | "srt"
                | "vtt"
                | "ssa"
                | "idx"
                | "sup"
                | "lrc"
                | "krc"
                | "xmp"
                | "aae"
                | "pp3"
                | "dop"
                | "thm"
                | "rev"
                | "sub"
                | "ass"
                | "m3u"
                | "m3u8"
                | "torrent"
                | "crx"
        )
        || (matches!(extension(p).as_str(), "exe" | "msi" | "com" | "scr")
            && matches!(
                p.file_stem()
                    .and_then(|i| Path::new(i).extension())
                    .and_then(|i| i.to_str())
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "pdf" | "doc" | "docx" | "jpg" | "jpeg" | "txt" | "png" | "xlsx"
            ))
        || volume_suffix(&low)
}
fn path_rules(p: &Path) -> Result<()> {
    ensure!(
        p.is_absolute()
            && matches!(p.components().next(),Some(Component::Prefix(a)) if matches!(a.kind(),Prefix::Disk(_))),
        "仅支持本机盘符路径"
    );
    let text = p.to_str().context("文件名编码无法安全显示")?;
    ensure!(
        text.encode_utf16().count() < 259
            && !text.split(['\\', '/']).any(|c| c == ".." || c == "."),
        "路径过长或包含相对跳转"
    );
    let drive: Vec<u16> = text[..2].encode_utf16().chain([92, 0]).collect();
    ensure!(
        unsafe { GetDriveTypeW(drive.as_ptr()) } == 3,
        "仅支持本地固定磁盘"
    );
    for c in p.components().skip(2) {
        if let Component::Normal(v) = c {
            let n = v.to_str().context("无效路径")?;
            valid_part(n)?;
            ensure!(!protect_component(n), "系统、工程或同步目录受保护");
        } else {
            bail!("无效目录分量")
        }
    }
    for n in ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"] {
        if let Some(d) = std::env::var_os(n) {
            ensure!(!child_of(p, Path::new(&d)), "OneDrive 目录仅供查看")
        }
    }
    Ok(())
}
pub fn root_ok(p: &Path) -> Result<()> {
    path_rules(p)?;
    ensure!(p.parent().is_some(), "不能直接接管整个磁盘");
    ensure!(
        !dirs::home_dir().is_some_and(|h| key(&h) == key(p)),
        "请选择用户主目录下的具体文件夹"
    );
    Ok(())
}
pub fn same_volume(a: &Path, b: &Path) -> bool {
    key(a).get(..2) == key(b).get(..2)
}
fn ancestry(p: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = p
        .ancestors()
        .filter(|a| a.parent().is_some())
        .map(Path::to_path_buf)
        .collect();
    v.reverse();
    v
}
pub fn folders(p: &Path, allow_missing: bool) -> Result<(Vec<Binding>, Vec<PathBuf>)> {
    root_ok(p)?;
    let mut bound = Vec::new();
    let mut missing = Vec::new();
    for d in ancestry(p) {
        if !missing.is_empty() {
            missing.push(d);
            continue;
        }
        match fs::symlink_metadata(&d) {
            Err(e) if e.kind() == io::ErrorKind::NotFound && allow_missing => {
                missing.push(d);
                continue;
            }
            Err(e) => return Err(e).with_context(|| format!("目录不可用 · {}", d.display())),
            Ok(meta) => ensure!(
                meta.is_dir() && !special(meta.file_attributes()),
                "目标经过联接、链接或云端占位项"
            ),
        }
        let s = stamp(&d)?;
        ensure!(s.directory, "路径已被文件占用");
        bound.push(Binding {
            path: d,
            object: s.object,
        });
    }
    Ok((bound, missing))
}
fn project_at(dir: &Path) -> bool {
    let mut wide = Vec::with_capacity(300);
    wide.extend(dir.as_os_str().encode_wide());
    wide.push(92);
    let len = wide.len();
    for name in PROJECT_NAMES {
        wide.truncate(len);
        wide.extend(name.encode_utf16());
        wide.push(0);
        if wide.len() >= 260 {
            if fs::symlink_metadata(dir.join(name)).is_ok() {
                return true;
            }
            continue;
        }
        // The query takes only a NUL-terminated path and never reads the file.
        if unsafe { GetFileAttributesW(wide.as_ptr()) } != INVALID_FILE_ATTRIBUTES {
            return true;
        }
    }
    false
}
pub fn has_project_ancestor(p: &Path) -> bool {
    p.ancestors()
        .take_while(|d| d.parent().is_some())
        .any(project_at)
}

// A batch checks the two changing leaf directories afresh for every file.
// For a shared ancestor, Windows can tell us if *any* name changed. The
// notification carries no names. Pin the directory, arm before probing, and
// re-probe on every signal, API error, or timeout. Nothing outlives the batch.
struct QuietAncestor {
    _pin: File,
    notification: windows_sys::Win32::Foundation::HANDLE,
    since: std::time::Instant,
}
impl Drop for QuietAncestor {
    fn drop(&mut self) {
        // Created by FindFirstChangeNotificationW, owned only by this guard.
        unsafe {
            FindCloseChangeNotification(self.notification);
        }
    }
}
impl QuietAncestor {
    fn begin(dir: &Path) -> Option<Self> {
        let pin = open(
            dir,
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
        )
        .ok()?;
        if !info(&pin).ok()?.directory {
            return None;
        }
        let wide: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
        // Watch this directory only; no recursive observation or event stream.
        let notification = unsafe {
            FindFirstChangeNotificationW(
                wide.as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_DIR_NAME | FILE_NOTIFY_CHANGE_FILE_NAME,
            )
        };
        if notification == windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE
            || notification.is_null()
        {
            return None;
        }
        Some(Self {
            _pin: pin,
            notification,
            since: std::time::Instant::now(),
        })
    }
    fn unchanged(&self) -> bool {
        self.since.elapsed() < std::time::Duration::from_millis(500)
            && unsafe {
                windows_sys::Win32::System::Threading::WaitForSingleObject(self.notification, 0)
            } == windows_sys::Win32::Foundation::WAIT_TIMEOUT
    }
}
#[derive(Default)]
pub(crate) struct BatchChecks {
    enabled: bool,
    clean: HashMap<PathBuf, QuietAncestor>,
}
impl BatchChecks {
    pub fn for_count(count: usize) -> Self {
        Self {
            enabled: count >= 4,
            ..Self::default()
        }
    }
    pub fn has_project(&mut self, p: &Path, checked: Option<&Path>) -> bool {
        for dir in p.ancestors().take_while(|d| d.parent().is_some()) {
            if checked.is_some_and(|other| other.starts_with(dir)) {
                break;
            }
            if self.enabled && dir != p {
                if self.clean.get(dir).is_some_and(QuietAncestor::unchanged) {
                    continue;
                }
                self.clean.remove(dir);
                if self.clean.len() < 96 {
                    if let Some(watch) = QuietAncestor::begin(dir) {
                        if project_at(dir) {
                            return true;
                        }
                        self.clean.insert(dir.to_owned(), watch);
                        continue;
                    }
                }
            }
            if project_at(dir) {
                return true;
            }
        }
        false
    }
}
pub fn bindings(c: &Config, lab: Option<&Path>) -> Result<HashMap<String, Binding>> {
    c.validate_shape()?;
    let mut map = HashMap::new();
    for p in c
        .sources
        .iter()
        .chain(c.routes.iter().filter(|r| r.enabled).map(|r| &r.root))
        .chain(c.topics.iter().filter(|r| r.enabled).map(|r| &r.root))
    {
        if let Some(l) = lab {
            ensure!(child_of(p, l), "体验区只能使用样本目录");
        }
        ensure!(!c.blocked(p), "该目录已排除 · {}", p.display());
        let (dirs, _) = folders(p, false)?;
        ensure!(
            !has_project_ancestor(p),
            "目标或来源位于工程中 · {}",
            p.display()
        );
        let bind = dirs.last().context("请选择具体文件夹")?.clone();
        map.insert(key(p), bind);
    }
    let sources: HashSet<String> = c
        .sources
        .iter()
        .filter_map(|s| map.get(&key(s)).map(|b| b.object.clone()))
        .collect();
    ensure!(sources.len() == c.sources.len(), "同一来源不可重复启用");
    for (r, f) in c
        .routes
        .iter()
        .filter(|r| r.enabled)
        .map(|r| (&r.root, &r.folder))
        .chain(
            c.topics
                .iter()
                .filter(|t| t.enabled)
                .map(|t| (&t.root, &t.folder)),
        )
    {
        let dst = relative(r, f)?;
        ensure!(!c.blocked(&dst), "去向在受保护目录内");
        ensure!(
            !c.sources.iter().any(|s| key(s) == key(&dst)),
            "去向也是监听来源，可能循环。请指定一个子目录"
        );
        let (chain, missing) = folders(&dst, true)?;
        ensure!(
            !has_project_ancestor(chain.last().context("目标根不可用")?.path.as_path()),
            "不能写入工程内部"
        );
        if missing.is_empty() {
            let b = chain.last().unwrap();
            ensure!(!sources.contains(&b.object), "去向与来源为同一目录");
            map.insert(key(&dst), b.clone());
        }
        for b in chain {
            map.insert(key(&b.path), b);
        }
    }
    Ok(map)
}
/// Only the exact, empty directory that this app created is eligible for removal.
/// Directory identity and emptiness are enforced on the same pinned OS object.
pub fn remove_created_empty(b: &Binding) -> Result<bool> {
    let f = open(
        &b.path,
        DELETE | FILE_READ_ATTRIBUTES,
        FILE_SHARE_READ | FILE_SHARE_WRITE,
    )?;
    let st = info(&f)?;
    ensure!(
        st.directory && st.object == b.object,
        "目录身份已变更，已保留"
    );
    let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
    let ok = unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            (&disposition as *const FILE_DISPOSITION_INFO).cast(),
            size_of::<FILE_DISPOSITION_INFO>() as u32,
        )
    };
    if ok == 0 {
        let e = io::Error::last_os_error();
        if e.kind() == io::ErrorKind::DirectoryNotEmpty {
            return Ok(false);
        }
        return Err(e.into());
    }
    Ok(true)
}
pub fn check_binding(b: &Binding) -> Result<()> {
    let s = stamp(&b.path)?;
    ensure!(
        s.directory && s.object == b.object,
        "目录身份已改变，请重新选择 · {}",
        b.path.display()
    );
    Ok(())
}
pub fn verify_root(a: &Active, p: &Path) -> Result<()> {
    verify_batch_root(a, p, &mut BatchChecks::default())
}
pub(crate) fn verify_batch_root(a: &Active, p: &Path, checks: &mut BatchChecks) -> Result<()> {
    folders(p, false)?;
    let b = a.roots.get(&key(p)).context("目录没有获得授权")?;
    check_binding(b)?;
    ensure!(
        !a.config.blocked(p) && !checks.has_project(p, None),
        "受保护的工程或排除目录"
    );
    Ok(())
}
pub fn absent(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Ok(_) => bail!("目标已存在同名项目，未覆盖"),
        Err(e) => Err(e.into()),
    }
}
pub struct HeldDirs {
    handles: Vec<File>,
    seen: HashSet<String>,
}
impl HeldDirs {
    pub fn lock(bindings: &[Binding]) -> Result<Self> {
        let mut locks = Self {
            handles: vec![],
            seen: HashSet::new(),
        };
        for b in bindings {
            locks.add(b)?;
        }
        Ok(locks)
    }
    pub fn add(&mut self, b: &Binding) -> Result<()> {
        if self.seen.insert(key(&b.path)) {
            let h = open(
                &b.path,
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
            )?;
            let s = info(&h)?;
            ensure!(s.directory && s.object == b.object, "目录在预览后被替换");
            self.handles.push(h);
        } else {
            check_binding(b)?;
        }
        Ok(())
    }
}
// Keep the original file handle until the kernel has performed the single no-replace rename.
// The source cannot be swapped between validation and use. Every ancestor is pinned by HeldDirs.
pub struct Moving {
    file: File,
}
impl Moving {
    pub fn lock(p: &Path, s: &Stamp, readable: bool) -> Result<Self> {
        let file = open(
            p,
            DELETE | FILE_READ_ATTRIBUTES | if readable { FILE_GENERIC_READ } else { 0 },
            if s.directory {
                FILE_SHARE_READ | FILE_SHARE_WRITE
            } else {
                0
            },
        )?;
        ensure!(info(&file)? == *s, "源项目已被改动，请刷新");
        Ok(Self { file })
    }
    pub fn digest(&mut self) -> Result<String> {
        let mut hash = blake3::Hasher::new();
        let mut buf = [0_u8; 64 * 1024];
        loop {
            let n = self.file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
        }
        Ok(hash.finalize().to_hex().to_string())
    }
    pub fn rename(self, dest: &Path) -> Result<()> {
        path_rules(dest)?;
        absent(dest)?;
        let name: Vec<u16> = dest.as_os_str().encode_wide().collect();
        let bytes = name.len() * 2;
        let count = size_of::<FILE_RENAME_INFO>() + bytes;
        let mut buf = vec![0_u64; count.div_ceil(8)];
        // FILE_RENAME_INFO has a variable-length UTF-16 tail. Zero initialization keeps
        // ReplaceIfExists false and RootDirectory null for an absolute local destination.
        unsafe {
            let data = buf.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            (*data).FileNameLength = bytes as u32;
            let start = data
                .cast::<u8>()
                .add(offset_of!(FILE_RENAME_INFO, FileName))
                .cast::<u16>();
            std::ptr::copy_nonoverlapping(name.as_ptr(), start, name.len());
            if SetFileInformationByHandle(
                self.file.as_raw_handle(),
                FileRenameInfo,
                data.cast(),
                count as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error()).context("Windows 拒绝移动，未覆盖目标");
            }
        }
        Ok(())
    }
}
pub fn tree_fingerprint(p: &Path, c: &Config) -> Result<String> {
    ensure!(
        !c.excluded.iter().any(|d| child_of(d, p) || child_of(p, d)),
        "文件夹包含受保护的目录"
    );
    ensure!(
        !c.sources.iter().any(|d| child_of(d, p))
            && !c.routes.iter().any(|r| r.enabled && child_of(&r.root, p))
            && !c.topics.iter().any(|t| t.enabled && child_of(&t.root, p)),
        "文件夹中包含正在使用的来源或去向"
    );
    let mut dirs = vec![p.to_path_buf()];
    let mut rows = vec![];
    while let Some(dir) = dirs.pop() {
        ensure!(dir.components().count() < 64, "目录层级过深");
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            let n = label(&path);
            ensure!(rows.len() < 4000, "整目录预检上限为 4000 项，已保持原位");
            ensure!(
                !is_temp(&n)
                    && !dangerous_file(&path)
                    && !protect_component(&n)
                    && !matches!(
                        extension(&path).as_str(),
                        "exe"
                            | "msi"
                            | "bin"
                            | "jar"
                            | "dll"
                            | "iso"
                            | "class"
                            | "pak"
                            | "dat"
                            | "appx"
                            | "lib"
                            | "pyd"
                            | "asar"
                            | "vst3"
                            | "bundle"
                    ),
                "发现工程、软件或配套资源 · {}",
                n
            );
            let s = regular(&path)?;
            if s.directory {
                dirs.push(path.clone());
            }
            rows.push((
                path.strip_prefix(p)?
                    .to_str()
                    .context("路径含非标准字符")?
                    .to_owned(),
                s,
            ));
        }
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(blake3::hash(&serde_json::to_vec(&rows)?)
        .to_hex()
        .to_string())
}
