//! Small bounded parsers for the title, not the complete contents.
//! Every package lookup is a member read. We never extract a file, follow
//! document relationships outside the archive, evaluate formulas, or run TeX.
use super::*;
use quick_xml::events::{BytesRef, BytesStart};
use std::collections::HashMap;

type Package<'a> = zip::ZipArchive<Cursor<&'a [u8]>>;

fn part(zip: &mut Package<'_>, name: &str, limit: u64) -> Result<Vec<u8>> {
    let file = zip.by_name(name)?;
    ensure!(file.size() <= 8 * 1024 * 1024, "正文超出读取预算");
    let mut input = Vec::new();
    file.take(limit).read_to_end(&mut input)?;
    Ok(input)
}
fn literal(r: &BytesRef<'_>) -> Result<char> {
    if let Some(c) = r.resolve_char_ref()? {
        return Ok(c);
    }
    Ok(match r.as_ref() {
        b"amp" => '&',
        b"lt" => '<',
        b"gt" => '>',
        b"apos" => '\'',
        b"quot" => '"',
        _ => bail!("不支持自定义 XML 实体"),
    })
}
fn attr(e: &BytesStart<'_>, name: &[u8]) -> Result<String> {
    Ok(e.try_get_attribute(name)?
        .map(|v| v.unescape_value().map(|t| t.into_owned()))
        .transpose()?
        .unwrap_or_default())
}
fn epub(zip: &mut Package<'_>) -> Result<String> {
    let container = part(zip, "META-INF/container.xml", 64 * 1024)?;
    let mut xml = Reader::from_reader(container.as_slice());
    let path = loop {
        match xml.read_event()? {
            Event::Empty(e) | Event::Start(e) if e.local_name().as_ref() == b"rootfile" => {
                break attr(&e, b"full-path")?
            }
            Event::Eof | Event::DocType(_) => bail!("没有可用的书籍信息"),
            _ => {}
        }
    };
    ensure!(
        path.len() < 240
            && !path.contains([':', '\\', '\0', '?', '#', '%'])
            && path.split('/').all(|t| !matches!(t, "" | "." | ".."))
            && path.to_ascii_lowercase().ends_with(".opf"),
        "不读取外部或异常书籍路径"
    );
    let input = part(zip, &path, 256 * 1024)?;
    let mut xml = Reader::from_reader(input.as_slice());
    let (mut metadata, mut title) = (false, false);
    let mut text = String::new();
    loop {
        match xml.read_event()? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"metadata" => metadata = true,
                b"title" if metadata => title = true,
                _ => {}
            },
            Event::End(e) if title && e.local_name().as_ref() == b"title" => return Ok(text),
            Event::End(e) if e.local_name().as_ref() == b"metadata" => break,
            Event::Text(e) if title => text.push_str(&e.decode()?),
            Event::CData(e) if title => text.push_str(&e.decode()?),
            Event::GeneralRef(e) if title => text.push(literal(&e)?),
            Event::Eof | Event::DocType(_) => break,
            _ => {}
        }
    }
    bail!("没有找到明确的电子书标题")
}
fn sheet(zip: &mut Package<'_>) -> Result<String> {
    // sharedStrings.xml is a dictionary, not reading order. Read only the
    // first worksheet's string references. Skip formulas and numeric cells.
    let input = part(zip, "xl/worksheets/sheet1.xml", 256 * 1024)?;
    let mut xml = Reader::from_reader(input.as_slice());
    let mut cell = String::new();
    let mut value = String::new();
    let mut capture = false;
    let mut refs: Vec<std::result::Result<usize, String>> = Vec::new();
    loop {
        match xml.read_event()? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"c" => {
                    cell = attr(&e, b"t")?;
                    value.clear();
                    capture = false;
                }
                b"v" => capture = cell == "s",
                b"t" => capture = cell == "inlineStr",
                b"f" => {
                    capture = false;
                    cell.clear();
                }
                _ => {}
            },
            Event::End(e) => match e.local_name().as_ref() {
                b"v" | b"t" => capture = false,
                b"c" => {
                    if cell == "s" {
                        if let Ok(i) = value.trim().parse() {
                            refs.push(Ok(i));
                        }
                    } else if cell == "inlineStr" && !value.trim().is_empty() {
                        refs.push(Err(std::mem::take(&mut value)));
                    }
                    cell.clear();
                }
                _ => {}
            },
            Event::Text(e) if capture => value.push_str(&e.decode()?),
            Event::GeneralRef(e) if capture => value.push(literal(&e)?),
            Event::Eof => break,
            Event::DocType(_) => bail!("不支持文档类型声明"),
            _ => {}
        }
        if refs.len() >= 12 {
            break;
        }
    }
    let mut dictionary = HashMap::new();
    if refs.iter().any(Result::is_ok) {
        let input = part(zip, "xl/sharedStrings.xml", 512 * 1024)?;
        let mut xml = Reader::from_reader(input.as_slice());
        let mut index = 0;
        value.clear();
        capture = false;
        loop {
            match xml.read_event()? {
                Event::Start(e) if e.local_name().as_ref() == b"t" => capture = true,
                Event::End(e) if e.local_name().as_ref() == b"t" => capture = false,
                Event::Empty(e) if e.local_name().as_ref() == b"si" => {
                    dictionary.insert(index, String::new());
                    index += 1;
                }
                Event::End(e) if e.local_name().as_ref() == b"si" => {
                    if refs.iter().any(|r| r.as_ref().ok() == Some(&index)) {
                        dictionary.insert(index, std::mem::take(&mut value));
                    }
                    value.clear();
                    index += 1;
                }
                Event::Text(e) if capture => value.push_str(&e.decode()?),
                Event::GeneralRef(e) if capture => value.push(literal(&e)?),
                Event::Eof => break,
                Event::DocType(_) => bail!("不支持文档类型声明"),
                _ => {}
            }
        }
    }
    let mut out = String::new();
    for cell in refs {
        let t = match cell {
            Ok(i) => dictionary.get(&i).context("表格首行不在读取预算内")?,
            Err(ref t) => t,
        };
        out.push_str(t);
        out.push('\n');
        if out.len() > 2048 {
            break;
        }
    }
    Ok(out)
}

pub(super) fn office(data: &[u8], ext: &str) -> Result<Reading> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data))?;
    ensure!(zip.len() <= 4096, "文档包含过多部件");
    let (text, source) = match ext {
        "epub" => (epub(&mut zip)?, "电子书内置书名"),
        "xlsx" => (sheet(&mut zip)?, "首张工作表文字"),
        _ => {
            let path = match ext {
                "docx" => "word/document.xml",
                "pptx" => "ppt/slides/slide1.xml",
                _ => "content.xml",
            };
            let input = part(&mut zip, path, 512 * 1024)?;
            let mut xml = Reader::from_reader(input.as_slice());
            let mut inside = false;
            let mut text = String::new();
            let mut lines = 0;
            loop {
                match xml.read_event()? {
                    Event::Start(e) => {
                        if matches!(e.local_name().as_ref(), b"t" | b"h")
                            || (ext.starts_with("od") && e.local_name().as_ref() == b"p")
                        {
                            inside = true;
                        }
                    }
                    Event::Text(t) if inside => text.push_str(&t.decode()?),
                    Event::CData(t) if inside => text.push_str(&t.decode()?),
                    Event::GeneralRef(e) if inside => text.push(literal(&e)?),
                    Event::End(e) => match e.local_name().as_ref() {
                        b"t" => inside = false,
                        b"p" | b"h" => {
                            inside = false;
                            if !text.ends_with('\n') && !text.is_empty() {
                                text.push('\n');
                                lines += 1;
                            }
                        }
                        _ => {}
                    },
                    Event::DocType(_) => bail!("不解析文档类型声明"),
                    Event::Eof => break,
                    _ => {}
                }
                if text.len() > 3000 || lines >= 12 {
                    break;
                }
            }
            (text, "文档标题")
        }
    };
    Ok(Reading {
        text: bounded(&text),
        source: source.into(),
        ..Default::default()
    })
}

pub(super) fn text_head(ext: &str, raw: &str) -> Reading {
    let body = raw.trim_start_matches('\u{feff}').trim_start();
    let heading = |line: &str| crate::recognition::indexable(line);
    let mut title = None;
    let mut remaining = body;
    if ext == "md" {
        let mut lines = body.lines();
        if lines.next().is_some_and(|v| v.trim() == "---") {
            let mut count = 1;
            let mut done = false;
            for line in lines.take(80) {
                count += 1;
                if matches!(line.trim(), "---" | "...") {
                    done = true;
                    break;
                }
                if let Some(v) = line.strip_prefix("title:") {
                    let value = v.trim().trim_matches(['\'', '"']);
                    if heading(value) {
                        title = Some(value);
                    }
                }
            }
            if done {
                let offset = body
                    .split_inclusive('\n')
                    .take(count)
                    .map(str::len)
                    .sum::<usize>();
                remaining = &body[offset..];
            } else {
                title = None;
            }
        }
        if title.is_none() {
            title = remaining.lines().take(16).find_map(|l| {
                l.trim()
                    .strip_prefix("# ")
                    .map(str::trim)
                    .filter(|s| heading(s))
            });
        }
    } else if ext == "tex" {
        title = body
            .lines()
            .take(100)
            .filter_map(|l| {
                l.trim()
                    .strip_prefix(r"\title{")?
                    .split_once('}')
                    .map(|p| p.0.trim())
            })
            .find(|s| !s.contains(['\\', '{']) && heading(s));
    }
    if let Some(name) = title {
        return Reading {
            text: bounded(name),
            source: if ext == "md" {
                "Markdown 标题"
            } else {
                "TeX 标题"
            }
            .into(),
            ..Default::default()
        };
    }
    Reading {
        text: bounded(remaining),
        source: "正文首行".into(),
        ..Default::default()
    }
}
