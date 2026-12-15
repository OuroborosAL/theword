//! 世界设定分层：三层视图 + 分层上下文 + 单条设定改动的校验 + 五段式更新。
//!
//! 四处定型：
//!
//! - **`Task` 的字段面**：规格只钉住 `validate_job(job, card, chapter_text)` 的三参形态
//!    （`novel.md:879-883`），未定 job 的字段。参照实现的 job 是
//!    `{bucket, key, value, layer}`（`storygen/worldlayers.py:86-88`），其中 `layer` 由桶唯一决定
//!    （[`Layer::of`]），故不重复持有；本件取 `bucket` / `key` / `value` 三字段。
//! - **`Error::BadBucket` 的可达条件**：参照实现的「非法桶」是「桶名不在卡里」
//!    （`storygen/worldlayers.py:60-61`），而本件的桶是**闭集** [`Bucket`]（恰三个真实桶），
//!    名字面在类型上已不可越界。故本件把该变体落在「桶与条目形态不符」这一条同义判据上：
//!    关系形态的键（含分隔符 `crate::REL_KEY_SEP`）出现在非关系桶、或关系桶的键缺分隔符，
//!    即该桶装不下这条改动 ⇒
//!    `BadBucket { bucket }`。生成段里名字不在闭集内的桶直接落兜底账（见 [`Report::fallback`]），
//!    不 `Err` —— [`Error::BadBucket`] 的载荷是 `Bucket`，装不下未解析的名字。
//! - **`Report` 的五个计数**：五段各一段计数（`novel.md:891` 的「五段各一段的计数 + 兜底条数」，
//!    兜底即第五段，单独成字段）。单调链 `generated ≥ planned ≥ validated ≥ applied`，
//!    且 `fallback == generated - validated`。

use std::collections::BTreeMap;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Port, Request};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    NOVEL_DOSSIER_CARD_CONTEXT_CHARS, NOVEL_WORLDLAYERS_DESC_CAP, NOVEL_WORLDLAYERS_MAX_NEW,
    NOVEL_WORLDLAYERS_TEMPERATURE,
};
use serde::{Deserialize, Serialize};

use serde_json::{Map, Value};

use crate::REL_KEY_SEP;
use crate::dossier::{self, Card, Policy, Prompt};

// 桶闭集：状态卡的三个真实桶（`novel.md:865-870`）。落盘串即桶名面（参照实现
// `storygen/worldlayers.py:24` 的 `LAYER_FIELD_MAP` 键）。
// 注：闭集由 `wire_closed_set!` 展开，枚举与其变体的文档由宏内 `#[doc]` 生成；宏调用处挂 `///`
// 会被 rustdoc 判为「宏调用不生成文档」而报 unused_doc_comment，故此处用普通注释。
kernel_schema::wire_closed_set!(Bucket {
    Entities => "entities",
    Places => "places",
    Relations => "relations",
});

// 层闭集：世界设定的三层视图（`novel.md:859-863`）。落盘串取参照实现的层名
// （`storygen/worldlayers.py:24` 的 `characters` / `geography` / `relations`）。
kernel_schema::wire_closed_set!(Layer {
    Characters => "characters",
    Geography => "geography",
    Relations => "relations",
});

impl Layer {
    /// 该层对应的状态卡桶（桶→层的变体表，参照实现 `LAYER_FIELD_MAP`）。
    ///
    /// 穷尽 `match`：新增层时编译器在此报未处理点。
    #[must_use]
    pub const fn bucket(self) -> Bucket {
        match self {
            Layer::Characters => Bucket::Entities,
            Layer::Geography => Bucket::Places,
            Layer::Relations => Bucket::Relations,
        }
    }

    /// 某桶所属的层（反向变体表）。三层与三桶一一对应，故是全函数。
    #[must_use]
    pub const fn of(bucket: Bucket) -> Layer {
        match bucket {
            Bucket::Entities => Layer::Characters,
            Bucket::Places => Layer::Geography,
            Bucket::Relations => Layer::Relations,
        }
    }
}

impl Bucket {
    /// 该桶的条目表（只读；桶→表的一处映射，别处不各写一份）。
    #[must_use]
    pub fn entries(self, card: &Card) -> &BTreeMap<String, dossier::Entry> {
        match self {
            Bucket::Entities => &card.entities,
            Bucket::Places => &card.places,
            Bucket::Relations => &card.relations,
        }
    }
}

/// 单条设定改动（参照实现 `_plan` 产出的 job；命名见模块头）。
///
/// `value` 为 `Value::Null` 时是删除类改动，否则是新建 / 更新类改动。
#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    /// 目标桶（闭集）。
    pub bucket: Bucket,
    /// 条目键（关系桶的键形为 `主体→客体`）。
    pub key: String,
    /// 新值；`Value::Null` 表示删除该条目。
    pub value: Value,
}

/// 五段式的记账：五段各一段计数，兜底条数单独成字段（`novel.md:891`）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// 生成段产出的原始条目数（patch 信封里全部桶的全部键，含桶名不可解析者）。
    pub generated: u32,
    /// 规划段落成的改动条数（桶名可解析、已成为 [`Task`] 的条目数）。
    pub planned: u32,
    /// 校验段通过的改动条数。
    pub validated: u32,
    /// 应用段真正改到卡上的条数（键已在目标桶里，合并语义可作用）。
    pub applied: u32,
    /// 兜底条数：被校验段拦下的改动 + 桶名不可解析的条目，**单独统计**，不混进 `applied`。
    pub fallback: u32,
}

/// 世界设定分层的模块级错误面：三变体（`01-契约与错误面.md:198` 逐字）。
///
/// 闭集，不加 `#[non_exhaustive]`：新增变体时每一处 `match` 由编译器报出未处理点。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 非法桶：该桶装不下这条改动（关系形态的键落在非关系桶，或关系桶的键缺分隔符
    /// `crate::REL_KEY_SEP`）。
    #[error("bucket cannot hold this entry: {bucket:?}")]
    BadBucket {
        /// 出问题的桶。
        bucket: Bucket,
    },
    /// 删除不存在的条目。
    #[error("no such entry: {key}")]
    MissingEntry {
        /// 条目键。
        key: String,
    },
    /// 新建实体 / 关系在章节正文里找不到出处（不发明）。
    #[error("entry not grounded in chapter text: {key}")]
    NoSourceInText {
        /// 条目键。
        key: String,
    },
}

/// 状态卡 → 三层视图：层 → 该层桶里的条目键（`BTreeMap` 键序，故两次调用逐字相等）。
///
/// 层里没有条目的情形**不出现该层**（参照实现 `storygen/worldlayers.py:35-37`
/// 的「层里没有的桶不出现」）。
#[must_use]
pub fn build_layers(card: &Card) -> BTreeMap<Layer, Vec<String>> {
    let mut layers: BTreeMap<Layer, Vec<String>> = BTreeMap::new();
    for layer in Layer::ALL {
        let keys: Vec<String> = layer.bucket().entries(card).keys().cloned().collect();
        if !keys.is_empty() {
            // 层各不相同（`Layer::ALL` 无重复），故写入是纯新增：`extend` 表达「加一条」。
            layers.extend([(*layer, keys)]);
        }
    }
    layers
}

/// 分层上下文：每层一段、每条 `键: 描述`，每层至多 `cap` 条（参照实现
/// `storygen/worldlayers.py:42-53` 的逐层注入面）。
///
/// 纯函数：同一卡片两次调用逐字相等。
#[must_use]
pub fn layered_context(card: &Card, cap: usize) -> String {
    let mut out = String::new();
    for (layer, keys) in build_layers(card) {
        out.push_str(&format!("{MARK} {}\n", layer.as_str()));
        for key in keys.iter().take(cap) {
            let Some(entry) = layer.bucket().entries(card).get(key) else {
                continue;
            };
            let desc = describe(&entry.value);
            if desc.is_empty() {
                continue;
            }
            let clipped: String = desc.chars().take(NOVEL_WORLDLAYERS_DESC_CAP).collect();
            out.push_str(&format!("  {key}: {clipped}\n"));
        }
    }
    out
}

/// 单条设定改动的合法性校验（`novel.md:879-883`；参照实现 `storygen/worldlayers.py:55`）。
///
/// 三条判据：
///
/// - 桶须装得下条目形态（关系形态的键只许进关系桶，关系桶的键须是关系形态）；
/// - 删除类改动（`value` 为 `null`）须删已存在的条目；
/// - 新建实体 / 关系须在 `chapter_text` 里找到出处（关系键两端都要出现）。
///
/// 更新已存在的条目恒合法。
///
/// # Errors
///
/// 见 [`Error`] 的三变体。
pub fn validate_job(job: &Task, card: &Card, chapter_text: &str) -> Result<(), Error> {
    let relational = job.key.contains(REL_KEY_SEP);
    let is_relations = job.bucket == Bucket::Relations;
    if relational != is_relations {
        return Err(Error::BadBucket { bucket: job.bucket });
    }
    let existing = job.bucket.entries(card).contains_key(&job.key);
    if job.value.is_null() {
        if !existing {
            return Err(Error::MissingEntry {
                key: job.key.clone(),
            });
        }
        return Ok(());
    }
    if existing {
        return Ok(());
    }
    let grounded = if relational {
        match job.key.split_once(REL_KEY_SEP) {
            Some((subject, object)) => {
                !subject.is_empty()
                    && !object.is_empty()
                    && chapter_text.contains(subject)
                    && chapter_text.contains(object)
            }
            None => false,
        }
    } else {
        chapter_text.contains(&job.key)
    };
    if grounded {
        Ok(())
    } else {
        Err(Error::NoSourceInText {
            key: job.key.clone(),
        })
    }
}

/// 五段式更新：规划 → 生成 → 校验 → 应用 → 兜底。
///
/// 生成段与 `crate::dossier::update_card` 同模板同 schema（裁决在代码不在模型），桶名表按
/// 本位点实例化为层三值（[`PROMPT`]）；校验段的失败**不炸整包**——被拦下的改动进兜底账
/// （[`Report::fallback`]），其余照常应用。应用段复用 [`crate::dossier::merge_patch`] 的
/// 五语义，本模块不写第二份合并逻辑。
///
/// # Errors
///
/// 签名保留 [`Error`] 的失败通道；本实现不产生 `Err`（单条改动被拒一律进兜底账）。
pub async fn five_stage_update(
    card: &mut Card,
    chapter_text: &str,
    chat: &impl Port,
) -> Result<Report, Error> {
    let mut report = Report::default();
    let reply = match chat.chat_json(&request(card, chapter_text), &ctx()).await {
        Ok(reply) => reply,
        Err(_loud) => return Ok(report),
    };
    let generated = patch_entries(&reply);
    report.generated = count(&generated);

    let mut legal: Map<String, Value> = Map::new();
    for (bucket_name, items) in &generated {
        let Some(bucket) = resolve_bucket(bucket_name) else {
            continue;
        };
        let Some(rows) = items.as_object() else {
            continue;
        };
        for (key, value) in rows {
            report.planned = report.planned.saturating_add(1);
            let job = Task {
                bucket,
                key: key.clone(),
                value: value.clone(),
            };
            if validate_job(&job, card, chapter_text).is_err() {
                continue;
            }
            report.validated = report.validated.saturating_add(1);
            if bucket.entries(card).contains_key(key) {
                report.applied = report.applied.saturating_add(1);
            }
            // 合法改动按**卡桶名**入账：合并段走 [`crate::dossier::merge_patch`]，
            // 它认的是卡三桶的桶名，故层名须先经 [`Layer::bucket`] 落到卡桶再入账。
            let slot = legal
                .entry(bucket.as_str().to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if let Value::Object(rows) = slot {
                // 同一桶里同名键重复出现时**后者覆盖前者**（参照实现的 `dict[key] = value`，
                // 同向即最后一个值生效）。覆盖是既定语义而非被丢弃的信号，故用「插入或赋值」
                // 的单一表达式表达，不再读也不需要丢弃旧值。
                *rows.entry(key.clone()).or_insert(Value::Null) = value.clone();
            }
        }
    }
    report.fallback = report.generated.saturating_sub(report.validated);

    if !legal.is_empty() {
        let envelope = Map::from_iter([(String::from("entries"), Value::Object(legal))]);
        let _merged = dossier::merge_patch(card, &Value::Object(envelope), &Policy::default());
    }
    Ok(report)
}

/// 回包桶名 → 卡桶：**层名优先**（本位点的桶名表是层三值，`specs/novel.md:970`）。
///
/// 层名经 [`Layer::bucket`] 单点落到卡桶（层→桶的变体表）。卡桶名保留为兼容臂——旧载荷面
/// 与既有用例写的就是卡桶名；「两层名不得互串」的纪律约束的是**提示词面**（本位点提示词只
/// 列层三值，见 [`PROMPT`]），不是解析面的容错。表外串（既不是层名也不是卡桶名）落兜底账。
fn resolve_bucket(name: &str) -> Option<Bucket> {
    if let Ok(layer) = Layer::try_from(name) {
        return Some(layer.bucket());
    }
    Bucket::try_from(name).ok()
}

/// 人读片段里的层标题前缀（参照实现 `storygen/worldlayers.py:45` 的 `◇`）。
const MARK: &str = "◇";

/// 生成段的提示词实例化参数：角色 = 世界设定管理员，桶 = 层三值。
const PROMPT: Prompt = Prompt {
    role: "世界设定管理员",
    buckets: &["characters", "geography", "relations"],
};

/// 生成段的结构化输出 schema（与 [`crate::dossier`] 同一信封）。
const SCHEMA: &str =
    r#"{"type":"object","properties":{"entries":{"type":"object"}},"required":["entries"]}"#;

/// 条目值的单行描述：对象拼 `k=v; k=v`（跳过空值），其余取文本或 JSON 文本。
fn describe(value: &Value) -> String {
    match value {
        Value::Object(map) => {
            let mut out = String::new();
            for (key, item) in map {
                let text = match item {
                    Value::String(text) => text.clone(),
                    Value::Null => String::new(),
                    other => other.to_string(),
                };
                if text.is_empty() {
                    continue;
                }
                if !out.is_empty() {
                    out.push_str("; ");
                }
                out.push_str(&format!("{key}={text}"));
            }
            out
        }
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// 从 [`kernel_schema::chat_json::Reply`] 取 patch 信封的条目面（桶名 → 条目表）。
fn patch_entries(reply: &kernel_schema::chat_json::Reply) -> Map<String, Value> {
    let Some(raw) = reply.obj() else {
        return Map::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(raw.get()) else {
        return Map::new();
    };
    value
        .get("entries")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// 条目面的总键数（生成段的计数口径：含桶名不可解析者）。
fn count(entries: &Map<String, Value>) -> u32 {
    let mut total: usize = 0;
    for items in entries.values() {
        if let Some(rows) = items.as_object() {
            total = total.saturating_add(rows.len());
        }
    }
    u32::try_from(total).unwrap_or(u32::MAX)
}

/// 生成段的请求面：旧卡摘要 + 本章正文（输出契约在 system 段，见 [`PROMPT`] 与
/// [`crate::dossier::patch_system`]）。
fn request(card: &Card, chapter_text: &str) -> Request {
    let mut user = String::with_capacity(256 + chapter_text.len());
    user.push_str("旧状态卡:\n");
    user.push_str(&dossier::card_context(
        card,
        NOVEL_DOSSIER_CARD_CONTEXT_CHARS,
    ));
    user.push_str("\n最新章节:\n");
    user.push_str(chapter_text);
    Request {
        model: String::from("default"),
        kind: Model::WorldlayersPatch,
        system: dossier::patch_system(&PROMPT),
        user,
        schema_json: Some(String::from(SCHEMA)),
        temperature: NOVEL_WORLDLAYERS_TEMPERATURE,
        max_new: NOVEL_WORLDLAYERS_MAX_NEW,
        timeout: None,
    }
}

/// 位点上下文：故事生成域、无落盘上下文（`run_dir` 由组合根决定）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Storygen,
        run_dir: None,
    }
}
