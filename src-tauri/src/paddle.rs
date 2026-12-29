//! PP-OCRv6 Tiny detector + recognizer for horizontal printed headings. Only
//! bounded crops go through CTC, and recognized strings have no file authority.
use crate::ml::Cpu;
use anyhow::{ensure, Context, Result};
use std::sync::LazyLock;
use windows::{
    Graphics::Imaging::SoftwareBitmap,
    Storage::Streams::{Buffer, DataReader},
};

const CLASSES: usize = 6906;
static CHARS: LazyLock<Vec<&str>> =
    LazyLock::new(|| include_str!("../models/ppocr-keys.txt").lines().collect());

#[derive(Debug, Clone)]
pub struct Heading {
    pub text: String,
    pub confidence: f32,
}
#[derive(Clone, Copy, Debug)]
struct Rect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}
struct Image {
    pixels: Vec<u8>,
    w: usize,
    h: usize,
}
impl Image {
    fn pixels(bitmap: &SoftwareBitmap) -> Result<Self> {
        let (w, h) = (
            bitmap.PixelWidth()? as usize,
            bitmap.PixelHeight()? as usize,
        );
        ensure!(
            (12..=2050).contains(&w) && (12..=2050).contains(&h),
            "图片尺寸不适合识别"
        );
        let n = w * h * 4;
        let buf = Buffer::Create(n as u32)?;
        bitmap.CopyToBuffer(&buf)?;
        ensure!(buf.Length()? as usize == n, "图片解码失败");
        let mut pixels = vec![0; n];
        DataReader::FromBuffer(&buf)?.ReadBytes(&mut pixels)?;
        Ok(Self { pixels, w, h })
    }
    // Bilinear sampling from BGRA, keeping Paddle's BGR channel order.
    fn tensor(&self, src: Rect, w: usize, h: usize, stride: usize, det: bool) -> Vec<f32> {
        let mut out = vec![0.; 3 * stride * h];
        let axis = |i: usize, len: usize, target: usize, offset: usize| {
            let d =
                ((i as f32 + 0.5) * len as f32 / target as f32 - 0.5).clamp(0., (len - 1) as f32);
            let k = d as usize;
            (k + offset, (k + 1).min(len - 1) + offset, d - k as f32)
        };
        let cols = (0..w).map(|i| axis(i, src.w, w, src.x)).collect::<Vec<_>>();
        for y in 0..h {
            let (y0, y1, fy) = axis(y, src.h, h, src.y);
            for (x, &(x0, x1, fx)) in cols.iter().enumerate() {
                for c in 0..3 {
                    let p = |j, i| self.pixels[(j * self.w + i) * 4 + c] as f32;
                    let a = p(y0, x0) * (1. - fx) + p(y0, x1) * fx;
                    let b = p(y1, x0) * (1. - fx) + p(y1, x1) * fx;
                    let s = a * (1. - fy) + b * fy;
                    out[c * stride * h + y * stride + x] = if det {
                        (s / 255. - [0.485, 0.456, 0.406][c]) / [0.229, 0.224, 0.225][c]
                    } else {
                        s / 127.5 - 1.
                    };
                }
            }
        }
        out
    }
}

fn regions(mut map: Vec<f32>, w: usize, h: usize) -> Vec<Rect> {
    let mut result = vec![];
    let mut stack = Vec::new();
    for seed in 0..w * h {
        if map[seed] < 0.2 || !map[seed].is_finite() {
            continue;
        }
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        let mut count = 0;
        let mut value = 0.;
        stack.push(seed);
        while let Some(i) = stack.pop() {
            if map[i] < 0.2 || !map[i].is_finite() {
                continue;
            }
            let x = i % w;
            let y = i / w;
            count += 1;
            value += map[i];
            map[i] = 0.;
            x0 = x0.min(x);
            x1 = x1.max(x);
            y0 = y0.min(y);
            y1 = y1.max(y);
            for row in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                    let j = row * w + col;
                    if map[j] >= 0.2 {
                        stack.push(j)
                    }
                }
            }
        }
        let a = x1 - x0 + 1;
        let b = y1 - y0 + 1;
        if count >= 12
            && value / count as f32 >= 0.4
            && a >= 8
            && b >= 3
            && a >= b * 2
            && b <= h / 4
            && y0 < h * 3 / 4
        {
            result.push(Rect {
                x: x0,
                y: y0,
                w: a,
                h: b,
            });
        }
    }
    // Favour a large headline above body copy. Penalize long body lines and
    // bottom-of-page boilerplate. The input is capped at 960 px on the long side.
    result.sort_by_key(|r| {
        let area_bonus = r.w.min(r.h * 16) as i32;
        (r.y as i32 * 2 - r.h as i32 * 14 - area_bonus / 5, r.y, r.x)
    });
    result.truncate(4);
    result
}
fn decode(raw: &[f32]) -> Result<Heading> {
    ensure!(
        CHARS.len() == CLASSES && !raw.is_empty() && raw.len().is_multiple_of(CLASSES),
        "字典与模型不匹配"
    );
    let mut text = String::new();
    let mut total = 0.;
    let mut count = 0;
    let mut prev = 0;
    for row in raw.as_chunks::<CLASSES>().0 {
        let mut best = 0;
        for j in 1..CLASSES {
            if row[j] > row[best] {
                best = j;
            }
        }
        if best > 0 && best != prev {
            text.push_str(CHARS[best]);
            total += row[best];
            count += 1;
        }
        prev = best;
    }
    Ok(Heading {
        text: text.trim().to_string(),
        confidence: total / count.max(1) as f32,
    })
}
pub fn recognize(bitmap: &SoftwareBitmap) -> Result<Option<Heading>> {
    let im = Image::pixels(bitmap)?;
    let scale = (960. / im.w.max(im.h) as f32).min(1.5);
    let dim = |d: usize| ((d as f32 * scale / 32.).round() as usize).clamp(1, 30) * 32;
    let (w, h) = (dim(im.w), dim(im.h));
    let det =
        Cpu::load(include_bytes!("../models/ppocr-det.onnx")).context("文字检测模型加载失败")?;
    let input = im.tensor(
        Rect {
            x: 0,
            y: 0,
            w: im.w,
            h: im.h,
        },
        w,
        h,
        w,
        true,
    );
    let map = det.vision(&input, w, h)?;
    drop(det);
    drop(input);
    ensure!(map.len() == w * h, "检测模型输出异常");
    let boxes = regions(map, w, h);
    if boxes.is_empty() {
        return Ok(None);
    }
    let rec =
        Cpu::load(include_bytes!("../models/ppocr-rec.onnx")).context("标题识别模型加载失败")?;
    for b in boxes {
        let dx = (b.h * 65 + 50) / 100;
        let dy = (b.h * 55 + 50) / 100;
        let x = b.x.saturating_sub(dx) * im.w / w;
        let y = b.y.saturating_sub(dy) * im.h / h;
        let x1 = (((b.x + b.w + dx) * im.w + w / 2) / w).min(im.w);
        let y1 = (((b.y + b.h + dy) * im.h + h / 2) / h).min(im.h);
        if x1 <= x || y1 <= y {
            continue;
        }
        let rect = Rect {
            x,
            y,
            w: x1 - x,
            h: y1 - y,
        };
        let width = ((rect.w * 48 + rect.h / 2) / rect.h).clamp(16, 960);
        let stride = width.max(320).next_multiple_of(8);
        let input = im.tensor(rect, width, 48, stride, false);
        let result = decode(&rec.vision(&input, stride, 48)?)?;
        if result.confidence >= 0.82 && crate::recognition::useful_title(&result.text) {
            return Ok(Some(result));
        }
    }
    Ok(None)
}

#[cfg(test)]
#[test]
fn reads_printed_headings_without_system_languages() {
    use windows::Graphics::Imaging::{BitmapAlphaMode, BitmapDecoder, BitmapPixelFormat};
    crate::reader::winrt();
    for (bytes, expected) in [
        (
            include_bytes!("../fixtures/advanced.png").as_slice(),
            "高等代数期末模拟试卷E卷",
        ),
        (
            include_bytes!("../fixtures/linear.png").as_slice(),
            "线性代数期末模拟试卷D卷",
        ),
    ] {
        let start = std::time::Instant::now();
        let input = crate::reader::stream(bytes).unwrap();
        let decoder = BitmapDecoder::CreateAsync(&input).unwrap().join().unwrap();
        let bitmap = decoder
            .GetSoftwareBitmapConvertedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Ignore)
            .unwrap()
            .join()
            .unwrap();
        let title = recognize(&bitmap).unwrap().expect("标题");
        eprintln!("PP-OCRv6 {:?} {:?}", title, start.elapsed());
        assert_eq!(title.text.replace(' ', ""), expected);
        assert!(title.confidence > 0.87);
    }
}
