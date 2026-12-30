//! Conservative Chinese annual-report headings. We never infer a year from
//! the file timestamp and do not shorten company names or discard editions.
use super::*;

static ISSUER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[\p{Han}a-zA-Z0-9（）()·]{2,36}(?:公司|集团|科技|证券|银行|股份|汽车|基金|控股|大学|研究院|中心|保险|能源|医院|传媒|电子|实业|通信|网络)$").unwrap()
});
static REPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?P<company>[\p{Han}a-zA-Z0-9（）()·]{0,42}?)[_ -]?(?P<year>(?:19|20)[0-9]{2})年?[_ -]?(?:年度报告|年报)[_ -]?(?:[（(]?(?P<edition>摘要|修订版|修订稿|更新版|已修订|更正后|更正版|修订后|草案|草稿|初稿|全文|中英文版|英文版|中文版)[）)]?)?$").unwrap()
});

#[derive(Debug, PartialEq)]
struct Head {
    company: String,
    year: String,
    edition: String,
}
fn issuer(s: &str) -> bool {
    ISSUER.is_match(s)
        && !PRIVATE.is_match(s)
        && !BAD.is_match(s)
        && valid_part(s).is_ok()
        && !s.contains("年度报告")
        && !s.contains("年报")
}

fn parse(s: &str) -> Option<Head> {
    let caps = REPORT.captures(s.trim_matches(['《', '》', ' ', '#']))?;
    let name = &caps["company"];
    if !name.is_empty() && !issuer(name) {
        return None;
    }
    Some(Head {
        company: name.to_string(),
        year: caps["year"].to_string(),
        edition: caps
            .name("edition")
            .map(|m| m.as_str())
            .unwrap_or("")
            .to_owned(),
    })
}

pub(super) fn apply(path: &Path, name: &str, next: &str, out: &mut Insight) -> bool {
    let title = &out.title;
    if ![name, title, next]
        .into_iter()
        .any(|part| part.contains("年度报告") || part.contains("年报"))
    {
        return false;
    }
    let named = parse(name);
    let mut body = parse(title);
    let second = parse(next);
    let mut disputed = false;
    if let Some(front) = &mut body {
        if front.company.is_empty() && issuer(next) {
            front.company = next.to_string();
        }
        if let Some(other) = second {
            disputed = other != *front;
        }
    } else if issuer(title) {
        if let Some(mut report) = second {
            if !report.company.is_empty() && report.company != *title {
                disputed = true;
            }
            report.company = title.clone();
            body = Some(report);
        }
    }
    if let (Some(a), Some(b)) = (&named, &body) {
        disputed |= a.year != b.year
            || a.edition != b.edition
            || (!a.company.is_empty() && !b.company.is_empty() && a.company != b.company);
    }
    if disputed {
        out.conflict = true;
        out.suggestion.clear();
        out.evidence = "报告的主体、年份或版本不一致".into();
        return true;
    }
    let Some(h) = body.as_ref().or(named.as_ref()) else {
        return false;
    };
    let source = if body.is_some() {
        "标题"
    } else {
        "文件名"
    };
    out.topic = "年度报告".into();
    out.evidence = format!("{source}含 {} 年度报告{}", h.year, h.edition);
    if !h.company.is_empty() {
        out.bundle = h.company.clone();
        out.evidence.push_str(&format!(" · {}", h.company));
        if body.is_some() {
            let tag = if h.edition.is_empty() {
                String::new()
            } else {
                format!("_{}", h.edition)
            };
            let stem = format!("{}_{}_年度报告{tag}", h.company, h.year);
            let suggestion = format!(
                "{stem}.{}",
                path.extension()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default()
            );
            if opaque_name(path) && valid_part(&suggestion).is_ok() {
                out.suggestion = suggestion;
            }
            // This canonical heading is also used to check *all* exclusion
            // words. A second-line edition must not get lost during matching.
            out.title = stem;
        }
    }
    true
}

fn format_stem(company: &str, year: &str, edition: &str, style: ReportStyle) -> String {
    let base = match style {
        ReportStyle::Short => format!("{year} 年报"),
        ReportStyle::Year => format!("{year}_{company}_年度报告"),
        _ => format!("{company}_{year}_年度报告"),
    };
    if edition.is_empty() {
        base
    } else {
        format!("{base}_{edition}")
    }
}

pub(crate) fn infer_style(path: &Path, company: &str) -> Option<ReportStyle> {
    static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:19|20)[0-9]{2}").unwrap());
    let name = path.file_stem()?.to_str()?;
    let year = YEAR.find(name)?.as_str();
    [ReportStyle::Short, ReportStyle::Year, ReportStyle::Company]
        .into_iter()
        .find(|&style| format_stem(company, year, "", style) == name)
}

pub(crate) fn style_name(i: &mut Insight, style: ReportStyle) {
    let Some(h) = parse(&i.title) else {
        return;
    };
    if h.company.is_empty() || i.bundle != h.company {
        return;
    }
    if let Some((_, ext)) = i.suggestion.rsplit_once('.') {
        let file = format!(
            "{}.{ext}",
            format_stem(&h.company, &h.year, &h.edition, style)
        );
        if valid_part(&file).is_ok() {
            i.suggestion = file;
        }
    }
}
