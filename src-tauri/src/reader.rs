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
    Data::Pdf::{PdfDocument, PdfPage, PdfPageRenderOptions},
    Globalization::Language,
    Graphics::Imaging::{
        BitmapAlphaMode, BitmapDecoder, BitmapEncoder, BitmapPixelFormat, BitmapTransform,
        ColorManagementMode, ExifOrientationMode,
    },
    Media::Ocr::OcrEngine,
    Storage::Streams::{DataReader, DataWriter, InMemoryRandomAccessStream},
    Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED},
};
pub const MAX_BYTES: u64 = 24 * 1024 * 1024;
/// Read-only preview budgets. They are deliberately independent from OCR.
pub const PREVIEW_TEXT_LIMIT: usize = 32 * 1024;
pub const PREVIEW_MAX_SIDE: u32 = 1280;
pub const PREVIEW_MAX_PIXELS: u64 = 45_000_000;
pub const PREVIEW_OUTPUT_LIMIT: u64 = 16 * 1024 * 1024;
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(20);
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
    command: Command,
    input: Vec<u8>,
    limit: u64,
    secs: u64,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Vec<u8>> {
    pipe_with_timeout(
        command,
        input,
        limit,
        Duration::from_secs(secs),
        cancel,
        "本机识别已取消或超时，原件未动",
        "本机识别已取消或超时，原件未动",
        "本机识别未完成，请检查文件和模型包",
    )
}
#[allow(clippy::too_many_arguments)]
pub(crate) fn pipe_with_timeout(
    mut command: Command,
    input: Vec<u8>,
    limit: u64,
    timeout: Duration,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    cancelled: &str,
    timed_out: &str,
    failed: &str,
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
        let was_cancelled = cancel.is_some_and(|v| v.load(std::sync::atomic::Ordering::Acquire));
        if was_cancelled || start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            // Never block the request on a pipe reader after killing the
            // worker: a library descendant holding stdout open must not keep
            // the UI waiting past the time budget.
            drop(tx);
            drop(rx);
            bail!("{}", if was_cancelled { cancelled } else { timed_out });
        }
        std::thread::sleep(Duration::from_millis(30));
    };
    let write = tx.join().map_err(|_| anyhow!("图像传送中断"))?;
    let data = rx.join().map_err(|_| anyhow!("图像识别中断"))??;
    ensure!(
        status.success() && write.is_ok() && (1..=limit).contains(&(data.len() as u64)),
        "{failed}"
    );
    Ok(data)
}

/// Read-only preview payload. Images and PDF pages are base64 PNGs kept only in
/// memory; text is bounded to the beginning of the file. No path is returned.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    pub kind: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mime: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encoding: String,
    #[serde(default)]
    pub truncated: bool,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub pages: u32,
    #[serde(default)]
    pub limit: usize,
}
fn base64(data: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b1 = chunk[0];
        let b2 = *chunk.get(1).unwrap_or(&0);
        let b3 = *chunk.get(2).unwrap_or(&0);
        out.push(TABLE[(b1 >> 2) as usize] as char);
        out.push(TABLE[(((b1 & 3) << 4) | (b2 >> 4)) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(((b2 & 15) << 2) | (b3 >> 6)) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(b3 & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}
fn read_stream(stream: &InMemoryRandomAccessStream) -> Result<Vec<u8>> {
    stream.Seek(0)?;
    let size = stream.Size()? as usize;
    ensure!(
        size > 0 && size as u64 <= PREVIEW_OUTPUT_LIMIT,
        "预览图片超出输出预算"
    );
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size as u32)?.join()?;
    let mut bytes = vec![0_u8; size];
    reader.ReadBytes(&mut bytes)?;
    reader.Close()?;
    Ok(bytes)
}
fn encode_png(w: u32, h: u32, pixels: &[u8]) -> Result<Vec<u8>> {
    let out = InMemoryRandomAccessStream::new()?;
    let encoder = BitmapEncoder::CreateAsync(BitmapEncoder::PngEncoderId()?, &out)?.join()?;
    encoder.SetPixelData(
        BitmapPixelFormat::Bgra8,
        BitmapAlphaMode::Straight,
        w,
        h,
        96.0,
        96.0,
        pixels,
    )?;
    encoder.FlushAsync()?.join()?;
    read_stream(&out)
}
fn decode_text(data: &[u8], truncated: bool) -> (String, &'static str) {
    if let Some(rest) = data.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        let (text, _) = encoding_rs::UTF_8.decode_without_bom_handling(rest);
        return (text.into_owned(), "UTF-8");
    }
    if let Some(rest) = data.strip_prefix(&[0xFF, 0xFE]) {
        let rest = if truncated && rest.len() % 2 == 1 {
            &rest[..rest.len() - 1]
        } else {
            rest
        };
        let (text, _) = encoding_rs::UTF_16LE.decode_without_bom_handling(rest);
        return (text.into_owned(), "UTF-16LE");
    }
    if let Some(rest) = data.strip_prefix(&[0xFE, 0xFF]) {
        let rest = if truncated && rest.len() % 2 == 1 {
            &rest[..rest.len() - 1]
        } else {
            rest
        };
        let (text, _) = encoding_rs::UTF_16BE.decode_without_bom_handling(rest);
        return (text.into_owned(), "UTF-16BE");
    }
    match std::str::from_utf8(data) {
        Ok(text) => (text.to_owned(), "UTF-8"),
        Err(e) if truncated && e.error_len().is_none() && e.valid_up_to() > 0 => {
            // A multibyte character was cut at the 32 KiB boundary.
            let end = e.valid_up_to();
            (
                std::str::from_utf8(&data[..end])
                    .map(str::to_owned)
                    .unwrap_or_default(),
                "UTF-8",
            )
        }
        Err(_) => {
            let (mut text, _) = encoding_rs::GBK.decode_without_bom_handling(data);
            if truncated && text.ends_with('\u{FFFD}') {
                text.to_mut().pop();
            }
            (text.into_owned(), "GBK")
        }
    }
}
fn preview_text(data: &[u8], truncated: bool) -> Result<Preview> {
    let over = data.len() > PREVIEW_TEXT_LIMIT;
    let data = &data[..data.len().min(PREVIEW_TEXT_LIMIT)];
    let (raw, encoding) = decode_text(data, truncated || over);
    let text = raw.trim_start_matches('\u{feff}').to_owned();
    ensure!(!text.contains('\0'), "内容不像文本，未显示");
    Ok(Preview {
        kind: "text".into(),
        text,
        encoding: encoding.into(),
        truncated: truncated || over,
        limit: PREVIEW_TEXT_LIMIT,
        ..Default::default()
    })
}
fn preview_image(data: &[u8]) -> Result<Preview> {
    winrt();
    let input = stream(data)?;
    let decoder = BitmapDecoder::CreateAsync(&input)
        .map_err(|_| anyhow!("图片已损坏或格式不受支持，无法预览"))?
        .join()
        .map_err(|_| anyhow!("图片已损坏或格式不受支持，无法预览"))?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    ensure!(w > 0 && h > 0, "图片尺寸无效");
    ensure!(
        u64::from(w) * u64::from(h) <= PREVIEW_MAX_PIXELS,
        "图片超过像素预算（最多 4500 万像素），未解码"
    );
    let (ow, oh) = (
        decoder.OrientedPixelWidth()?,
        decoder.OrientedPixelHeight()?,
    );
    ensure!(
        ow > 0 && oh > 0 && u64::from(ow) * u64::from(oh) <= PREVIEW_MAX_PIXELS,
        "图片超过像素预算（最多 4500 万像素），未解码"
    );
    let scale = (PREVIEW_MAX_SIDE as f64 / ow.max(oh) as f64).min(1.0);
    let tw = ((ow as f64 * scale).round() as u32).clamp(1, PREVIEW_MAX_SIDE);
    let th = ((oh as f64 * scale).round() as u32).clamp(1, PREVIEW_MAX_SIDE);
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(tw)?;
    transform.SetScaledHeight(th)?;
    let pixels = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Straight,
            &transform,
            ExifOrientationMode::RespectExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )
        .map_err(|_| anyhow!("图片解码失败，文件可能已损坏"))?
        .join()
        .map_err(|_| anyhow!("图片解码失败，文件可能已损坏"))?
        .DetachPixelData()?;
    ensure!(
        pixels.len() == tw as usize * th as usize * 4,
        "图片解码结果不完整"
    );
    let png = encode_png(tw, th, &pixels)?;
    ensure!(
        png.len() as u64 <= PREVIEW_OUTPUT_LIMIT / 2,
        "预览图片超出输出预算"
    );
    // Report the pixels actually encoded in the PNG, not only the request.
    let (aw, ah) = png_dimensions(&png)?;
    ensure!(aw.max(ah) <= PREVIEW_MAX_SIDE, "预览图片超出 1280 像素预算");
    Ok(Preview {
        kind: "image".into(),
        mime: "image/png".into(),
        data: base64(&png),
        width: aw,
        height: ah,
        ..Default::default()
    })
}
fn png_dimensions(bytes: &[u8]) -> Result<(u32, u32)> {
    ensure!(
        bytes.len() >= 24
            && bytes[..8] == [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]
            && &bytes[12..16] == b"IHDR",
        "预览 PNG 图片头部无效"
    );
    let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
    let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
    ensure!(w > 0 && h > 0, "预览 PNG 图片尺寸无效");
    Ok((w, h))
}
fn encrypted_pdf(data: &[u8]) -> bool {
    // The trailer /Encrypt dictionary is stored in clear text in every
    // encrypted PDF. Only token-shaped matches count, not prose in streams.
    data.windows(8).enumerate().any(|(i, w)| {
        w == b"/Encrypt"
            && data
                .get(i + 8)
                .is_none_or(|c| c.is_ascii_whitespace() || b"<>[]()/".contains(c))
    })
}
fn render_pdf_page(page: &PdfPage, width: u32, height: u32) -> Result<Vec<u8>> {
    let out = InMemoryRandomAccessStream::new()?;
    let options = PdfPageRenderOptions::new()?;
    options.SetDestinationWidth(width.max(1))?;
    options.SetDestinationHeight(height.max(1))?;
    options.SetBitmapEncoderId(BitmapEncoder::PngEncoderId()?)?;
    page.RenderWithOptionsToStreamAsync(&out, &options)
        .map_err(|_| anyhow!("PDF 首页渲染失败，文件可能已损坏"))?
        .join()
        .map_err(|_| anyhow!("PDF 首页渲染失败，文件可能已损坏"))?;
    read_stream(&out)
}
/// Render the first page as PNG and return the pixels actually present in the
/// encoded PNG. `dpi_scale` is 1.0 in production; tests use it to simulate a
/// renderer that scales requested DIPs by the system display scaling (150%).
pub(crate) fn preview_pdf_with_scale(data: &[u8], dpi_scale: f64) -> Result<Preview> {
    winrt();
    ensure!(data.starts_with(b"%PDF-"), "文件内容与 PDF 扩展名不符");
    ensure!(!encrypted_pdf(data), "PDF 已加密，无法预览");
    let input = stream(data)?;
    let doc = PdfDocument::LoadFromStreamAsync(&input)
        .map_err(|_| anyhow!("PDF 已损坏或无法读取，无法预览"))?
        .join()
        .map_err(|_| anyhow!("PDF 已加密、损坏或无法读取，无法预览"))?;
    let pages = doc.PageCount().unwrap_or(0);
    ensure!(pages > 0, "PDF 没有可显示的页面");
    let page = doc
        .GetPage(0)
        .map_err(|_| anyhow!("PDF 首页无法读取，文件可能已损坏"))?;
    let size = page.Size()?;
    ensure!(
        size.Width.is_finite() && size.Height.is_finite() && size.Width > 1.0 && size.Height > 1.0,
        "PDF 首页尺寸无效"
    );
    ensure!(
        size.Width <= 20_000.0 && size.Height <= 20_000.0,
        "PDF 首页尺寸超出预览范围"
    );
    let (sw, sh) = (f64::from(size.Width), f64::from(size.Height));
    let scale = (PREVIEW_MAX_SIDE as f64 / sw.max(sh)).min(1.0);
    let target_w = ((sw * scale).round() as u32).clamp(1, PREVIEW_MAX_SIDE);
    let target_h = ((sh * scale).round() as u32).clamp(1, PREVIEW_MAX_SIDE);
    let mut req_w = target_w;
    let mut req_h = target_h;
    let mut rendered = None;
    for attempt in 0..6 {
        // Production passes the requested size directly; the debug/test scale
        // emulates a DPI-virtualised renderer producing req * dpi_scale pixels.
        let ask_w = ((req_w as f64) * dpi_scale).round().max(1.0) as u32;
        let ask_h = ((req_h as f64) * dpi_scale).round().max(1.0) as u32;
        let png = render_pdf_page(&page, ask_w, ask_h)?;
        let (aw, ah) = png_dimensions(&png)?;
        rendered = Some((png, aw, ah));
        // Never oscillate over a one-pixel rounding difference at high DPI;
        // the encoded PNG pixels are authoritative and returned below.
        if aw.max(ah) <= PREVIEW_MAX_SIDE
            && aw.abs_diff(target_w) <= 1
            && ah.abs_diff(target_h) <= 1
        {
            break;
        }
        // Convert the observed pixels back into the next requested DIP size.
        let fx = aw as f64 / req_w as f64;
        let fy = ah as f64 / req_h as f64;
        let mut next_w = (target_w as f64 / fx).round().max(1.0) as u32;
        let mut next_h = (target_h as f64 / fy).round().max(1.0) as u32;
        let projected = (next_w as f64 * fx).max(next_h as f64 * fy);
        if projected > PREVIEW_MAX_SIDE as f64 {
            let k = PREVIEW_MAX_SIDE as f64 / projected;
            next_w = ((next_w as f64 * k).floor() as u32).max(1);
            next_h = ((next_h as f64 * k).floor() as u32).max(1);
        }
        if attempt > 0 && (next_w, next_h) == (req_w, req_h) {
            break;
        }
        req_w = next_w;
        req_h = next_h;
    }
    page.Close()?;
    let (png, aw, ah) = rendered.context("PDF 首页未能生成预览图片")?;
    ensure!(
        aw.max(ah) <= PREVIEW_MAX_SIDE,
        "PDF 首页预览超出 1280 像素预算"
    );
    ensure!(
        png.len() as u64 <= PREVIEW_OUTPUT_LIMIT / 2,
        "PDF 预览图片超出输出预算"
    );
    Ok(Preview {
        kind: "pdf".into(),
        mime: "image/png".into(),
        data: base64(&png),
        width: aw,
        height: ah,
        pages,
        ..Default::default()
    })
}
fn preview_pdf(data: &[u8]) -> Result<Preview> {
    preview_pdf_with_scale(data, 1.0)
}
pub fn preview_decode(ext: &str, data: &[u8], truncated: bool) -> Result<Preview> {
    ensure!(data.len() as u64 <= MAX_BYTES, "超过预览读取预算");
    match ext {
        "txt" => preview_text(data, truncated),
        "jpg" | "jpeg" | "png" => preview_image(data),
        "pdf" => preview_pdf(data),
        _ => bail!("暂不支持预览此格式 · 仅支持 JPG、PNG、TXT 和 PDF 首页"),
    }
}
pub fn preview_worker(ext: &str, truncated: bool) -> Result<()> {
    let mut bytes = Vec::new();
    io::stdin().take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("SIFT_TEST_PREVIEW_DELAY_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0 && bytes.windows(17).any(|w| w == b"SIFT-SLOW-PREVIEW"))
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("SIFT_TEST_PREVIEW_HANG_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0 && bytes.windows(17).any(|w| w == b"SIFT-HANG-PREVIEW"))
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("SIFT_TEST_PREVIEW_CANCEL_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0 && bytes.windows(19).any(|w| w == b"SIFT-CANCEL-PREVIEW"))
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
    #[cfg(debug_assertions)]
    if let Some(ms) = std::env::var("SIFT_TEST_PREVIEW_THROTTLE_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0 && bytes.windows(21).any(|w| w == b"SIFT-THROTTLE-PREVIEW"))
    {
        std::thread::sleep(Duration::from_millis(ms));
    }
    let result = preview_decode(ext, &bytes, truncated).map_err(|e| format!("{e:#}"));
    io::stdout().write_all(&serde_json::to_vec(&result)?)?;
    Ok(())
}
fn preview_timeout(input: &[u8]) -> Duration {
    #[cfg(debug_assertions)]
    if input.windows(17).any(|w| w == b"SIFT-HANG-PREVIEW") {
        if let Some(ms) = std::env::var("SIFT_TEST_PREVIEW_TIMEOUT_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|ms| *ms > 0)
        {
            return Duration::from_millis(ms);
        }
    }
    let _ = input;
    PREVIEW_TIMEOUT
}
/// Validate a planned file under its recorded stamp and render a bounded
/// preview in a disposable reader process. The file is opened read-only with
/// no write sharing, so the original cannot change while it is being read.
pub fn preview(
    p: &std::path::Path,
    s: &Stamp,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<Preview> {
    let ext = extension(p);
    ensure!(
        matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "txt" | "pdf"),
        "暂不支持预览此格式 · 仅支持 JPG、PNG、TXT 和 PDF 首页"
    );
    if ext != "txt" {
        ensure!(s.size <= MAX_BYTES, "文件超过 24 MiB 预览上限，未读取原件");
    }
    ensure!(s.size > 0 && !s.directory, "空文件或文件夹没有可预览的内容");
    let cancelled = || cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Acquire));
    ensure!(!cancelled(), "预览已取消（已关闭、切换或撤权），原件未动");
    let handle = guard::stable_read(p, s)
        .map_err(|e| anyhow!("文件正在写入、被占用或身份已变化，未读取原件 · {e}"))?;
    let truncated = ext == "txt" && s.size > PREVIEW_TEXT_LIMIT as u64;
    let budget = if ext == "txt" {
        PREVIEW_TEXT_LIMIT as u64
    } else {
        MAX_BYTES
    };
    let mut input = Vec::new();
    handle.take(budget).read_to_end(&mut input)?;
    ensure!(
        input.len() as u64 == s.size.min(budget),
        "读取内容不完整，原件可能已变化"
    );
    if cfg!(test) {
        return preview_decode(&ext, &input, truncated);
    }
    ensure!(!cancelled(), "预览已取消（已关闭、切换或撤权），原件未动");
    let timeout = preview_timeout(&input);
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.args(["--local-preview", &ext, if truncated { "1" } else { "0" }]);
    let message = format!(
        "预览读取超时（超过 {:.1} 秒），原件未动，结果已丢弃",
        timeout.as_secs_f64()
    );
    let bytes = pipe_with_timeout(
        cmd,
        input,
        PREVIEW_OUTPUT_LIMIT,
        timeout,
        cancel,
        "预览已取消（已关闭、切换或撤权），原件未动，结果已丢弃",
        &message,
        "本机预览未完成，原件未动",
    )?;
    let result: Result<Preview, String> =
        serde_json::from_slice(&bytes).context("本机预览未能返回结果，原件未动")?;
    result.map_err(|e| anyhow!(e))
}

#[test]
fn disagreeing_readers_never_confirm_a_heading() {
    let a = "线性代数期末模拟试卷 D 卷";
    assert!(reconcile(a, Some(("线性代数期末模拟试卷E卷".into(), 0.99)), "扫描件").uncertain);
    assert!(reconcile("", Some((a.into(), 0.99)), "扫描件").uncertain);
    assert!(reconcile(a, Some((a.into(), 0.6)), "扫描件").uncertain);
    assert!(!reconcile(a, Some(("线性代数期末模拟试卷D卷".into(), 0.94)), "扫描件").uncertain);
}
