//! 统一数据模型：14 型 + 三个摘要型（纯数据面，零 IO、零状态、零账本）。

use std::collections::BTreeMap;

/// 带溯源的文本跨度。
#[derive(Clone, Debug, PartialEq)]
pub struct Span {
    /// 命中的原文片段。
    pub text: String,
    /// 片段起点（字符位）。
    pub char_start: i64,
    /// 片段终点（字符位）。
    pub char_end: i64,
    /// 置信度。
    pub confidence: f32,
    /// 溯源单元 id。
    pub unit_id: String,
}

/// 实体。
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    /// 实体名。
    pub name: String,
    /// 规范类型（取 `ontology::canon_type` 的结果；本件不持第二份类型表）。
    pub entity_type: String,
    /// 实体描述。
    pub description: String,
    /// 提及次数。
    pub mentions: u32,
    /// 首次出现位。
    pub first_pos: i64,
    /// 末次出现位。
    pub last_pos: i64,
}

/// 弗洛伊德三层（本我 / 自我 / 超我）。
#[derive(Clone, Debug, PartialEq)]
pub struct Freud {
    /// 本我。
    pub id: String,
    /// 自我。
    pub ego: String,
    /// 超我。
    pub superego: String,
    /// 核心冲突。
    pub core_conflict: String,
    /// 防御机制与其证据（`{mechanism, evidence}` 对）。
    pub defenses: Vec<(String, String)>,
}

/// 荣格四层。
#[derive(Clone, Debug, PartialEq)]
pub struct Jung {
    /// 原型。
    pub archetype: String,
    /// 人格面具。
    pub persona: String,
    /// 阴影。
    pub shadow: String,
    /// 主导 / 态度 / 劣势功能。
    pub functions: BTreeMap<String, String>,
    /// 个体化阶段。
    pub individuation_stage: String,
}

/// 动力画像 + 防御检查的运行时状态。
#[derive(Clone, Debug, PartialEq)]
pub struct Psyche {
    /// 弗洛伊德三层。
    pub freud: Freud,
    /// 荣格四层。
    pub jung: Jung,
    /// 一致性规则。
    pub consistency_rules: Vec<String>,
    /// 越界风险。
    pub ooc_risks: Vec<String>,
    /// 证据（`{quote, interpretation}` 对）。
    pub evidence: Vec<(String, String)>,
    /// 推演运行时状态（`mood` / `location` / `defense_active`）。
    pub state: BTreeMap<String, String>,
    /// 挂起标志（`{evidence, confidence}` 对）。
    pub ooc_canon_suspend: Vec<(String, String)>,
}

/// 人物。
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    /// 人物名。
    pub name: String,
    /// 别名表。
    pub aliases: Vec<String>,
    /// 提及次数。
    pub mention_count: u32,
    /// 首次出现位。
    pub first_pos: i64,
    /// 末次出现位。
    pub last_pos: i64,
    /// 出场曲线。
    pub presence_curve: Vec<u32>,
    /// 动力画像（未推演时为 `None`）。
    pub psyche: Option<Psyche>,
    /// 参与的关键事件句。
    pub events: Vec<String>,
}

/// 关系。
#[derive(Clone, Debug, PartialEq)]
pub struct Relation {
    /// 主体。
    pub subject: String,
    /// 谓词。
    pub predicate: String,
    /// 客体。
    pub object: String,
    /// 置信度。
    pub confidence: f32,
    /// 支撑该关系的事实句。
    pub fact: String,
    /// 事实句起点。
    pub char_start: i64,
    /// 事实句终点。
    pub char_end: i64,
    /// 溯源 `text_unit` id。
    pub episodes: Vec<String>,
    /// 首次成立时点（双时相；空 = 尚未成立）。
    pub valid_from: String,
    /// 失效时点（双时相；空 = 仍然有效）。
    pub invalid_from: String,
    /// 残留核验结果；`None` = 未核验。
    pub verified: Option<bool>,
    /// 来源标记（`llm` / `replay-fix`）。
    pub source: String,
}

/// 别名簇。
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// 规范名。
    pub canonical: String,
    /// 变体名表。
    pub variants: Vec<String>,
    /// 归并方法（`rule` / `llm` / `hybrid`）。
    pub method: String,
}

/// 叙事事件节点（总纲的类型名是 `Happening`；参照实现的类型名是 `Event`——本件不得改名）。
#[derive(Clone, Debug, PartialEq)]
pub struct Happening {
    /// 事件文本。
    pub text: String,
    /// 参与者。
    pub participants: Vec<String>,
    /// 起点。
    pub char_start: i64,
    /// 终点。
    pub char_end: i64,
    /// 最近前序时间实体。
    pub time_ref: String,
    /// 连接判定（因果 / 顺承 / 转折 / 并列）。
    pub logic_to_next: String,
    /// 节点类型。
    pub event_type: String,
    /// 情绪强度 −9..=+9；`None` = 未标（不是「中性 0」）。
    pub emotion: Option<i32>,
    /// 原文引用（逐字来自原文）。
    pub quote: String,
}

/// 引语。
#[derive(Clone, Debug, PartialEq)]
pub struct Dialogue {
    /// 引语 id。
    pub id: String,
    /// 引语正文。
    pub quote: String,
    /// 精确说话人；空 = 未归属。
    pub speaker: String,
    /// 解构期启发式说话人。
    pub speaker_hint: String,
    /// 置信度（字符串档面）。
    pub confidence: String,
    /// 起点（字符位）。
    pub char_start: i64,
    /// 终点（字符位；半开区间，与 `char_start` 同口径）。
    pub char_end: i64,
}

/// 文本单元（叙述 / 对话）。
#[derive(Clone, Debug, PartialEq)]
pub struct Unit {
    /// 单元 id。
    pub id: String,
    /// 单元类别。
    pub kind: String,
    /// 起点。
    pub char_start: i64,
    /// 终点。
    pub char_end: i64,
}

/// 解构产物（集合层）。
#[derive(Clone, Debug, PartialEq)]
pub struct Dissection {
    /// 体裁。
    pub genre: String,
    /// 体裁置信度。
    pub genre_confidence: f32,
    /// 人物表。
    pub characters: Vec<Character>,
    /// 关系表。
    pub relations: Vec<Relation>,
    /// 别名簇表。
    pub alias_clusters: Vec<Cluster>,
    /// 事件表。
    pub events: Vec<Happening>,
    /// 冲突对。
    pub conflict_pairs: Vec<(String, String)>,
    /// 事件链。
    pub event_chains: Vec<Vec<String>>,
    /// 地点轨迹。
    pub location_trajectory: Vec<String>,
    /// 叙事面。
    pub narrative: BTreeMap<String, String>,
    /// 结构面。
    pub structure: BTreeMap<String, String>,
}

/// 文档（文本 + 单元 + 引语 + 章节）。
///
/// 「清洗后的书」的形状（`00-实施总纲.md` §2.5「语料级坐标面」行：段落轴
/// `paragraph_anchors` 落 `textnorm`、引语区间 `dialogue_spans` 落 `models`）。
/// `dialogues` 的每一行是**带两端**的引语区间（[`Dialogue::char_start`] /
/// [`Dialogue::char_end`]），区间由本模块的 [`dialogue_spans`] 产出。
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// 清洗后的正文。
    pub clean_text: String,
    /// 文本单元表。
    pub text_units: Vec<Unit>,
    /// 引语表。
    pub dialogues: Vec<Dialogue>,
    /// 章节表。
    pub chapters: Vec<BTreeMap<String, String>>,
}

/// 一本书的完整骨架（解构 ⇄ 推演共用）。
#[derive(Clone, Debug, PartialEq)]
pub struct Book {
    /// 书名。
    pub title: String,
    /// 文档面。
    pub document: Document,
    /// 解构面。
    pub dissection: Dissection,
    /// 释梦富化元数据。
    pub enriched: BTreeMap<String, String>,
}

/// 事件摘要（未被任何候选句锚到的事件 / 伏笔的事件源）。
#[derive(Clone, Debug, PartialEq)]
pub struct Digest {
    /// 事件号。
    pub eid: i64,
    /// 内容指纹。
    pub digest: kernel::schema::model::Digest,
}

/// 章节摘要（伏笔的大纲源）。
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    /// 章号。
    pub chapter_no: u32,
    /// 章节内容指纹。
    pub digest: kernel::schema::model::Digest,
}

/// 计划事件的摘要集合（`constory` 的入参面）。
#[derive(Clone, Debug, PartialEq)]
pub struct Agenda {
    /// 计划事件摘要表。
    pub events: Vec<Digest>,
}

// —— 引语区间识别（阶段 0 · 语料准备 · C4）——

/// 引语字形配对族：`(开字形, 闭字形集)`。
///
/// 12 族逐字取自旧件 `decon/corpus_gate.py:60-73` 的**清洗侧既定符号配对表**的同源拷贝
/// （旧件该表注明与 v3 `skeleton/destructure.py:37-50` 同源、族清单与清洗/审计/密度三方
/// 对齐）。判定只按**开闭成对**的字形配对走：某字形算不算引号，只由它在配对表里的位置
/// 决定——不按字词、不按标点清单。ASCII 直单引号**不入表**（旧件同款裁定：英文缩写里的
/// 撇号不当对白）。
const DIALOGUE_FAMILIES: &[(char, &[char])] = &[
    ('\u{201c}', &['\u{201d}']),             // 弯双
    ('\u{300c}', &['\u{300d}']),             // 角引
    ('\u{300e}', &['\u{300f}']),             // 双重角引
    ('\u{ff62}', &['\u{ff63}']),             // 半角角引
    ('\u{2018}', &['\u{2019}']),             // 弯单
    ('\u{201e}', &['\u{201d}', '\u{201c}']), // 德式低开 → ”/“
    ('\u{301d}', &['\u{301e}', '\u{301f}']), // 旧式 → 〞/〟
    ('\u{00ab}', &['\u{00bb}']),             // 西书名
    ('\u{2039}', &['\u{203a}']),             // 单书名
    ('\u{ff02}', &['\u{ff02}']),             // 全角双（开闭同形）
    ('\u{0022}', &['\u{0022}']),             // ASCII 双（开闭同形）
    ('\u{ff07}', &['\u{ff07}']),             // 全角单（开闭同形）
];

// 「数值可调项单源」），本件只 `use`。
use kernel::schema::tuning::{DIALOGUE_BODY_MAX, DIALOGUE_BODY_MIN};

/// 引语区间识别：扫出文本里的成对引语区间（**只检测、不改写文本**）。
///
/// 口径：
///
/// - **只检测、不改写**：入参文本一字不动，只产出区间清单（阶段 0 的「只检测、不改写」
///   纪律，`06-decon五相链.md:471`）；本函数不做任何规范化，故区间字符位恒指入参文本。
///   上游若已做 1:1 等价替换（字符位不变，见 R1），区间字符位仍指入参文本、可直接对齐。
/// - **配对**：按 `DIALOGUE_FAMILIES` 的开闭字形配对；同族开闭字形可同形（开闭同形族），
///   闭字形集可多于一个字形（德式低开 / 旧式两族）。ASCII 直单引号不入表。
/// - **体长**：开闭之间的体长落在 `1..=500` 字符（与 `tuning::DIALOGUE_BODY_MIN..=DIALOGUE_BODY_MAX`
///   同尺，放行单字对白）；体不得含本族的闭字形，故异族嵌套整段保留、同族闭字形即截断。
/// - **坐标**：`char_start` / `char_end` 是**字符位**的半开区间 `[start, end)`（与本模块
///   [`Span`] 同口径——`Span.char_start` 是字符位，`decon::core::numbering` 的句段区间
///   同尺）；`text` 是该区间在入参文本里的原文切片（**含两侧引号字形**，与旧件
///   `m.group(0)` 同尺）。
/// - **不重叠**：一条区间命中后从其闭字形之后继续扫（同旧件 `finditer` 的非重叠语义）。
#[must_use]
pub fn dialogue_spans(text: &str) -> Vec<Span> {
    let chars: Vec<char> = text.chars().collect();

    // 每族一份闭字形位表（升序）：一次建表；配对时按起点单调右移的游标取「第一个严格
    // 大于起点的闭位」，整体线性，不重复扫全文。
    let close_positions: Vec<Vec<usize>> = DIALOGUE_FAMILIES
        .iter()
        .map(|(_, closes)| {
            chars
                .iter()
                .enumerate()
                .filter(|(_, ch)| closes.contains(ch))
                .map(|(index, _)| index)
                .collect()
        })
        .collect();
    let mut cursors = vec![0usize; DIALOGUE_FAMILIES.len()];

    let mut spans: Vec<Span> = Vec::new();
    let mut start = 0usize;
    while start < chars.len() {
        // 起点必须是某一族的开字形；各族开字形互不相同，故至多一族可用。
        let Some(family) = DIALOGUE_FAMILIES
            .iter()
            .position(|(open, _)| *open == chars[start])
        else {
            start += 1;
            continue;
        };

        // 该族第一个严格大于起点的闭字形位（体不得含闭字形，故它就是唯一的闭位候选）。
        let cursor = &mut cursors[family];
        while *cursor < close_positions[family].len() && close_positions[family][*cursor] <= start {
            *cursor += 1;
        }
        let Some(&close_at) = close_positions[family].get(*cursor) else {
            start += 1;
            continue;
        };

        // 体长帽 2..=500：体过短（闭字形紧邻开字形）或过长都判本起点不成立，
        // 起点继续右移（与旧件正则「起点不成立即换下一个起点」同语义）。
        let body_len = close_at - start - 1;
        if !(DIALOGUE_BODY_MIN..=DIALOGUE_BODY_MAX).contains(&body_len) {
            start += 1;
            continue;
        }

        spans.push(Span {
            text: chars[start..=close_at].iter().collect(),
            // 字符位 → `i64`：文本长度受 `isize::MAX` 限制，转换实际不会失败。
            char_start: i64::try_from(start).unwrap_or(i64::MAX),
            char_end: i64::try_from(close_at + 1).unwrap_or(i64::MAX),
            // 确定性检测（同 `decon::core::numbering` 的句段面）；本层无单元归属可挂。
            confidence: 1.0,
            unit_id: String::new(),
        });
        start = close_at + 1;
    }
    spans
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use std::any::type_name;

    use super::{Agenda, DIALOGUE_FAMILIES, Dialogue, Digest, Happening, Outline, dialogue_spans};

    #[test]
    fn digest_types_have_exact_fields() {
        let fingerprint = kernel::schema::model::Digest::of_text("evt-1");
        // 指纹的落盘面往返：证明字段类型就是 L1 的 `kernel::schema::model::Digest`
        // （本 crate 不另立第二个指纹 newtype）。
        let round_trip: kernel::schema::model::Digest =
            kernel::schema::model::Digest::try_from(fingerprint.to_string()).unwrap();
        assert_eq!(round_trip, fingerprint);
        let digest = Digest {
            eid: 7,
            digest: fingerprint,
        };
        assert_eq!(digest.eid, 7);
        assert_eq!(digest.digest, fingerprint);

        let outline = Outline {
            chapter_no: 3,
            digest: fingerprint,
        };
        assert_eq!(outline.chapter_no, 3);
        assert_eq!(outline.digest, fingerprint);

        let agenda = Agenda {
            events: vec![digest.clone()],
        };
        assert_eq!(agenda.events.len(), 1);
        assert_eq!(agenda.events[0], digest);
    }

    #[test]
    fn happening_is_not_named_event() {
        assert_eq!(
            type_name::<Happening>(),
            "mind::primitives::models::Happening"
        );
    }

    /// 引语行带两端：相邻两行之间的间隙按「下一行起点 − 本行终点」算
    /// （旧件 `storygen/quote_attr.py:214` 与 `decon/p3_speaker.py:662` 的口径）。
    #[test]
    fn dialogue_rows_carry_both_ends() {
        let first = Dialogue {
            id: "d1".to_string(),
            quote: "走吧".to_string(),
            speaker: String::new(),
            speaker_hint: String::new(),
            confidence: String::new(),
            char_start: 10,
            char_end: 14,
        };
        let second = Dialogue {
            id: "d2".to_string(),
            quote: "好".to_string(),
            speaker: String::new(),
            speaker_hint: String::new(),
            confidence: String::new(),
            char_start: 20,
            char_end: 23,
        };
        assert_eq!(second.char_start - first.char_end, 6);
    }

    /// 字形配对逐族命中：开字形 + 体 + 闭字形 → 一条区间（族形与配对规则同源旧件
    /// `decon/corpus_gate.py:60-80` 的 12 族）。
    #[test]
    fn dialogue_spans_pair_each_family() {
        for (open, closes) in DIALOGUE_FAMILIES {
            for &close in *closes {
                let text: String = std::iter::once(*open)
                    .chain("xy".chars())
                    .chain(std::iter::once(close))
                    .collect();
                let spans = dialogue_spans(&text);
                assert_eq!(spans.len(), 1, "族配对失效: {open:?}/{close:?}");
                assert_eq!(spans[0].text, text);
                assert_eq!(spans[0].char_start, 0);
                assert_eq!(spans[0].char_end, 4);
            }
        }
    }

    /// 体长帽 1..=500：放行单字对白（如“好”“嗯”“滚”），空体或超长不命中。
    #[test]
    fn dialogue_spans_respect_body_length_cap() {
        let build = |body: usize| {
            let mut text = String::from("\"");
            text.push_str(&"a".repeat(body));
            text.push('"');
            text
        };
        assert!(dialogue_spans(&build(0)).is_empty());
        assert_eq!(dialogue_spans(&build(1)).len(), 1);
        assert_eq!(dialogue_spans(&build(2)).len(), 1);
        assert_eq!(dialogue_spans(&build(500)).len(), 1);
        assert!(dialogue_spans(&build(501)).is_empty());
    }

    /// ASCII 直单引号不入配对表（英文缩写不当对白，同旧件裁定）。
    #[test]
    fn dialogue_spans_ignore_ascii_apostrophe() {
        assert!(dialogue_spans("it's fine").is_empty());
    }

    /// 异族嵌套整段保留（体只排本族闭字形，同旧件行为）。
    #[test]
    fn dialogue_spans_keep_cross_family_nesting() {
        let spans = dialogue_spans("「外『内』外」");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, "「外『内』外」");
        assert_eq!(spans[0].char_start, 0);
        assert_eq!(spans[0].char_end, 7);

        let spans = dialogue_spans("「他说“不”了」");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].text, "「他说“不”了」");
        assert_eq!(spans[0].char_end, 8);
    }

    /// 区间落在文本内、端点是字符边界、与 `Span` 互逆（`Span.text` 等于入参文本在
    /// `[char_start, char_end)` 上的字符切片）。
    #[test]
    fn dialogue_spans_are_inverse_to_span() {
        let text = "他说：“走吧”。然后“走吧”。";
        let chars: Vec<char> = text.chars().collect();
        let spans = dialogue_spans(text);
        assert_eq!(spans.len(), 2);
        for span in &spans {
            let start = usize::try_from(span.char_start).unwrap();
            let end = usize::try_from(span.char_end).unwrap();
            assert!(start < end);
            assert!(end <= chars.len());
            let slice: String = chars[start..end].iter().collect();
            assert_eq!(slice, span.text);
            // 字符位换算成的字节位必落在 UTF-8 字符边界上。
            let byte_at = |index: usize| -> usize {
                chars[..index].iter().map(|ch| ch.len_utf8()).sum::<usize>()
            };
            assert!(text.is_char_boundary(byte_at(start)));
            assert!(text.is_char_boundary(byte_at(end)));
        }
        // 字符位（非字节位）：第一条引号前有两个汉字。
        assert_eq!(spans[0].char_start, 3);
        assert_eq!(spans[0].char_end, 7);
        assert_eq!(spans[1].char_start, 10);
        assert_eq!(spans[1].char_end, 14);
    }
}
