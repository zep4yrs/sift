//! The app sends only bounded bytes to a disposable local reader process, never a path.
//! No shell, macro engine, external references, or Internet requests are used.
use crate::guard;
use crate::model::*;
use anyhow::{anyhow, bail, ensure, Context, Result};
use quick_xml::{events::Event, Reader};
use serde::{Deserialize, Serialize};
use std::{
    io::{self, Cursor, Read, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use windows::{
    core::HSTRING,
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Globalization::Language,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat, BitmapTransform, ColorManagementMode,
        ExifOrientationMode,
    },
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
};
pub const MAX_BYTES: u64 = 24 * 1024 * 1024;
#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Reading {
    pub text: String,
    pub source: String,
    #[serde(default)]
    pub uncertain: bool,
    #[serde(default)]
    pub tone: String,
}
fn bounded(text: &str) -> String {
    text.lines()
        .map(|s| {
            s.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '#' || c == '*')
        })
        .filter(|s| s.chars().count() > 1)
        .take(10)
        .map(|s| {
            s.chars()
                .filter(|c| !c.is_control())
                .take(120)
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .chars()
        .take(420)
        .collect()
}
pub(crate) fn winrt() {
    thread_local! {static INIT:()=unsafe{let _=RoInitialize(RO_INIT_MULTITHREADED);};}
    INIT.with(|_| {});
}
pub fn languages() -> Vec<String> {
    winrt();
    let mut names = Vec::new();
    if let Ok(list) = OcrEngine::AvailableRecognizerLanguages() {
        for i in 0..list.Size().unwrap_or(0) {
            if let Ok(name) = list.GetAt(i).and_then(|lang| lang.LanguageTag()) {
                names.push(name.to_string())
            }
        }
    }
    names
}
pub(crate) fn stream(data: &[u8]) -> Result<InMemoryRandomAccessStream> {
    let input = InMemoryRandomAccessStream::new()?;
    let writer = DataWriter::CreateDataWriter(&input.GetOutputStreamAt(0)?)?;
    writer.WriteBytes(data)?;
    writer.StoreAsync()?.join()?;
    writer.DetachStream()?;
    input.Seek(0)?;
    Ok(input)
}
fn reconcile(system: &str, learned: Option<(String, f32)>, source: &str) -> Reading {
    let system = bounded(system);
    let mut uncertain = false;
    let (text, why) = if let Some((heading, score)) = learned {
        let key = crate::recognition::compact(&heading);
        let agrees = system
            .lines()
            .take(4)
            .any(|l| crate::recognition::compact(l) == key);
        uncertain = !agrees || score < 0.88;
        let reason = if system.is_empty() {
            "PP-OCRv6 · 未交叉确认"
        } else if !agrees {
            "PP-OCRv6 与 Windows 读到的标题不同"
        } else if uncertain {
            "双引擎结果相同，清晰度不足"
        } else {
            "PP-OCRv6 与 Windows 识别一致"
        };
        let mut text = heading;
        for line in system
            .lines()
            .filter(|l| crate::recognition::compact(l) != key)
            .take(4)
        {
            text.push('\n');
            text.push_str(line);
        }
        (bounded(&text), reason)
    } else if cfg!(feature = "paddle") {
        uncertain = true;
        (system, "Windows OCR · 未交叉确认")
    } else {
        (system, "Windows OCR")
    };
    Reading {
        text,
        source: format!("{source} · {why}"),
        tone: String::new(),
        uncertain,
    }
}
/// Estimate a coarse palette from a tiny thumbnail. Ignore grayscale paper
/// and ink if there is a substantial, consistent accent. No pixels are stored.
fn cover_tone(decoder: &BitmapDecoder) -> Result<String> {
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(48)?;
    transform.SetScaledHeight(48)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .join()?
        .DetachPixelData()?;
    let mut bins = [0usize; 12];
    let mut n = 0usize;
    for pixel in pixels.as_chunks::<4>().0 {
        if pixel[3] < 96 {
            continue;
        }
        n += 1;
        let [r, g, b] = [pixel[2] as f32, pixel[1] as f32, pixel[0] as f32];
        let hi = r.max(g).max(b);
        let lo = r.min(g).min(b);
        let d = hi - lo;
        let bucket = if hi < 43.0 {
            9
        } else if d < 26.0 || d / hi < 0.19 {
            if lo > 221.0 {
                10
            } else {
                11
            }
        } else {
            let hue = 60.0
                * (if hi == r {
                    (g - b) / d
                } else if hi == g {
                    2.0 + (b - r) / d
                } else {
                    4.0 + (r - g) / d
                })
                .rem_euclid(6.0);
            match hue as usize {
                12..=43 if hi < 164.0 => 8,
                15..=43 => 1,
                44..=68 => 2,
                69..=159 => 3,
                160..=191 => 4,
                192..=254 => 5,
                255..=299 => 6,
                300..=344 => 7,
                _ => 0,
            }
        };
        bins[bucket] += 1;
    }
    let best = |range: std::ops::Range<usize>| range.max_by_key(|&i| bins[i]).unwrap();
    let color = best(0..9);
    let neutral = best(9..12);
    let index = if bins[color] * 12 >= n {
        color
    } else {
        neutral
    };
    let label = if n < 100 || bins[index] * 12 < n {
        ""
    } else {
        [
            "红色", "橙色", "黄色", "绿色", "青色", "蓝色", "紫色", "粉色", "棕色", "黑色", "白色",
            "灰色",
        ][index]
    };
    Ok(label.to_string())
}

fn ocr_bitmap(
    input: &InMemoryRandomAccessStream,
    engine: Option<&OcrEngine>,
    source: &str,
) -> Result<Reading> {
    input.Seek(0)?;
    let decoder = BitmapDecoder::CreateAsync(input)?.join()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    ensure!(
        w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 45_000_000,
        "图片超过像素预算"
    );
    let transform = BitmapTransform::new()?;
    let scale = (2050.0 / w.max(h) as f64).min(1.0);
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
    let mut system = String::new();
    if let Some(lines) =
        engine.and_then(|e| e.RecognizeAsync(&bitmap).ok()?.join().ok()?.Lines().ok())
    {
        for i in 0..lines.Size()?.min(16) {
            system.push_str(&lines.GetAt(i)?.Text()?.to_string());
            system.push('\n');
        }
    }
    #[cfg(feature = "paddle")]
    let learned = crate::paddle::recognize(&bitmap)
        .ok()
        .flatten()
        .map(|v| (v.text, v.confidence));
    #[cfg(not(feature = "paddle"))]
    let learned = None;
    bitmap.Close()?;
    let mut result = reconcile(&system, learned, source);
    result.tone = cover_tone(&decoder).unwrap_or_default();
    Ok(result)
}
fn ocr(data: &[u8], pdf: bool) -> Result<Reading> {
    winrt();
    let engine = Language::CreateLanguage(&HSTRING::from("zh-Hans-CN"))
        .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
        .or_else(|_| OcrEngine::TryCreateFromUserProfileLanguages())
        .ok();
    ensure!(
        engine.is_some() || cfg!(feature = "paddle"),
        "本机 OCR 语言包不可用"
    );
    let input = stream(data)?;
    if !pdf {
        return ocr_bitmap(&input, engine.as_ref(), "图片");
    }
    ensure!(data.starts_with(b"%PDF-"), "文件内容与 PDF 扩展名不符");
    let doc = PdfDocument::LoadFromStreamAsync(&input)?.join()?;
    let mut cover = String::new();
    for i in 0..doc.PageCount()?.min(3) {
        let page = doc.GetPage(i)?;
        let size = page.Size()?;
        ensure!(size.Height > 1.0 && size.Width > 1.0, "PDF 页面无效");
        let scale = (1960.0 / size.Height.max(size.Width)).min(3.0);
        let out = InMemoryRandomAccessStream::new()?;
        let options = PdfPageRenderOptions::new()?;
        options.SetDestinationWidth((size.Width * scale).max(1.0) as u32)?;
        options.SetDestinationHeight((size.Height * scale).max(1.0) as u32)?;
        page.RenderWithOptionsToStreamAsync(&out, &options)?
            .join()?;
        page.Close()?;
        let mut r = ocr_bitmap(&out, engine.as_ref(), &format!("PDF 第 {} 页", i + 1))?;
        if i == 0 {
            cover = r.tone.clone();
        } else {
            r.tone.clone_from(&cover);
        }
        if r.text.chars().filter(|c| c.is_alphabetic()).count() >= 3 {
            return Ok(r);
        }
    }
    if !cover.is_empty() {
        return Ok(Reading {
            tone: cover,
            source: "PDF 封面 · 无清晰文字".into(),
            uncertain: true,
            ..Default::default()
        });
    }
    bail!("未读到清晰的标题")
}
#[path = "reader_structured.rs"]
mod structured;
pub fn decode(ext: &str, data: &[u8]) -> Result<Reading> {
    ensure!(data.len() <= MAX_BYTES as usize, "超过本地读取预算");
    let r = match ext {
        "txt" | "csv" | "md" | "tex" => {
            let text = if data.starts_with(&[0xff, 0xfe]) {
                encoding_rs::UTF_16LE.decode(data).0.into_owned()
            } else if data.starts_with(&[0xfe, 0xff]) {
                encoding_rs::UTF_16BE.decode(data).0.into_owned()
            } else if let Ok(t) = std::str::from_utf8(data) {
                t.to_string()
            } else {
                encoding_rs::GBK.decode(data).0.into_owned()
            };
            ensure!(!text.contains('\0'), "内容不像文本");
            structured::text_head(ext, &text)
        }
        "docx" | "pptx" | "xlsx" | "odt" | "ods" | "odp" | "epub" => structured::office(data, ext)?,
        "pdf" => ocr(data, true)?,
        "jpg" | "jpeg" | "png" | "webp" | "bmp" | "tif" | "tiff" | "heic" => ocr(data, false)?,
        _ => bail!("此格式只使用文件名"),
    };
    ensure!(
        !r.text.trim().is_empty() || !r.tone.is_empty(),
        "未提取到可用文字"
    );
    Ok(r)
}
pub fn worker(ext: &str) -> Result<()> {
    let mut bytes = Vec::new();
    io::stdin().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    let result = decode(ext, &bytes).map_err(|e| e.to_string());
    io::stdout().write_all(&serde_json::to_vec(&result)?)?;
    Ok(())
}
pub fn supported(p: &std::path::Path) -> bool {
    matches!(
        extension(p).as_str(),
        "txt"
            | "md"
            | "csv"
            | "tex"
            | "epub"
            | "docx"
            | "xlsx"
            | "pptx"
            | "odt"
            | "ods"
            | "odp"
            | "pdf"
            | "jpeg"
            | "jpg"
            | "png"
            | "tiff"
            | "tif"
            | "webp"
            | "bmp"
            | "heic"
    )
}
pub fn read(p: &std::path::Path, s: &Stamp) -> Result<Reading> {
    read_cancellable(p, s, None)
}
pub(crate) fn read_cancellable(
    p: &std::path::Path,
    s: &Stamp,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Reading> {
    let ext = extension(p);
    let text = matches!(ext.as_str(), "txt" | "md" | "csv" | "tex");
    ensure!(s.size <= MAX_BYTES || text, "大于 24 MB，仅参考文件名");
    ensure!(supported(p), "暂不支持此格式的内容识别");
    let handle = guard::stable_read(p, s)?;
    let mut input = Vec::new();
    handle
        .take(if text { 32768 } else { MAX_BYTES })
        .read_to_end(&mut input)?;
    if text || cfg!(test) {
        return decode(&ext, &input);
    }
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["--local-reader", &ext]);
    let bytes = pipe(cmd, input, 16384, 14, cancel)?;
    let result: Result<Reading, String> =
        serde_json::from_slice(&bytes).context("本地识别未能完成")?;
    result.map_err(|e| anyhow!(e))
}
pub(crate) fn pipe(
    mut command: Command,
    input: Vec<u8>,
    limit: u64,
    secs: u64,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>> {
    let mut child = command
        .creation_flags(0x08000000)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("本机识别组件无法启动")?;
    let mut writer = child.stdin.take().context("无法发送图像")?;
    let output = child.stdout.take().context("无法读取结果")?;
    let tx = std::thread::spawn(move || writer.write_all(&input));
    let rx = std::thread::spawn(move || {
        let mut data = vec![];
        output.take(limit + 1).read_to_end(&mut data).map(|_| data)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if cancel.is_some_and(|v| v.load(std::sync::atomic::Ordering::Acquire))
            || start.elapsed() > Duration::from_secs(secs)
        {
            let _ = child.kill();
            let _ = child.wait();
            let _ = tx.join();
            let _ = rx.join();
            bail!("本机识别已取消或超时，原件未动");
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let write = tx.join().map_err(|_| anyhow!("图像传送中断"))?;
    let data = rx.join().map_err(|_| anyhow!("图像识别中断"))??;
    ensure!(
        status.success() && write.is_ok() && (1..=limit).contains(&(data.len() as u64)),
        "本机识别未完成，请检查文件和模型包"
    );
    Ok(data)
}

#[test]
fn disagreeing_readers_never_confirm_a_heading() {
    let a = "线性代数期末模拟试卷 D 卷";
    assert!(reconcile(a, Some(("线性代数期末模拟试卷E卷".into(), 0.99)), "扫描件").uncertain);
    assert!(reconcile("", Some((a.into(), 0.99)), "扫描件").uncertain);
    assert!(reconcile(a, Some((a.into(), 0.6)), "扫描件").uncertain);
    assert!(!reconcile(a, Some(("线性代数期末模拟试卷D卷".into(), 0.94)), "扫描件").uncertain);
}
