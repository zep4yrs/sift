//! Read only a bounded prefix of a media file with explicit permission.
//! No decoding, network metadata, location, thumbnails, or wall-clock fallback.
use crate::{guard, model::*, reader, recognition};
use anyhow::{bail, Result};
use std::{io::Read, path::Path, sync::atomic::AtomicBool};

pub(crate) enum Evidence {
    Heading(reader::Reading),
    Tags(Insight),
}
pub(crate) fn supports(path: &Path, allowed: bool) -> bool {
    reader::supported(path) || allowed && matches!(extension(path).as_str(), "mp3" | "flac")
}
pub(crate) fn read(
    path: &Path,
    stamp: &Stamp,
    allowed: bool,
    cancel: &AtomicBool,
) -> Result<Evidence> {
    let ext = extension(path);
    if allowed && matches!(ext.as_str(), "mp3" | "flac" | "jpeg" | "jpg") {
        let mut data = Vec::new();
        guard::stable_read(path, stamp)?
            .take(512 * 1024)
            .read_to_end(&mut data)?;
        if let Some(i) = describe(path, &ext, &data) {
            return Ok(Evidence::Tags(i));
        }
        if matches!(ext.as_str(), "mp3" | "flac") {
            bail!("没有明确的曲名与艺人标签");
        }
    }
    reader::read_cancellable(path, stamp, Some(cancel)).map(Evidence::Heading)
}
#[derive(Default)]
struct Track {
    title: String,
    artist: String,
    album: String,
}
fn slice<'a>(input: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (v, rest) = input.split_at_checked(n)?;
    *input = rest;
    Some(v)
}
fn le32(input: &mut &[u8]) -> Option<usize> {
    Some(u32::from_le_bytes(slice(input, 4)?.try_into().ok()?) as usize)
}
fn synchsafe(s: &[u8]) -> Option<usize> {
    if s.len() != 4 || s.iter().any(|&b| b > 127) {
        return None;
    }
    Some(s.iter().fold(0usize, |v, b| (v << 7) | usize::from(*b)))
}
fn id3_string(frame: &[u8]) -> Option<String> {
    let (&encoding, s) = frame.split_first()?;
    if s.len() > 512 {
        return None;
    }
    let value = match encoding {
        0 => s.iter().map(|b| char::from(*b)).collect::<String>(),
        1 | 2 => {
            let le = encoding == 1 && s.starts_with(&[255, 254]);
            let raw = if encoding == 1 {
                if !le && !s.starts_with(&[254, 255]) {
                    return None;
                }
                s.get(2..)?
            } else {
                s
            };
            if !raw.len().is_multiple_of(2) {
                return None;
            }
            let chars: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|b| {
                    if le {
                        u16::from_le_bytes([b[0], b[1]])
                    } else {
                        u16::from_be_bytes([b[0], b[1]])
                    }
                })
                .collect();
            String::from_utf16(&chars).ok()?
        }
        3 => std::str::from_utf8(s).ok()?.to_string(),
        _ => return None,
    };
    let trimmed = value.trim_end_matches('\0').trim();
    if trimmed.contains('\0') {
        return None;
    }
    Some(trimmed.to_owned())
}
fn assign(track: &mut Track, id: &str, value: String) -> Option<()> {
    let slot = match id {
        "TIT2" | "TITLE" => &mut track.title,
        "TPE1" | "ARTIST" => &mut track.artist,
        "TALB" | "ALBUM" => &mut track.album,
        _ => return Some(()),
    };
    if !slot.is_empty() && *slot != value {
        return None;
    }
    *slot = value;
    Some(())
}
fn mp3(data: &[u8]) -> Option<Track> {
    let mut data = data.strip_prefix(b"ID3")?;
    let header = slice(&mut data, 7)?;
    let version = header[0];
    if !matches!(version, 3 | 4) || header[2] != 0 {
        return None;
    }
    let mut frames = slice(&mut data, synchsafe(&header[3..])?)?;
    let mut track = Track::default();
    for _ in 0..128 {
        if frames.len() < 10 || frames[0] == 0 {
            break;
        }
        let frame = slice(&mut frames, 10)?;
        let id = std::str::from_utf8(&frame[..4]).ok()?;
        let n = if version == 4 {
            synchsafe(&frame[4..8])?
        } else {
            u32::from_be_bytes(frame[4..8].try_into().ok()?) as usize
        };
        let value = slice(&mut frames, n)?;
        if matches!(id, "TIT2" | "TPE1" | "TALB") && frame[9] == 0 {
            assign(&mut track, id, id3_string(value)?)?;
        }
    }
    Some(track)
}
fn flac(data: &[u8]) -> Option<Track> {
    let mut data = data.strip_prefix(b"fLaC")?;
    for _ in 0..48 {
        let header = slice(&mut data, 4)?;
        let n = u32::from_be_bytes([0, header[1], header[2], header[3]]) as usize;
        let mut block = slice(&mut data, n)?;
        if header[0] & 127 == 4 {
            let length = le32(&mut block)?;
            slice(&mut block, length)?;
            let count = le32(&mut block)?;
            if count > 512 {
                return None;
            }
            let mut track = Track::default();
            for _ in 0..count {
                let len = le32(&mut block)?;
                let value = slice(&mut block, len)?;
                if len > 512 {
                    continue;
                }
                if let Some((id, v)) = std::str::from_utf8(value).ok()?.split_once('=') {
                    assign(&mut track, &id.to_ascii_uppercase(), v.trim().to_owned())?;
                }
            }
            return Some(track);
        }
        if header[0] & 128 != 0 {
            break;
        }
    }
    None
}
fn captured(tiff: &[u8]) -> Option<(String, String, String)> {
    let le = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16at = |b: &[u8]| -> Option<u16> {
        let a = b.get(..2)?.try_into().ok()?;
        Some(if le {
            u16::from_le_bytes(a)
        } else {
            u16::from_be_bytes(a)
        })
    };
    let u32at = |b: &[u8]| -> Option<usize> {
        let a = b.get(..4)?.try_into().ok()?;
        Some(
            (if le {
                u32::from_le_bytes(a)
            } else {
                u32::from_be_bytes(a)
            }) as usize,
        )
    };
    let field = |offset: usize, tag: u16, expected_type: u16, count: usize| -> Option<usize> {
        let dir = tiff.get(offset..)?;
        let n = usize::from(u16at(dir)?);
        if n > 512 {
            return None;
        }
        for entry in dir.get(2..)?.as_chunks::<12>().0.iter().take(n) {
            if u16at(entry)? == tag
                && u16at(&entry[2..])? == expected_type
                && u32at(&entry[4..])? == count
            {
                return u32at(&entry[8..]);
            }
        }
        None
    };
    // IFD0 -> ExifIFD -> DateTimeOriginal. Intentionally ignore GPSInfo and DateTime.
    let exif = field(u32at(tiff.get(4..)?)?, 0x8769, 4, 1)?;
    let at = field(exif, 0x9003, 2, 20)?;
    let date = tiff.get(at..)?.get(..20)?;
    if date[19] != 0 || [4, 7, 13, 16].iter().any(|&i| date[i] != b':') || date[10] != b' ' {
        return None;
    }
    let read = |start: usize, end: usize| -> Option<usize> {
        let part = date.get(start..end)?;
        if !part.iter().all(u8::is_ascii_digit) {
            return None;
        }
        std::str::from_utf8(part).ok()?.parse().ok()
    };
    let (y, m, d, h, min, s) = (
        read(0, 4)?,
        read(5, 7)?,
        read(8, 10)?,
        read(11, 13)?,
        read(14, 16)?,
        read(17, 19)?,
    );
    let leap = y.is_multiple_of(4) && (!y.is_multiple_of(100) || y.is_multiple_of(400));
    let days = [
        0,
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1900..=2100).contains(&y)
        || !(1..=12).contains(&m)
        || d < 1
        || d > days[m]
        || h > 23
        || min > 59
        || s > 59
    {
        return None;
    }
    Some((
        format!("{y:04}-{m:02}-{d:02}_{h:02}-{min:02}-{s:02}"),
        format!("{y:04} 年 {m:02} 月"),
        format!(r"拍摄照片\{y:04}\{m:02}"),
    ))
}
fn photo(data: &[u8]) -> Option<(String, String, String)> {
    let mut data = data.strip_prefix(&[0xff, 0xd8])?;
    for _ in 0..64 {
        let header = slice(&mut data, 4)?;
        if header[0] != 255 || matches!(header[1], 0xda | 0xd9) {
            break;
        }
        let len = u16::from_be_bytes([header[2], header[3]]) as usize;
        let payload = slice(&mut data, len.checked_sub(2)?)?;
        if header[1] == 0xe1 {
            if let Some(tiff) = payload.strip_prefix(b"Exif\0\0") {
                return captured(tiff);
            }
        }
    }
    None
}
fn describe(p: &Path, ext: &str, data: &[u8]) -> Option<Insight> {
    let (title, topic, folder, origin) = if matches!(ext, "jpg" | "jpeg") {
        let (title, group, folder) = photo(data)?;
        (title, group, folder, "相机拍摄时间 · EXIF")
    } else {
        let track = if ext == "mp3" {
            mp3(data)?
        } else {
            flac(data)?
        };
        if !recognition::tag_component(&track.artist) || !recognition::tag_component(&track.title) {
            return None;
        }
        let title = format!("{} - {}", track.artist, track.title);
        let (group, folder) = if recognition::tag_component(&track.album) {
            (
                format!("{} · {}", track.artist, track.album),
                format!(r"专辑\{}\{}", track.artist, track.album),
            )
        } else {
            (track.artist.clone(), format!(r"艺人\{}", track.artist))
        };
        (
            title,
            group,
            folder,
            if ext == "mp3" {
                "MP3 歌曲标签"
            } else {
                "FLAC 歌曲标签"
            },
        )
    };
    let file = format!("{title}.{}", p.extension()?.to_str()?);
    let suggestion = if recognition::opaque_name(p) && guard::valid_part(&file).is_ok() {
        file
    } else {
        String::new()
    };
    Some(Insight {
        title,
        suggestion,
        topic,
        media_folder: folder,
        evidence: origin.into(),
        origin: origin.into(),
        ..Default::default()
    })
}
