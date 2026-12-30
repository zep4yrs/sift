//! Source-local candidate discovery. A project is evidence for a preview,
//! never an authorization, and no directory is walked to find one.
use super::*;
use crate::guard;

static COPY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\s*[(（][0-9]{1,4}[)）])+$").unwrap());
static GENERIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)^(?:download|untitled|image|screen|wechat|document|export|weixin|attachment|temp|photo|video|",
        r"未命名|新建|屏幕截图|截图|微信|图片|文档|资料文档|办公文档|扫描|附件|导出|下载|副本|临时|",
        r"会议记录|项目资料|客户资料|参考资料|学习资料|课程资料|手机照片|相机|录屏|文件|其他|",
        r"最终版|正式版|修订版|修订稿|打印版|签字页|签章版|高清版|清晰版|原文件|未分类|编辑版|",
        r"年度报告|季度报告|半年度报告|工作总结|工作计划|工作汇报|会议材料|会议通知|会议资料|",
        r"合同附件|合同草案|电子版|压缩版|原始数据|数据表|汇总表|情况说明|工作表|",
        r"第[0-9一二三四五六七八九十百千]+[期章册卷讲部分]|[0-9]{4}年|",
        r"(?:annual|monthly|quarterly|overview|original|summary|version|signed|edited|update|",
        r"revised|revision|draft|notes|budget|appendix|presentation|proposal|archive|",
        r"copy|contracts|project|projects|letter|template|attachment|backup|preview|sample|",
        r"release|output|master|readme|final|report|reports|outline|page|table|",
        r"invoice|data|photo|slides|manual|minutes|analysis|revisions|review|agenda|cover|drafts)[0-9]*$)"
    )).unwrap()
});

fn named_project(s: &str) -> bool {
    [
        "计划",
        "项目",
        "工程",
        "行动",
        "专项",
        "工作室",
        "科技",
        "集团",
        "公司",
        "课题",
        "基金",
    ]
    .iter()
    .any(|tag| s.ends_with(tag) && s.len() > tag.len())
}

pub(super) fn conflicting_projects(filename: &str, title: &str) -> bool {
    let mut found = None;
    for text in [filename, title] {
        if !text.contains("计划") && !text.contains("项目") {
            continue;
        }
        for token in text.split([
            '_', '-', '—', '·', '｜', ' ', '【', '】', '（', '）', '：', '与', '和', '、', '/',
        ]) {
            // Count explicit project phrases only, never generic words like 项目总结.
            let end = token.find("计划").or_else(|| token.find("项目"));
            let Some(stop) = end.filter(|&n| n > 0) else {
                continue;
            };
            let project = &token[..stop + "计划".len()];
            if !credible(project) {
                continue;
            }
            if found.is_some_and(|v| v != project) {
                return true;
            }
            found = Some(project);
        }
    }
    false
}

fn credible(part: &str) -> bool {
    let mut han = 0;
    let mut ascii = 0;
    for c in part.chars() {
        han += usize::from(matches!(c, '\u{3400}'..='\u{9fff}'));
        ascii += usize::from(c.is_ascii_alphabetic());
    }
    if (han < 3 && ascii < 5)
        || part.chars().count() > 42
        || GENERIC.is_match(part)
        || BAD.is_match(part)
        || PRIVATE.is_match(part)
        || valid_part(part).is_err()
        || subject(part).is_some()
        || metadata_line(part)
        || guard::project_marker(part)
        || matches!(
            part,
            "项目计划"
                | "商业计划"
                | "个人计划"
                | "复习计划"
                | "学习计划"
                | "项目总结"
                | "工作报告"
        )
        || !matches!(identify(part), Guess::Abstain)
    {
        return false;
    }
    !CUES.iter().any(|cue| cue.word.eq_ignore_ascii_case(part))
}

fn pieces<'a>(text: &'a str, cache: &mut HashMap<String, bool>) -> Vec<&'a str> {
    if BAD.is_match(text) || PRIVATE.is_match(text) {
        return vec![];
    }
    let parts: Vec<_> = text
        .split([
            '_', '-', '—', '·', '｜', ' ', '【', '】', '《', '》', '[', ']', '：', ':', '（', '）',
            '(', ')',
        ])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    let mut out = vec![];
    for part in &parts {
        if parts.len() == 1 && !named_project(part) {
            continue;
        }
        if *cache
            .entry(part.to_string())
            .or_insert_with(|| credible(part))
        {
            out.push(*part);
        }
    }
    out
}

pub(crate) fn project_terms(path: &Path, info: &Insight) -> Vec<String> {
    let mut cache = HashMap::new();
    let mut tokens = Vec::new();
    if !opaque_name(path) {
        tokens.extend(pieces(
            path.file_stem()
                .and_then(|p| p.to_str())
                .unwrap_or_default(),
            &mut cache,
        ));
    }
    if !info.title.is_empty() && useful_title(&info.title) {
        tokens.extend(pieces(&info.title, &mut cache));
    }
    if tokens.iter().any(|s| named_project(s)) {
        tokens.retain(|s| named_project(s));
    }
    let mut terms: Vec<_> = tokens.into_iter().map(compact).collect();
    terms.sort();
    terms.dedup();
    if terms.len() > 1 {
        return vec![];
    }
    terms
}

#[derive(Default)]
struct Bucket {
    display: String,
    first: String,
    distinct: bool,
    doc: bool,
    members: Vec<usize>,
}

/// A single pass to build the index, then a pass over memberships. A large
/// project must not disappear because another file arrived. Generic suffixes
/// shared by two projects must not bridge them.
pub fn bundles<'a>(files: impl Iterator<Item = &'a Path>) -> HashMap<String, String> {
    with_titles(files.map(|path| (path, None)))
}

pub(crate) fn with_titles<'a>(
    files: impl Iterator<Item = (&'a Path, Option<&'a Insight>)>,
) -> HashMap<String, String> {
    let mut cache = HashMap::new();
    let mut buckets = HashMap::<(String, String), Bucket>::new();
    let mut paths = Vec::new();
    for (file, info) in files {
        let kind = Kind::of(file);
        if !matches!(
            kind,
            Kind::Document | Kind::Image | Kind::Music | Kind::Video
        ) || guard::dangerous_file(file)
            || guard::is_temp(&label(file))
            || info.is_some_and(|i| i.conflict || i.uncertain)
        {
            continue;
        }
        let Some(parent) = file.parent() else {
            continue;
        };
        let Some(stem) = file.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let clean = COPY.replace(stem, "");
        let stem = if opaque_name(file) {
            ""
        } else {
            clean.trim_end()
        };
        let title = info.map(|i| i.title.as_str()).unwrap_or_default();
        let mut parts = pieces(stem, &mut cache);
        if !title.is_empty() && useful_title(title) {
            parts.extend(pieces(title, &mut cache));
        }
        if parts.is_empty() {
            continue;
        }
        let projects: HashSet<_> = parts
            .iter()
            .filter(|v| named_project(v))
            .map(|p| compact(p))
            .collect();
        if projects.len() > 1 {
            continue;
        }
        if !projects.is_empty() {
            parts.retain(|p| named_project(p));
        }
        let signature = format!(
            "{}:{}",
            compact(if stem.is_empty() { title } else { stem }),
            extension(file)
        );
        let mut added = HashSet::new();
        let idx = paths.len();
        paths.push(key(file));
        for part in parts {
            let token = compact(part);
            if !added.insert(token.clone()) {
                continue;
            }
            let bucket = buckets.entry((key(parent), token)).or_default();
            if bucket.display.is_empty() || part < bucket.display.as_str() {
                bucket.display = part.to_string();
            }
            if bucket.first.is_empty() {
                bucket.first = signature.clone();
            }
            bucket.distinct |= bucket.first != signature;
            bucket.doc |= kind == Kind::Document;
            bucket.members.push(idx);
        }
    }
    let mut selected = vec![None; paths.len()];
    let mut disputed = vec![false; paths.len()];
    for bucket in buckets.values().filter(|b| b.doc && b.distinct) {
        for &idx in &bucket.members {
            disputed[idx] |= selected[idx].replace(&bucket.display).is_some();
        }
    }
    let mut result = HashMap::new();
    for bucket in buckets.values().filter(|b| b.doc && b.distinct) {
        let members = || bucket.members.iter().copied().filter(|&i| !disputed[i]);
        if members().take(2).count() < 2
            || !members().any(|i| Kind::of(Path::new(&paths[i])) == Kind::Document)
        {
            continue;
        }
        for i in members() {
            result.insert(paths[i].clone(), bucket.display.clone());
        }
    }
    result
}
