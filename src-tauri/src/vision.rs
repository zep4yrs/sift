//! Optional GLM-OCR recognition. One RGB header crop over stdin only.
//! Results remain manual suggestions, never automatic move instructions.
use crate::{
    guard,
    model::*,
    reader::{self, Reading},
};
use anyhow::{bail, ensure, Context, Result};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicBool, Ordering},
};
use windows::{
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
    Storage::Streams::{Buffer, DataReader, InMemoryRandomAccessStream},
};

pub(crate) const MANIFEST: &str = include_str!("../models/vision-b3.tsv");
const NAME: &str = "sift-vision.exe";
const MAX_FRAME: u64 = 1400 * 1400 * 3 + 8;
pub fn autodetect() -> Option<PathBuf> {
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("SIFT_TEST_VISION")
        .filter(|_| std::env::var_os("SIFT_TEST_HOME").is_some())
    {
        return Some(p.into());
    }
    let root = std::env::current_exe().ok()?.parent()?.join("Sift-GLM-OCR");
    root.join(NAME).is_file().then_some(root)
}
pub fn eligible(path: &Path) -> bool {
    matches!(
        extension(path).as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "bmp" | "webp" | "heic" | "tif" | "tiff"
    )
}

pub struct Pack {
    _folder: guard::HeldDirs,
    _files: Vec<File>,
}
pub fn verify(dir: &Path, cancel: &AtomicBool) -> Result<Pack> {
    let folder = guard::HeldDirs::lock(&guard::folders(dir, false)?.0)?;
    let mut files = vec![];
    let mut names = std::collections::HashSet::new();
    let mut block = vec![0; 512 * 1024];
    for line in MANIFEST.lines() {
        let mut fields = line.split('\t');
        let hash = fields.next().context("缺少模型摘要")?;
        let len = fields.next().context("缺少模型长度")?.parse::<u64>()?;
        let name = fields.next().context("缺少模型名称")?;
        let path = dir.join(name);
        let s = guard::regular(&path).with_context(|| format!("增强包缺少 {name}"))?;
        ensure!(!s.directory && s.size == len, "增强包文件大小不符 · {name}");
        let mut file = guard::stable_read(&path, &s)?;
        let mut hasher = blake3::Hasher::new();
        loop {
            if cancel.load(Ordering::Acquire) {
                bail!("已取消，文件未移动")
            }
            let n = file.read(&mut block)?;
            if n == 0 {
                break;
            }
            hasher.update(&block[..n]);
        }
        ensure!(
            hasher.finalize().to_hex().as_str() == hash,
            "增强包版本不符或文件已损坏 · {name}"
        );
        names.insert(name.to_lowercase());
        files.push(file);
    }
    ensure!(names.contains(NAME) && names.len() > 6, "增强包清单不完整");
    for row in fs::read_dir(dir)? {
        let p = row?.path();
        let name = label(&p).to_lowercase();
        ensure!(
            names.contains(&name)
                || name.starts_with("license-") && matches!(extension(&p).as_str(), "" | "txt")
                || name == "readme.md",
            "增强包中有未核验的文件，请选择独立的原始模型包"
        );
    }
    Ok(Pack {
        _folder: folder,
        _files: files,
    })
}
fn frame(ext: &str, bytes: &[u8]) -> Result<Vec<u8>> {
    ensure!(bytes.len() <= reader::MAX_BYTES as usize, "文件大于 24 MB");
    reader::winrt();
    let input = reader::stream(bytes)?;
    let page_image;
    let src = if ext == "pdf" {
        ensure!(bytes.starts_with(b"%PDF-"), "无法读取 PDF");
        let pdf = PdfDocument::LoadFromStreamAsync(&input)?.join()?;
        ensure!(pdf.PageCount()? > 0, "PDF 没有页面");
        let page = pdf.GetPage(0)?;
        let size = page.Size()?;
        ensure!(size.Height > 1. && size.Width > 1., "PDF 尺寸无效");
        let k = (1380. / size.Height.max(size.Width)).min(768. / size.Width);
        page_image = InMemoryRandomAccessStream::new()?;
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((size.Width * k).max(1.) as u32)?;
        options.SetDestinationHeight((size.Height * k).max(1.) as u32)?;
        page.RenderWithOptionsToStreamAsync(&page_image, &options)?
            .join()?;
        page.Close()?;
        page_image.Seek(0)?;
        &page_image
    } else {
        &input
    };
    let decoder = BitmapDecoder::CreateAsync(src)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    ensure!(
        w > 8 && h > 8 && u64::from(w) * u64::from(h) <= 45_000_000,
        "图片尺寸超过限制"
    );
    let scale = (768. / w as f64).min(1380. / h as f64).min(1.);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(((w as f64 * scale).round() as u32).max(1))?;
    transform.SetScaledHeight(((h as f64 * scale).round() as u32).max(1))?;
    let bitmap = decoder
        .GetSoftwareBitmapTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Ignore,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?;
    let (w, h) = (bitmap.PixelWidth()? as u32, bitmap.PixelHeight()? as u32);
    ensure!(w > 8 && h > 8 && w <= 1400 && h <= 1400, "图片尺寸无效");
    let rows = (h * 36 / 100).clamp(144, 400).min(h);
    let buf = Buffer::Create(w * h * 4)?;
    bitmap.CopyToBuffer(&buf)?;
    bitmap.Close()?;
    let mut bgra = vec![0; (w * rows * 4) as usize];
    DataReader::FromBuffer(&buf)?.ReadBytes(&mut bgra)?;
    let mut out = Vec::with_capacity(8 + (w * rows * 3) as usize);
    out.extend_from_slice(&w.to_le_bytes());
    out.extend_from_slice(&rows.to_le_bytes());
    for p in bgra.as_chunks::<4>().0 {
        out.extend_from_slice(&[p[2], p[1], p[0]])
    }
    Ok(out)
}
pub fn frame_worker(ext: &str) -> Result<()> {
    let mut bytes = vec![];
    io::stdin()
        .take(reader::MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    let pixels = frame(ext, &bytes)?;
    io::stdout().write_all(&pixels)?;
    Ok(())
}
pub fn read(dir: &Path, path: &Path, stamp: &Stamp, cancel: &AtomicBool) -> Result<Reading> {
    ensure!(
        eligible(path) && stamp.size <= reader::MAX_BYTES && !stamp.directory,
        "仅复核 24 MB 以内的 PDF 或图像"
    );
    let _pins = verify(dir, cancel)?;
    let mut input = Vec::with_capacity(stamp.size as usize);
    guard::stable_read(path, stamp)?
        .take(reader::MAX_BYTES)
        .read_to_end(&mut input)?;
    let ext = extension(path);
    let pixels = if cfg!(test) {
        frame(&ext, &input)?
    } else {
        let mut cmd = Command::new(std::env::current_exe()?);
        cmd.args(["--vision-frame", &ext]);
        reader::pipe(cmd, input, MAX_FRAME, 15, Some(cancel))?
    };
    let mut cmd = Command::new(dir.join(NAME));
    cmd.current_dir(dir)
        .env_clear()
        .env("OMP_NUM_THREADS", "4")
        .env("OMP_WAIT_POLICY", "PASSIVE");
    if let Some(win) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", &win)
            .env("WINDIR", &win)
            .env("PATH", PathBuf::from(&win).join("System32"));
    }
    let text = String::from_utf8(reader::pipe(cmd, pixels, 4096, 75, Some(cancel))?)?;
    let heading = text
        .lines()
        .map(|l| l.trim_matches(|c: char| c.is_whitespace() || "#*".contains(c) || c == '\u{60}'))
        .find(|t| crate::recognition::useful_title(t))
        .context("GLM-OCR 没有读到完整标题，原件未动")?;
    ensure!(
        guard::regular(path)? == *stamp,
        "复核期间文件发生变化，请重新预览"
    );
    Ok(Reading {
        text: heading.into(),
        source: "GLM-OCR · 首页上部 · 需确认".into(),
        tone: String::new(),
        uncertain: true,
    })
}
