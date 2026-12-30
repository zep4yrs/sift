//! Opt-in model installation. Only pinned, public project assets are downloadable.
//! The archive is verified and extracted from the same exclusive handle. A complete,
//! verified directory becomes visible in one no-replace rename.
use crate::{guard, vision};
use anyhow::{bail, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};
use windows_sys::Win32::Storage::FileSystem::{
    FileDispositionInfo, GetDiskFreeSpaceExW, SetFileInformationByHandle, DELETE,
    FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE,
};

mod http;
#[cfg(test)]
mod tests;

// Independent of the desktop release checksums, which include the compiled binary.
const LENGTH: u64 = 1_379_169_660;
const SHA: &str = "0aa273e99b63baf21cf92b5ad352344e16551e3ba64772577250e3a2672b5750";
const LEGACY_LENGTH: u64 = 1_384_388_167;
const LEGACY_SHA: &str = "5b395b703814e5233201fb3257db5f5e7f0504523c4ab7d7841c5185609ade3f";
const UNPACKED: u64 = 1_467_147_865;
const BLOCK: usize = 512 * 1024;
const NOTICES: [&str; 6] = [
    "LICENSE-llama.cpp.txt",
    "LICENSE-GLM-OCR.txt",
    "LICENSE-LLVM-OpenMP",
    "LICENSE-Sift.txt",
    "LICENSE-Sift-NOTICE.txt",
    "README.md",
];

#[derive(Clone, Copy, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Auto,
    Cnb,
    Github,
    Local,
    Folder,
    Current,
}
impl Source {
    fn route(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Cnb => Some((
                "cnb.cool",
                "/feng-qiao/sift/-/releases/download/v1.0.0/Sift-GLM-OCR-1.0.0-Q8-CPU.zip",
            )),
            Self::Github => Some((
                "github.com",
                "/zep4yrs/sift/releases/download/v1.0.0/Sift-GLM-OCR-1.0.0-Q8-CPU.zip",
            )),
            _ => None,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Auto => "自动选择",
            Self::Cnb => "CNB",
            Self::Github => "GitHub",
            Self::Local => "本地 ZIP",
            Self::Folder => "本地文件夹",
            Self::Current => "当前增强包",
        }
    }
}

#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub busy: bool,
    phase: &'static str,
    source: String,
    bytes: u64,
    total: u64,
    cached: u64,
    message: String,
}

impl Progress {
    pub fn phase_ready(&self) -> bool {
        self.phase == "ready"
    }
}

#[derive(Default)]
pub struct Installer {
    state: Mutex<Progress>,
    cancel: AtomicBool,
}

pub fn destination(home: &Path) -> PathBuf {
    home.join("models").join("GLM-OCR-Q8-0aa273e9")
}
fn cache(home: &Path) -> PathBuf {
    home.join("models")
        .join("Sift-GLM-OCR-1.0.0-Q8-CPU.zip.part")
}
fn cached(home: &Path) -> u64 {
    guard::regular(&cache(home)).map_or(0, |s| s.size.min(LENGTH))
}

fn partial(p: &Path) -> Result<File> {
    let f = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .access_mode(FILE_GENERIC_READ | FILE_GENERIC_WRITE | DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .share_mode(0)
        .open(p)?;
    let s = guard::info(&f)?;
    ensure!(
        !s.directory && s.size <= LENGTH,
        "下载缓存不可用，请检查增强包目录"
    );
    Ok(f)
}
// Dispose only the open, verified, application-owned partial, never a user-selected ZIP.
fn discard(f: &File) -> Result<()> {
    guard::info(f)?;
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error().into());
    }
    Ok(())
}
fn pin_storage(home: &Path) -> Result<guard::HeldDirs> {
    let models = home.join("models");
    let (bindings, missing) = guard::folders(&models, true)?;
    let _parents = guard::HeldDirs::lock(&bindings)?;
    if !missing.is_empty() {
        ensure!(missing.len() == 1, "配置目录不存在");
        fs::create_dir(&models)?;
    }
    guard::HeldDirs::lock(&guard::folders(&models, false)?.0)
}
fn check_space(home: &Path, required: u64) -> Result<()> {
    let dir: Vec<u16> = home.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut free = 0;
    if unsafe {
        GetDiskFreeSpaceExW(
            dir.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error()).context("无法读取本地可用空间");
    }
    let need = required + 32 * 1024 * 1024;
    ensure!(
        free >= need,
        "剩余空间不足，还需腾出约 {} MB",
        (need - free).div_ceil(1_000_000)
    );
    Ok(())
}

impl Installer {
    pub fn new(home: &Path) -> Self {
        Self {
            state: Mutex::new(Progress {
                phase: "idle",
                cached: cached(home),
                total: LENGTH,
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, Progress> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn status(&self) -> Progress {
        self.lock().clone()
    }
    fn begin(&self) -> Result<()> {
        let mut s = self.lock();
        ensure!(!s.busy, "已有安装任务正在运行");
        self.cancel.store(false, Ordering::Release);
        *s = Progress {
            busy: true,
            phase: "starting",
            cached: s.cached,
            total: LENGTH,
            ..Default::default()
        };
        Ok(())
    }
    pub fn pause(&self) {
        let mut s = self.lock();
        if s.busy {
            self.cancel.store(true, Ordering::Release);
            s.phase = "stopping";
        }
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Ordering::Acquire), "已暂停安装");
        Ok(())
    }
    fn report(&self, phase: &'static str, source: &str, bytes: u64, total: u64) {
        let mut s = self.lock();
        if s.phase != "stopping" {
            s.phase = phase;
        }
        source.clone_into(&mut s.source);
        s.bytes = bytes;
        s.total = total;
        if phase == "download" {
            s.cached = bytes;
        }
    }
    pub fn clear(&self, home: &Path) -> Result<()> {
        let mut s = self.lock();
        ensure!(!s.busy, "请先暂停安装");
        let _pins = pin_storage(home)?;
        if cache(home).try_exists()? {
            discard(&partial(&cache(home))?)?;
        }
        *s = Progress {
            phase: "idle",
            total: LENGTH,
            ..Default::default()
        };
        Ok(())
    }
    pub fn install(
        &self,
        home: &Path,
        source: Source,
        local: Option<&Path>,
        register: impl FnOnce(&Path) -> Result<()>,
    ) -> Result<()> {
        self.begin()?;
        let result = self
            .prepare(home, source, local)
            .and_then(|dir| register(&dir));
        let remaining = cached(home);
        let mut s = self.lock();
        s.busy = false;
        s.cached = remaining;
        match &result {
            Ok(()) => {
                s.phase = "ready";
                s.message = "已通过完整性校验，可以在文件详情中复核标题".into();
            }
            Err(_) if self.cancel.load(Ordering::Acquire) => {
                s.phase = "paused";
                s.message = if s.cached > 0 {
                    "已保留下载进度，下次可以继续"
                } else {
                    "安装已停止，原有设置未改变"
                }
                .into();
                return Ok(());
            }
            Err(e) => {
                s.phase = "error";
                s.message = format!("{e:#}");
            }
        }
        result
    }
    fn copy_payload(
        &self,
        file: &mut File,
        body: &mut impl Read,
        start: u64,
        total: u64,
        source: &str,
    ) -> Result<()> {
        self.check()?;
        ensure!(
            start < total && (start == 0 || file.metadata()?.len() == start),
            "续传位置已变化"
        );
        if start == 0 {
            file.set_len(0)?;
        }
        file.seek(SeekFrom::Start(start))?;
        let mut buf = vec![0; BLOCK];
        let mut done = start;
        self.report("download", source, done, total);
        loop {
            self.check()?;
            let n = body.read(&mut buf).context("下载中断，已保留进度")?;
            if n == 0 {
                break;
            }
            ensure!(n as u64 <= total - done, "下载内容超过预期大小");
            file.write_all(&buf[..n])?;
            done += n as u64;
            self.report("download", source, done, total);
        }
        file.sync_data()?;
        ensure!(done == total, "下载中断，已保留进度");
        Ok(())
    }
    fn archive_hash(&self, file: &mut File, source: &str, legacy: bool) -> Result<bool> {
        let len = file.metadata()?.len();
        let expected = if legacy && len == LEGACY_LENGTH {
            LEGACY_SHA
        } else {
            ensure!(
                len == LENGTH,
                "请选择完整的拾序 GLM-OCR Q8 CPU 增强包 ZIP（1.0.0 或 0.1.1）"
            );
            SHA
        };
        file.rewind()?;
        let mut sum = Sha256::new();
        let mut buf = vec![0; BLOCK];
        let mut read = 0;
        self.report("hash", source, 0, len);
        loop {
            self.check()?;
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            sum.update(&buf[..n]);
            read += n as u64;
            self.report("hash", source, read, len);
        }
        ensure!(read == len, "读取增强包时文件发生变化");
        use std::fmt::Write as _;
        let mut hex = String::with_capacity(64);
        for byte in sum.finalize() {
            write!(hex, "{byte:02x}")?;
        }
        Ok(hex == expected)
    }
    fn download(&self, file: &mut File, source: Source) -> Result<&'static str> {
        let sources: &[Source] = if source == Source::Auto {
            &[Source::Cnb, Source::Github]
        } else {
            std::slice::from_ref(&source)
        };
        let mut failures = Vec::new();
        for &mirror in sources {
            self.check()?;
            let (host, path) = mirror.route().context("未知下载来源")?;
            let label = mirror.label();
            let run = (|| -> Result<()> {
                let start = file.metadata()?.len();
                if start < LENGTH {
                    self.report("connecting", label, start, LENGTH);
                    let mut body = http::Response::get(host, path, start, LENGTH)
                        .context("连接失败，请检查网络或切换来源")?;
                    let offset = body.start;
                    self.copy_payload(file, &mut body, offset, LENGTH, label)?;
                }
                if !self.archive_hash(file, label, false)? {
                    file.set_len(0)?;
                    bail!("下载包校验失败，已丢弃损坏的数据");
                }
                Ok(())
            })();
            match run {
                Ok(()) => return Ok(label),
                Err(e) => failures.push(format!("{label} · {e:#}")),
            }
        }
        bail!("{}", failures.join("。"))
    }
    fn prepare(&self, home: &Path, source: Source, local: Option<&Path>) -> Result<PathBuf> {
        self.check()?;
        if matches!(source, Source::Folder | Source::Current) {
            let path = local.context("请选择增强包目录")?;
            self.report("verify", source.label(), 0, 0);
            vision::verify(path, &self.cancel)?;
            self.check()?;
            return Ok(path.to_owned());
        }
        let _storage = pin_storage(home)?;
        let dest = destination(home);
        if dest.try_exists()? {
            self.report("verify", "本机已安装", 0, 0);
            vision::verify(&dest, &self.cancel)
                .context("已有增强包校验失败，已保留原目录。请使用其他完整的增强包目录")?;
            self.check()?;
            return Ok(dest);
        }
        let (mut file, label) = if source == Source::Local {
            let path = local.context("请选择本地 ZIP")?;
            let _dir = guard::HeldDirs::lock(
                &guard::folders(path.parent().context("无效路径")?, false)?.0,
            )?;
            let mut f = guard::stable_read(path, &guard::regular(path)?)?;
            check_space(home, UNPACKED)?;
            ensure!(
                self.archive_hash(&mut f, source.label(), true)?,
                "压缩包 SHA-256 不一致，已停止安装，请重新获取官方增强包"
            );
            (f, source.label())
        } else {
            let mut f = partial(&cache(home))?;
            check_space(home, UNPACKED + LENGTH - f.metadata()?.len())?;
            let label = self.download(&mut f, source)?;
            (f, label)
        };
        file.rewind()?;
        self.unpack(&mut file, &dest, label)?;
        if source != Source::Local {
            // A cleanup error must not invalidate a correctly installed model.
            let _ = discard(&file);
        }
        Ok(dest)
    }
    fn unpack(&self, file: &mut File, dest: &Path, label: &str) -> Result<()> {
        self.check()?;
        let mut zip = zip::ZipArchive::new(file)?;
        let names = approved_members(&mut zip)?;
        let stage = dest.with_file_name(format!(".install-{}", uuid::Uuid::new_v4().simple()));
        fs::create_dir(&stage)?;
        let initial = guard::stamp(&stage)?;
        let _pin = guard::HeldDirs::lock(&guard::folders(&stage, false)?.0)?;
        let mut created = Vec::new();
        let result = (|| -> Result<()> {
            let mut buf = vec![0; BLOCK];
            let mut done = 0;
            self.report("unpack", label, 0, UNPACKED);
            for (index, name) in names {
                self.check()?;
                let mut entry = zip.by_index(index)?;
                let path = stage.join(name);
                let mut target = OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .share_mode(0)
                    .open(&path)?;
                created.push((path, guard::info(&target)?.object));
                let mut remaining = entry.size();
                loop {
                    self.check()?;
                    let n = entry.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    ensure!(n as u64 <= remaining, "解包数据超过预期大小");
                    target.write_all(&buf[..n])?;
                    remaining -= n as u64;
                    done += n as u64;
                    self.report("unpack", label, done, UNPACKED);
                }
                ensure!(remaining == 0, "解包内容不完整");
                target.sync_data()?;
            }
            self.report("verify", label, 0, 0);
            vision::verify(&stage, &self.cancel)?;
            self.check()
        })();
        if let Err(e) = result {
            // Never recursively remove this directory. Remove only entries we created.
            for (p, id) in &created {
                if guard::stamp(p).is_ok_and(|s| s.object == *id) {
                    let _ = fs::remove_file(p);
                }
            }
            drop(_pin);
            if guard::stamp(&stage).is_ok_and(|s| s.object == initial.object) {
                let _ = fs::remove_dir(&stage);
            }
            return Err(e);
        }
        drop(_pin);
        let ready = guard::stamp(&stage)?;
        ensure!(ready.object == initial.object, "安装目录已变化");
        guard::Moving::lock(&stage, &ready, false)?.rename(dest)
    }
}

fn approved_members<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Result<Vec<(usize, String)>> {
    let mut runtime = HashMap::new();
    for row in vision::MANIFEST.lines() {
        let mut fields = row.split('\t');
        let size = fields.nth(1).context("缺少模型长度")?.parse::<u64>()?;
        let name = fields.next().context("缺少模型名称")?;
        runtime.insert(name, size);
    }
    let count = runtime.len() + NOTICES.len();
    ensure!(
        (count..=count + 1).contains(&zip.len()),
        "增强包文件数量不符"
    );
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let mut total = 0;
    for index in 0..zip.len() {
        let entry = zip.by_index(index)?;
        let name = entry
            .name()
            .strip_prefix("Sift-GLM-OCR/")
            .context("增强包目录不符")?;
        if name.is_empty() && entry.is_dir() && entry.size() == 0 {
            continue;
        }
        ensure!(
            entry.is_file() && !entry.is_symlink() && seen.insert(name.to_owned()),
            "增强包包含链接或重复项目"
        );
        if let Some(size) = runtime.get(name) {
            ensure!(entry.size() == *size, "增强包文件长度不符");
        } else {
            ensure!(
                NOTICES.contains(&name) && (1..=1024 * 1024).contains(&entry.size()),
                "增强包包含额外内容"
            );
        }
        total += entry.size();
        names.push((index, name.to_owned()));
    }
    ensure!(
        names.len() == count && total <= UNPACKED,
        "增强包内容与版本不符"
    );
    Ok(names)
}
