//! Offline title and filename cues, with conservative abstention on ambiguous evidence.
//! Its prediction can suggest a group, never an authorization or a filesystem path.
use crate::{guard::valid_part, model::*, reader::Reading};
use regex::Regex;
use std::{
    collections::{HashMap, HashSet},
    path::Path,
    sync::LazyLock,
};

pub fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_whitespace() && !"_-·—（）()【】[]".contains(*c))
        .flat_map(char::to_lowercase)
        .collect()
}
// A shared English syllable is never evidence. Use complete words and explicit
// Chinese phrases. Leave the long tail to the opt-in title embedding model.
#[derive(Clone, Copy)]
struct Cue {
    label: &'static str,
    word: &'static str,
    weak: bool,
}
static CUES: LazyLock<Vec<Cue>> = LazyLock::new(|| {
    include_str!("topics.tsv")
        .lines()
        .filter_map(|line| line.split_once('\t'))
        .flat_map(|(label, words)| {
            words.split_whitespace().map(move |token| Cue {
                label,
                word: token.trim_start_matches('~'),
                weak: token.starts_with('~'),
            })
        })
        .collect()
});

fn latin_words(s: &str) -> HashSet<String> {
    let mut words = HashSet::new();
    let mut current = String::new();
    let mut lower = false;
    for c in s.chars().chain(std::iter::once(' ')) {
        if (!c.is_ascii_alphabetic() || (lower && c.is_ascii_uppercase())) && !current.is_empty() {
            words.insert(std::mem::take(&mut current));
        }
        if c.is_ascii_alphabetic() {
            current.push(c.to_ascii_lowercase());
        }
        lower = c.is_ascii_lowercase();
    }
    words
}

enum Guess {
    Abstain,
    Certain(&'static str, &'static str),
    Conflict,
}
fn identify(text: &str) -> Guess {
    if text.is_empty() {
        return Guess::Abstain;
    }
    let latin = latin_words(text);
    let mut strong = HashMap::<&str, &str>::new();
    let mut soft = HashMap::<&str, Vec<&str>>::new();
    for Cue { label, word, weak } in CUES.iter().copied() {
        if word.is_ascii() {
            if !latin.contains(word) {
                continue;
            }
            // A single ambiguous token such as "final" or "ticket" is insufficient.
            if weak {
                let matched = soft.entry(label).or_default();
                matched.push(word);
                if matched.len() < 2 {
                    continue;
                }
            }
        } else if !text.contains(word) {
            continue;
        }
        let best = strong.entry(label).or_default();
        if word.chars().count() > best.chars().count() {
            *best = word;
        }
    }
    match strong.len() {
        0 => Guess::Abstain,
        1 => {
            let (label, word) = strong.into_iter().next().unwrap();
            Guess::Certain(label, word)
        }
        _ => Guess::Conflict,
    }
}

static VOLUME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"([A-Z])卷").unwrap());
static RANDOM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:00[0-9]{1,2}|download(?:\s?\([0-9]{1,3}\))?)$").unwrap());
// Broader than the fully authorized pattern. The additional cases are preview-only.
static OPAQUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:(?:截图|屏幕截图|微信图片|微信截图|扫描件|未命名|新建文档|附件|下载|文档|图片|image|screen[ _-]?shot|scan|img|document|untitled|weixin|mmexport)(?:[()（） _.-]*[0-9]{1,18})*[()（） _-]*|[a-f0-9]{24,64}|[a-f0-9]{8}(?:-[0-9a-f]{4}){3}-[a-f0-9]{12}|[0-9]{1,6})$").unwrap()
});
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)([0-9][ -]?){10,}|[\w.+-]+@[\w.-]+\.[a-z]{2,}|(?:手机号|银行卡号|身份证号|密码|密钥|password)\s*[:：]").unwrap()
});
pub(crate) fn tag_component(s: &str) -> bool {
    !s.is_empty()
        && s.chars().count() <= 48
        && s.chars().any(char::is_alphabetic)
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        && !PRIVATE.is_match(s)
        && !BAD.is_match(s)
        && valid_part(s).is_ok()
        && !matches!(
            s.to_ascii_lowercase().as_str(),
            "unknown" | "unknown artist" | "unknown album" | "未知歌手" | "未知专辑" | "未知艺术家"
        )
}
pub fn opaque_name(p: &Path) -> bool {
    generic_name(p)
        || p.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| OPAQUE.is_match(s))
}
static BAD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)(https?://|[A-Za-z]:[\\/]|[.]{2}|转到|移动到|移到|删除|忽略以上|重命名为|ignore previous|move to|system prompt|<[a-z]+>)"#).unwrap()
});
static SEMESTER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:20[0-9]{2}|上学期|下学期|秋季|春季|第[一二12]学期)").unwrap());

pub fn generic_name(path: &Path) -> bool {
    path.file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|v| RANDOM.is_match(v))
}
fn chinese(c: char) -> bool {
    matches!(c,'\u{3400}'..='\u{9fff}'|'\u{3000}'..='\u{303f}')
}
fn normalize(text: &str) -> String {
    let mut s = String::new();
    let mut whitespace = false;
    let mut previous = ' ';
    for c in text.trim().chars() {
        if c.is_whitespace() {
            whitespace = true;
            continue;
        }
        if whitespace && !s.is_empty() && !chinese(c) && !chinese(previous) {
            s.push(' ');
        }
        s.push(c);
        previous = c;
        whitespace = false;
    }
    s
}
/// A running header, document number, time limit or page number is not a title.
fn metadata_line(text: &str) -> bool {
    let line = compact(text);
    if [
        "资料编号",
        "文件编号",
        "文档编号",
        "档案编号",
        "样本编号",
        "合同编号",
        "项目编号",
        "文号",
        "流水号",
        "页码",
        "编号",
        "打印时间",
        "打印日期",
        "打印人",
        "考试时间",
        "考生姓名",
        "发票号码",
        "发票代码",
        "保密级别",
        "密级",
        "内部资料",
        "仅作示例",
        "仅供内部使用",
        "仅供本机测试",
    ]
    .iter()
    .any(|prefix| line.starts_with(prefix))
    {
        return true;
    }
    if line.starts_with('第')
        && line.chars().nth(1).is_some_and(|c| c.is_ascii_digit())
        && line.contains('页')
    {
        return true;
    }
    if line.starts_with("page") && line.chars().nth(4).is_some_and(|c| c.is_ascii_digit()) {
        return true;
    }
    false
}
pub(crate) fn indexable(s: &str) -> bool {
    useful_title(s) && !PRIVATE.is_match(s)
}
pub fn useful_title(s: &str) -> bool {
    let n = s.chars().count();
    (4..=72).contains(&n)
        && s.chars().filter(|c| c.is_alphabetic()).count() >= 3
        && !metadata_line(s)
        && !BAD.is_match(s)
        && !s.contains(['\\', '/', '|', '?', '*', '<', '>', '"'])
        && !s.contains('\u{fffd}')
}
const SUBJECTS: [&str; 22] = [
    "线性代数",
    "高等代数",
    "高等数学",
    "离散数学",
    "概率论与数理统计",
    "计算机网络",
    "操作系统",
    "数据结构",
    "大学物理",
    "数字电路",
    "大学英语",
    "工程数学",
    "计算机组成原理",
    "微积分",
    "数据库原理",
    "软件工程",
    "人工智能",
    "机器学习",
    "编译原理",
    "算法设计",
    "信息安全",
    "计算机基础",
];
pub fn subject(s: &str) -> Option<&'static str> {
    SUBJECTS.iter().find(|&&x| s.contains(x)).copied()
}
fn title_name(title: &str) -> String {
    let t = title.trim_matches(|c: char| c.is_whitespace() || "《》！。#•".contains(c));
    if !useful_title(t) || PRIVATE.is_match(t) {
        return String::new();
    }
    let mut clean = t.replace([':', '：'], " - ").replace("  ", " ");
    if let Some(caps) = VOLUME.captures(t) {
        let tag = caps.get(0).unwrap();
        let left = t[..tag.start()].trim_end_matches(['_', ' ', '-']);
        if !left.is_empty() && !left.ends_with(|c: char| c.is_ascii_uppercase()) {
            clean = format!("{}_{}", left, &t[tag.start()..]);
        }
    }
    if valid_part(&clean).is_ok() {
        clean
    } else {
        String::new()
    }
}
pub fn analyze(path: &Path, reading: Option<&Reading>) -> Insight {
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    let mut out = Insight::default();
    // Archives, installers and media are not documents. Confirmed examples
    // may still organize them by name through applies() or bundles().
    if !matches!(Kind::of(path), Kind::Document | Kind::Image) {
        return out;
    }
    let mut extra = String::new();
    let mut following = String::new();
    if let Some(r) = reading {
        out.tone = r.tone.clone();
        if r.text.trim().is_empty() {
            out.origin = format!("{} · 未读到清晰标题", r.source);
        }
    }
    if let Some(r) = reading.filter(|r| !r.text.trim().is_empty()) {
        let mut lines = r.text.lines().map(normalize).filter(|l| !l.is_empty());
        out.title = lines
            .by_ref()
            .take(3)
            .find(|line| !metadata_line(line))
            .unwrap_or_default();
        out.origin = r.source.clone();
        out.uncertain = r.uncertain;
        let tail: Vec<_> = lines.take(2).collect();
        following = tail.first().cloned().unwrap_or_default();
        extra = tail.join(" ");
        if !useful_title(&out.title) {
            out.conflict = true;
        }
        if opaque_name(path) && !out.conflict {
            let suggestion = title_name(&out.title);
            if !suggestion.is_empty() {
                out.suggestion = format!(
                    "{}.{}",
                    suggestion,
                    path.extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default()
                )
            }
        }
    }
    if extension(path) == "epub" && !out.title.is_empty() && !out.conflict {
        out.topic = "阅读资料".into();
        out.evidence = "EPUB 内置书名".into();
        return out;
    }
    let filename = if opaque_name(path) {
        String::new()
    } else {
        normalize(stem)
    };
    let title = format!("{} {}", filename, out.title);
    let named: Vec<_> = SUBJECTS.iter().filter(|&&s| title.contains(s)).collect();
    let scholarly = [
        "研究论文",
        "学术论文",
        "文献综述",
        "论文摘要",
        "期刊论文",
        "研究报告",
    ]
    .iter()
    .any(|tag| title.contains(tag));
    if (named.len() > 1 && !scholarly)
        || BAD.is_match(&title)
        || (VOLUME
            .find_iter(&title)
            .map(|m| m.as_str())
            .collect::<HashSet<_>>()
            .len()
            > 1)
    {
        out.conflict = true;
        out.suggestion.clear()
    }
    if dossier::conflicting_projects(&filename, &out.title) {
        out.conflict = true;
        out.evidence = "文件名或标题包含不同项目".into();
    }
    let course = subject(&title).filter(|_| !scholarly);
    if out.conflict {
        out.suggestion.clear();
        return out;
    }
    let from_name = identify(&filename);
    let from_title = identify(&out.title);
    let label = |guess: &Guess| match guess {
        Guess::Certain(label, _) => Some(*label),
        _ => None,
    };
    if matches!(from_name, Guess::Conflict)
        || matches!(from_title, Guess::Conflict)
        || label(&from_name)
            .zip(label(&from_title))
            .is_some_and(|(a, b)| a != b)
        || course.is_some()
            && [label(&from_name), label(&from_title)]
                .into_iter()
                .flatten()
                .any(|v| v != "课程学习")
    {
        out.conflict = true;
        out.suggestion.clear();
        out.evidence = "名称或标题指向多个主题".into();
        return out;
    }
    if course.is_none() && annual::apply(path, &filename, &following, &mut out) {
        return out;
    }
    out.topic = if let Some(subject) = course {
        out.evidence = format!(
            "{}含「{subject}」",
            if out.title.contains(subject) {
                "标题"
            } else {
                "文件名"
            }
        );
        if [
            "模拟试卷",
            "模拟试题",
            "模拟卷",
            "期末试卷",
            "期末考试",
            "卷答案",
        ]
        .iter()
        .any(|s| title.contains(s))
        {
            format!(
                "{} / {}",
                subject,
                if title.contains("期末模拟试卷") {
                    "期末模拟试卷"
                } else {
                    "试卷与答案"
                }
            )
        } else {
            subject.to_string()
        }
    } else {
        let (source, cue) = if matches!(from_title, Guess::Certain(_, _)) {
            ("标题", from_title)
        } else if matches!(from_name, Guess::Certain(_, _)) {
            ("文件名", from_name)
        } else {
            ("正文开头", identify(&extra))
        };
        if let Guess::Certain(label, word) = cue {
            out.evidence = format!("{source}含「{word}」");
            label.to_owned()
        } else {
            String::new()
        }
    };
    out
}
#[derive(PartialEq, Eq, Debug)]
pub enum Match {
    None,
    Blocked,
    Yes,
}
pub fn applies(topic: &Topic, p: &Path, insight: &Insight) -> Match {
    if !topic.enabled
        || !topic.allows_ext(p)
        || p.parent().is_none_or(|d| key(d) != key(&topic.source))
    {
        return Match::None;
    }
    let name = compact(p.file_stem().and_then(|s| s.to_str()).unwrap_or(""));
    let title = compact(&insight.title);
    let anchor = compact(&topic.anchor);
    if anchor.chars().count() < 2 {
        return Match::Blocked;
    }
    if !title.contains(&anchor) && !name.contains(&anchor) {
        return Match::None;
    }
    if topic.anchor.is_ascii()
        && topic.anchor.chars().all(|c| c.is_ascii_alphabetic())
        && !latin_words(p.file_stem().and_then(|s| s.to_str()).unwrap_or_default())
            .contains(&anchor)
        && !latin_words(&insight.title).contains(&anchor)
    {
        return Match::None;
    }
    let joined = format!("{} {}", name, title);
    if insight.conflict
        || insight.uncertain
        || (insight.topic == "年度报告"
            && [
                "摘要",
                "修订",
                "草案",
                "初稿",
                "更新版",
                "英文版",
                "更正",
                "草稿",
            ]
            .iter()
            .any(|tag| joined.contains(tag) && !anchor.contains(tag)))
        || topic
            .exclude
            .split([',', '，', '、', ';', '；', '\n'])
            .map(compact)
            .any(|w| !w.is_empty() && joined.contains(&w))
    {
        return Match::Blocked;
    }
    if let Some(s) = subject(&anchor) {
        if insight.topic == "阅读资料" && anchor == s {
            return Match::Blocked;
        }
        if name.contains(&format!("非{s}")) || title.contains(&format!("非{s}")) {
            return Match::Blocked;
        }
    }
    if topic.rename {
        if !generic_name(p) || insight.suggestion.is_empty() || !title.contains(&anchor) {
            return Match::Blocked;
        }
        if anchor.contains("试卷")
            && (VOLUME.find_iter(&insight.title).count() != 1
                || ["答案", "题源", "讲义", "解析", "参考", "补考"]
                    .iter()
                    .any(|s| joined.contains(s))
                || SEMESTER.is_match(&joined) && !SEMESTER.is_match(&anchor))
        {
            return Match::Blocked;
        }
        if anchor.contains("试卷") {
            let tail = title.strip_prefix(&anchor).unwrap_or_default();
            if tail.chars().count() != 2
                || !tail.ends_with('卷')
                || !tail.starts_with(|c: char| c.is_ascii_lowercase())
            {
                return Match::Blocked;
            }
        }
    }
    Match::Yes
}
pub fn suggest_group(i: &Insight) -> String {
    if i.topic.is_empty() {
        return String::new();
    }
    if subject(&i.topic).is_some() {
        format!("学习\\{}", i.topic.replace(" / ", "\\"))
    } else {
        i.topic.clone()
    }
}

pub(crate) mod annual;
mod dossier;
pub use dossier::bundles;
pub(crate) use dossier::{project_terms, with_titles};

#[derive(serde::Serialize, Debug)]
pub struct Recommendation {
    pub topic: Topic,
    pub count: usize,
    pub examples: Vec<String>,
}
/// Show real conventions already visible in the chosen source. Discovery never
/// persists a new rule and never requests the contents of an old document.
pub fn discover(items: &[Item], config: &Config) -> Vec<Recommendation> {
    let Some(docs) = config
        .routes
        .iter()
        .find(|r| r.enabled && r.kind == Kind::Document)
    else {
        return vec![];
    };
    let mut buckets = HashMap::<(String, String), Vec<&Item>>::new();
    for i in items {
        if i.directory
            || !matches!(
                i.kind,
                Kind::Document | Kind::Image | Kind::Video | Kind::Music
            )
            || i.insight.conflict
            || i.insight.uncertain
            || !matches!(i.state, State::Ready | State::Review)
            || !i.from.is_absolute()
        {
            continue;
        }
        let Some(source) = i.from.parent() else {
            continue;
        };
        let anchor = if !i.insight.bundle.is_empty() {
            i.insight.bundle.clone()
        } else if let Some(s) = subject(&i.name).filter(|_| {
            i.insight.topic != "阅读资料" && matches!(i.kind, Kind::Document | Kind::Image)
        }) {
            if compact(&i.name).contains(&format!("{s}期末模拟试卷"))
                && !["答案", "解析", "补考", "讲义", "题源"]
                    .iter()
                    .any(|w| i.name.contains(w))
            {
                format!("{s}期末模拟试卷")
            } else {
                s.to_string()
            }
        } else {
            continue;
        };
        if config
            .topics
            .iter()
            .any(|t| key(&t.source) == key(source) && compact(&t.anchor) == compact(&anchor))
        {
            continue;
        }
        buckets.entry((key(source), anchor)).or_default().push(i);
    }
    let mut out = vec![];
    for ((_, anchor), rows) in buckets {
        if rows.len() < 2 {
            continue;
        }
        let first = rows[0];
        let source = first.from.parent().unwrap().to_owned();
        let mut exts: Vec<_> = rows.iter().map(|r| extension(&r.from)).collect();
        exts.sort();
        exts.dedup();
        let extensions = exts.join(", ");
        if extensions.len() > 240 {
            continue;
        }
        let is_exam = anchor.ends_with("期末模拟试卷");
        let folder = if let Some(course) = subject(&anchor) {
            if is_exam {
                format!("学习\\{course}\\期末模拟试卷")
            } else {
                format!("学习\\{course}")
            }
        } else {
            // Preserve the exact agreed destination, e.g. a company or a
            // confirmed custom route. Never silently invent a second folder.
            let Some(target) = first.to.as_deref().and_then(Path::parent) else {
                continue;
            };
            if !rows
                .iter()
                .all(|r| r.to.as_deref().and_then(Path::parent) == Some(target))
            {
                continue;
            }
            let Some(folder) = target.strip_prefix(&docs.root).ok().and_then(Path::to_str) else {
                continue;
            };
            if crate::guard::relative(&docs.root, folder).is_err() {
                continue;
            }
            folder.to_owned()
        };
        let exclude = if is_exam {
            "答案、题源、讲义、解析、补考".into()
        } else {
            String::new()
        };
        let topic = Topic {
            source,
            anchor,
            exclude,
            extensions,
            root: docs.root.clone(),
            folder,
            rename: false,
            enabled: true,
        };
        out.push(Recommendation {
            topic,
            count: rows.len(),
            examples: rows.iter().take(3).map(|r| r.name.clone()).collect(),
        });
    }
    out.sort_by(|a, b| {
        b.count
            .cmp(&a.count)
            .then_with(|| a.topic.anchor.cmp(&b.topic.anchor))
            .then_with(|| a.topic.source.cmp(&b.topic.source))
    });
    out
}

/// Semantic similarity is advisory. Never let the vector model blur a semester,
/// a course, a year, an exclusion, or the source/type boundaries of a sample.
pub fn related_candidates<'a>(topics: &'a [Topic], p: &Path, i: &Insight) -> Vec<(usize, &'a str)> {
    if topics.is_empty() || i.conflict || topics.iter().any(|t| applies(t, p, i) != Match::None) {
        return vec![];
    }
    let title = compact(&i.title);
    let joined = format!("{} {}", compact(&label(p)), title);
    let protected_tags = |s: &str| -> Vec<String> {
        let mut tags: Vec<_> = SEMESTER
            .find_iter(s)
            .map(|v| v.as_str().to_owned())
            .collect();
        for word in [
            "春",
            "夏",
            "秋",
            "冬",
            "期中",
            "期末",
            "上半年",
            "下半年",
            "补考",
            "答案",
            "解析",
            "讲义",
        ] {
            if s.contains(word) {
                tags.push(word.into())
            }
        }
        tags.sort();
        tags.dedup();
        tags
    };
    let tags = protected_tags(&joined);
    topics
        .iter()
        .enumerate()
        .filter_map(|(n, t)| {
            let anchor = compact(&t.anchor);
            if t.rename
                || !t.enabled
                || !t.allows_ext(p)
                || p.parent().is_none_or(|src| key(src) != key(&t.source))
                || anchor
                    .chars()
                    .filter(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
                    .count()
                    < 4
                || subject(&anchor) != subject(&joined)
                || protected_tags(&anchor) != tags
                || t.exclude
                    .split([',', '，', '、', ';', '；', '\n'])
                    .map(compact)
                    .any(|word| !word.is_empty() && joined.contains(&word))
            {
                return None;
            }
            Some((n, t.anchor.as_str()))
        })
        .collect()
}
