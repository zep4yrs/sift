//! Optional offline embedding model. This is an advisory classifier only.
//! A match cannot create a permission or execute a rename.
#[cfg(feature = "semantic")]
mod local {
    use crate::ml::Cpu;
    use anyhow::{ensure, Result};
    use std::{collections::HashMap, sync::LazyLock};
    use windows::{core::HSTRING, AI::MachineLearning::TensorInt64Bit};
    static WORDS: LazyLock<HashMap<&'static str, i64>> = LazyLock::new(|| {
        include_str!("../models/vocab.txt")
            .lines()
            .enumerate()
            .map(|(i, w)| (w, i as i64))
            .collect()
    });
    const N: usize = 512;
    const VECTORS: &[u8] = include_bytes!("../models/centroids.f32");
    static REFERENCES: LazyLock<Vec<(&'static str, Vec<f32>)>> = LazyLock::new(|| {
        let names = include_str!("../models/references.tsv")
            .lines()
            .flat_map(|l| {
                let mut p = l.split('\t');
                let name = p.next().unwrap_or("");
                p.map(move |_| name)
            });
        names
            .zip(VECTORS.as_chunks::<{ 4 * N }>().0)
            .map(|(n, buf)| {
                (
                    n,
                    buf.as_chunks::<4>()
                        .0
                        .iter()
                        .copied()
                        .map(f32::from_le_bytes)
                        .collect(),
                )
            })
            .collect()
    });
    fn split_word(s: &str, tokens: &mut Vec<i64>) {
        if s.is_empty() {
            return;
        }
        if let Some(token) = WORDS.get(s) {
            tokens.push(*token);
            return;
        }
        if s.len() > 80 || !s.is_ascii() {
            tokens.push(100);
            return;
        }
        let begin = tokens.len();
        let mut start = 0;
        while start < s.len() {
            let mut found = false;
            for end in (start + 1..=s.len()).rev() {
                let part = &s[start..end];
                let v = if start == 0 {
                    WORDS.get(part)
                } else {
                    WORDS.get(format!("##{part}").as_str())
                };
                if let Some(token) = v {
                    tokens.push(*token);
                    start = end;
                    found = true;
                    break;
                }
            }
            if !found {
                tokens.truncate(begin);
                tokens.push(100);
                break;
            }
        }
    }
    fn tokenize(s: &str) -> Vec<i64> {
        let mut out = vec![101];
        let mut word = String::new();
        for c in s.chars().take(256).flat_map(char::to_lowercase) {
            if c.is_ascii_alphanumeric() {
                word.push(c);
                continue;
            }
            split_word(&word, &mut out);
            word.clear();
            if !c.is_whitespace() {
                out.push(
                    *WORDS
                        .get(c.encode_utf8(&mut [0; 4]) as &str)
                        .unwrap_or(&100),
                )
            }
            if out.len() >= 79 {
                break;
            }
        }
        split_word(&word, &mut out);
        out.truncate(79);
        out.push(102);
        out
    }
    pub struct Model {
        session: Cpu,
        anchors: HashMap<String, [f32; N]>,
    }
    impl Model {
        pub fn load() -> Result<Model> {
            let session = Cpu::load(include_bytes!("../models/bge-zh-q8.onnx"))?;
            Ok(Model {
                session,
                anchors: HashMap::new(),
            })
        }
        fn encode(&self, text: &str) -> Result<[f32; N]> {
            let ids = tokenize(text);
            let n = ids.len();
            let shape = [1, n as i64];
            let binding = self.session.binding()?;
            for (name, v) in [
                ("input_ids", ids),
                ("attention_mask", vec![1; n]),
                ("token_type_ids", vec![0; n]),
            ] {
                let tensor = TensorInt64Bit::CreateFromShapeArrayAndDataArray(&shape, &v)?;
                binding.Bind(&HSTRING::from(name), &tensor)?;
            }
            let tensor = self.session.run(&binding, "last_hidden_state")?;
            let view = tensor.GetAsVectorView()?;
            let mut vec = [0.0f32; N];
            ensure!(view.GetMany(0, &mut vec)? == N as u32, "模型输出维度不符");
            let norm = vec.iter().map(|v| v * v).sum::<f32>().sqrt();
            ensure!(norm.is_finite() && norm >= 1e-5, "无效的语义向量");
            for v in &mut vec {
                *v /= norm
            }
            Ok(vec)
        }
        pub fn nearest(&mut self, text: &str, examples: &[(usize, &str)]) -> Result<Option<usize>> {
            let query = self.encode(text)?;
            let mut best = (0.0f32, 0usize);
            let mut next = 0.0f32;
            for &(index, anchor) in examples {
                if !self.anchors.contains_key(anchor) {
                    let v = self.encode(anchor)?;
                    if self.anchors.len() >= 256 {
                        self.anchors.clear();
                    }
                    self.anchors.insert(anchor.to_string(), v);
                }
                let score = query
                    .iter()
                    .zip(self.anchors[anchor].iter())
                    .map(|(a, b)| a * b)
                    .sum::<f32>();
                if score > best.0 {
                    next = best.0;
                    best = (score, index)
                } else if score > next {
                    next = score
                }
            }
            Ok((best.0 >= 0.765 && best.0 - next >= 0.072).then_some(best.1))
        }
        pub fn classify(&self, text: &str) -> Result<Option<String>> {
            let vec = self.encode(text)?;
            let mut best = (0.0f32, "");
            let mut second = 0.0f32;
            for (label, vectors) in REFERENCES
                .chunks(3)
                .filter_map(|rows| rows.first().map(|r| (r.0, rows)))
            {
                let score = vectors
                    .iter()
                    .map(|(_, v)| v.iter().zip(vec.iter()).map(|(i, j)| i * j).sum::<f32>())
                    .fold(-1.0f32, f32::max);
                if score > best.0 {
                    second = best.0;
                    best = (score, label)
                } else if score > second {
                    second = score;
                }
            }
            Ok((best.0 >= 0.585 && best.0 - second >= 0.080).then(|| best.1.to_owned()))
        }
    }
}
#[derive(Default)]
pub struct Semantic {
    #[cfg(feature = "semantic")]
    model: Option<local::Model>,
    last: i64,
    pub error: Option<String>,
}
impl Semantic {
    pub fn available() -> bool {
        cfg!(feature = "semantic")
    }
    pub fn release(&mut self, now: i64) {
        if now - self.last > 60_000 {
            #[cfg(feature = "semantic")]
            {
                self.model = None;
            }
        }
    }
    pub fn related(&mut self, text: &str, examples: &[(usize, &str)]) -> Option<usize> {
        if examples.is_empty() || text.chars().count() < 4 || self.error.is_some() {
            return None;
        }
        self.last = crate::model::now();
        #[cfg(feature = "semantic")]
        {
            if self.model.is_none() {
                match local::Model::load() {
                    Ok(m) => self.model = Some(m),
                    Err(e) => {
                        self.error = Some(e.to_string());
                        return None;
                    }
                }
            }
            match self.model.as_mut()?.nearest(text, examples) {
                Ok(v) => v,
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.model = None;
                    None
                }
            }
        }
        #[cfg(not(feature = "semantic"))]
        {
            None
        }
    }
    pub fn suggest(&mut self, text: &str) -> Option<String> {
        if text
            .chars()
            .filter(|c| matches!(c, '\u{3400}'..='\u{9fff}'))
            .count()
            < 4
            || self.error.is_some()
        {
            return None;
        }
        self.last = crate::model::now();
        #[cfg(feature = "semantic")]
        {
            if self.model.is_none() {
                match local::Model::load() {
                    Ok(m) => self.model = Some(m),
                    Err(e) => {
                        self.error = Some(e.to_string());
                        return None;
                    }
                }
            }
            match self.model.as_ref()?.classify(text) {
                Ok(v) => v,
                Err(e) => {
                    self.error = Some(e.to_string());
                    self.model = None;
                    None
                }
            }
        }
        #[cfg(not(feature = "semantic"))]
        {
            None
        }
    }
}
#[cfg(all(test, feature = "semantic"))]
#[test]
fn chinese_model_generalizes_and_abstains() {
    let mut m = Semantic::default();
    for (text, expected) in [
        ("城际列车乘车信息表", Some("行程出行")),
        ("化学练习册习题详解", Some("课程学习")),
        ("四月房租出租人与承租人签字盖章", Some("合同协议")),
        ("电商平台购买电脑配件后开具的电子票据", Some("财务票据")),
        ("猫猫和小狗", None),
        ("写给妈妈的一封信", None),
        ("截图", None),
        ("明天去吃什么", None),
        ("游戏更新说明", None),
        ("关于做好新生校园卡补办工作的通知", None),
        ("关于本次招标的中标结果公示", None),
        ("山水风景照", None),
        ("李同学的应聘履历及技术能力介绍", Some("求职材料")),
        ("第三届大学生数学建模比赛提交作品表格", Some("竞赛资料")),
        ("四月二日晨会问题讨论及负责人安排", Some("会议纪要")),
        ("本科阶段各科分数及毕业学位证明", Some("身份材料")),
        ("论文方法章节引用格式说明", Some("阅读资料")),
    ] {
        let start = std::time::Instant::now();
        let label = m.suggest(text);
        eprintln!("{} => {:?} {:?}", text, label, start.elapsed());
        assert_eq!(label.as_deref(), expected, "{} {:?}", text, m.error);
    }
}
