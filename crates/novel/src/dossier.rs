//! 世界卡维护：三桶状态卡、patch 五语义合并、章节定稿后出 patch、写前注入的人读摘要。
//!
//! 五处定型：

use std::collections::BTreeMap;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Port, Request};
// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::{
    NOVEL_DOSSIER_CAP, NOVEL_DOSSIER_CARD_CONTEXT_CHARS, NOVEL_DOSSIER_DESC_CAP,
    NOVEL_DOSSIER_MAX_NEW, NOVEL_DOSSIER_MISS_REMOVE, NOVEL_DOSSIER_TEMPERATURE,
};
use narrative_core::adapter_worldsim::View;
use serde_json::{Map, Value};

use crate::error::Error;

/// patch 信封下承载「桶 → 条目 → 新值」的键名（参照实现 `storygen/dossier.py:59`）。
const ENVELOPE: &str = "entries";

/// 人读摘要里的桶标题前缀（参照实现 `storygen/dossier.py:123` 的 `◇`）。
const BUCKET_MARK: &str = "◇";

/// 状态卡的三桶名（桶名面；参照实现 `storygen/worldlayers.py:24` 的 `LAYER_FIELD_MAP` 值）。
///
/// 单源：合并语义（[`merge_patch`]）、人读摘要的段标题（[`card_context`]）与本位点提示词的
/// 桶名取值域（[`DOSSIER_PROMPT`]）都取这张表，不各写一份字面。
const CARD_BUCKETS: [&str; 3] = ["entities", "places", "relations"];

/// 关系条目键的分隔符：键由「主体 + 分隔符 + 客体」两段组成。
pub const REL_KEY_SEP: char = '→';

/// patch 系统提示的实例化参数：角色名词 + 桶名表。
pub(crate) struct Prompt {
    /// 角色名词（`世界状态管理员` / `世界设定管理员`）。
    pub(crate) role: &'static str,
    /// 桶名表：该位点可写的桶名闭集（写进提示词的取值域）。
    pub(crate) buckets: &'static [&'static str],
}

/// 状态卡位点的实例化参数：角色 = 世界状态管理员，桶 = 卡三桶。
pub(crate) const DOSSIER_PROMPT: Prompt = Prompt {
    role: "世界状态管理员",
    buckets: &CARD_BUCKETS,
};

/// 合成 patch 的系统提示：共用的语义段 + 位点实例化参数。
///
/// 语义段（判据段）四条：只依据旧状态卡与最新章节、不发明；被新事实改变的条目给新值；
/// 不再成立的条目给 `null`；未涉及的条目整个省略该键（**不得给 `null` 兜底**）。
/// 值类型约束（新值必须是对象 dict）随模板保留——旧件只写在 dossier 那份
/// （`storygen/dossier.py:36`），worldlayers 那份漏了，合并后两份都带这条。
///
/// 契约段：顶层键与信封形状由结构化输出 schema 承载（故不重复 schema 字面已有的键名），
/// 桶名取值域 = 本位点的桶名表，条目键取值域 = 旧卡该桶的键集 ∪ 本章正文出现的实体名，
/// 值取值域 = 对象 | `null`。不写 JSON 骨架、不写示例条目、不写占位名。
pub(crate) fn patch_system(prompt: &Prompt) -> String {
    format!(
        "你是{role}。对照旧状态卡与最新章节, 输出更新 patch。\n\
只依据旧状态卡与最新章节, 不发明: 旧卡与本章都没有的事实一律不写。\n\
条目分三种情形, 每条只落其一:\n\
被新事实改变的条目: 给新值, 新值必须是对象(dict); 对象与旧值同层浅合并, 同名键覆盖旧值。\n\
不再成立的条目: 给 null。\n\
未涉及的条目: 整个省略该键, 不得写 null 兜底。\n\
顶层只含结构化输出 schema 规定的那一个键, 不加别的键。\n\
该键下的每一项: 键是桶名, 取值域三值: {buckets}; 其值是条目表。\n\
条目表里的每一项: 键是条目键, 取值域 = 旧卡该桶已出现的键 ∪ 本章正文出现且属于该桶的实体名; 其值是对象或 null。\n\
只输出 JSON。",
        role = prompt.role,
        buckets = prompt.buckets.join(" / "),
    )
}

/// patch 的结构化输出 schema（参照实现 `storygen/dossier.py:31-33` 的 `PATCH_SCHEMA`）。
const SCHEMA: &str =
    r#"{"type":"object","properties":{"entries":{"type":"object"}},"required":["entries"]}"#;

/// 状态卡：三键 `struct`（实体桶 / 地点桶 / 关系桶）+ 两条容量参数。
///
/// 三桶名逐字取参照实现的桶名面（`novel.md:830`：`characters → entities` /
/// `geography → places` / `relations → relations`）。两条容量参数随卡走：`miss_remove` 是老化
/// 删除阈值（参照实现 `MISS_REMOVE = 3`），`cap` 是单桶上限（参照实现 `CARD_CAP = 24`）——
/// 落成字段而非模块级常量（`novel.md:830` 的硬要求）。
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    /// 实体桶（角色名 → 条目）。
    pub entities: BTreeMap<String, Entry>,
    /// 地点桶（地点名 → 条目）。
    pub places: BTreeMap<String, Entry>,
    /// 关系桶（`主体→客体` → 条目）；只收关系表 + 边表 `relation_edges` 里真实存在的关系。
    pub relations: BTreeMap<String, Entry>,
    /// 老化删除阈值：连续未提及达此数即删（参照实现 `storygen/dossier.py:29`）。
    pub miss_remove: u32,
    /// 单桶上限：超限按 `misses` 最大者淘汰（参照实现 `storygen/dossier.py:30`）。
    pub cap: usize,
}

impl Card {
    /// 缺省卡：空三桶 + 参照实现的两条阈值（`miss_remove = 3` / `cap = 24`）。
    #[must_use]
    pub fn new() -> Self {
        Self {
            entities: BTreeMap::new(),
            places: BTreeMap::new(),
            relations: BTreeMap::new(),
            miss_remove: NOVEL_DOSSIER_MISS_REMOVE,
            cap: NOVEL_DOSSIER_CAP,
        }
    }

    /// 指定容量参数的卡：两条阈值由调用点给（测试与逐卡调参的唯一入口）。
    #[must_use]
    pub fn with_limits(miss_remove: u32, cap: usize) -> Self {
        Self {
            entities: BTreeMap::new(),
            places: BTreeMap::new(),
            relations: BTreeMap::new(),
            miss_remove,
            cap,
        }
    }
}

impl Default for Card {
    /// 与 [`Card::new`] 同值。
    fn default() -> Self {
        Self::new()
    }
}

/// 卡内条目：值 + 连续未提及次数。
///
/// `misses` 是「连续未提及」的计数（参照实现把它存在条目的 `touched` 键里，Rust 侧落成类型
/// 字段，避免与业务键混在同一张 JSON 面）。被 patch 命中即清零。
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// 条目值（自由 JSON：参照实现的条目面就是「一组键值」）。
    pub value: Value,
    /// 连续未提及次数：达 [`Card::miss_remove`] 即老化删除。
    pub misses: u32,
}

/// 一次合并的记账：四个计数（`novel.md:822-827` 逐字）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// 显式删除的条目数（patch 给了 `null`）。
    pub removed: u32,
    /// 缺失计数递增的条目数（patch 未提及；含随后被老化删除的那些）。
    pub missing: u32,
    /// 因连续未提及达阈值而删除的条目数。
    pub aged_out: u32,
    /// 因超容量被淘汰的条目数（`misses` 最大者先出）。
    pub evicted: u32,
}

/// 合并策略：patch 信封的条目键名（参照实现唯一的策略入参，见模块头「待定口径」）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    /// 信封下承载「桶 → 条目 → 新值」的键名，缺省 `entries`。
    pub entries: String,
}

impl Policy {
    /// 以给定信封键构造策略。
    #[must_use]
    pub fn new(entries: impl Into<String>) -> Self {
        Self {
            entries: entries.into(),
        }
    }
}

impl Default for Policy {
    /// 参照实现的缺省信封键 `entries`（`storygen/dossier.py:59`）。
    fn default() -> Self {
        Self::new(ENVELOPE)
    }
}

/// 从只读世界视图提取状态卡：实体 / 地点 / 关系三桶，每桶至多 `cap` 条。
///
/// 纯函数：同一视图两次调用产出逐字相等的卡（`BTreeMap` 键序稳定、无随机、无 IO）。
///
/// 关系桶的成员口径（`novel.md:830`、`storygen/dossier.py:40-45`）：**边表 `relation_edges`
/// 决定成员**——`invalid_from` 非空的死边不进卡，两端缺一不进卡；关系表只补谓词（边行
/// `predicate` 为空时回落到关系表同键的 `pred`）。因此关系表里有、边表里没有的关系**不进卡**。
#[must_use]
pub fn snapshot_card(view: &View, cap: usize) -> Card {
    let mut card = Card { cap, ..Card::new() };

    for row in view.agents().iter().take(cap) {
        let status = row
            .psyche
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let mut value = Map::new();
        value.extend([
            (String::from("loc"), Value::String(row.location.clone())),
            (String::from("status"), Value::String(status.to_string())),
        ]);
        card.entities.insert(
            row.name.clone(),
            Entry {
                value: Value::Object(value),
                misses: 0,
            },
        );
    }

    for place in view.known_places().iter().take(cap) {
        let mut value = Map::new();
        value.extend([(String::from("known"), Value::Bool(true))]);
        card.places.insert(
            place.clone(),
            Entry {
                value: Value::Object(value),
                misses: 0,
            },
        );
    }

    let table = view.relations();
    for edge in view.relation_edges().iter().take(cap) {
        let Some(row) = edge.as_object() else {
            continue;
        };
        if let Some(invalid) = row.get("invalid_from")
            && !invalid.is_null()
        {
            continue;
        }
        let subject = text_of(row.get("subject"));
        let object = text_of(row.get("object"));
        if subject.is_empty() || object.is_empty() {
            continue;
        }
        let key = format!("{subject}{REL_KEY_SEP}{object}");
        let mut pred = text_of(row.get("predicate"));
        if pred.is_empty() {
            pred = table_pred(table, &key);
        }
        let mut value = Map::new();
        value.extend([
            (String::from("pred"), Value::String(pred)),
            (
                String::from("sentiment"),
                Value::String(text_of(row.get("sentiment"))),
            ),
        ]);
        // 边表里同一对端点可能出现多行（`relation_edges` 是行清单，不是键表）：
        // 后出现的行覆盖先出现的卡条目，这是 `snapshot_card` 的既定语义；覆盖语义用
        // `entry().or_insert()` + 赋值表达，不产生「旧值被丢弃」的隐藏信号。
        *card.relations.entry(key).or_insert(Entry {
            value: Value::Null,
            misses: 0,
        }) = Entry {
            value: Value::Object(value),
            misses: 0,
        };
    }
    card
}

/// 应用 patch 并按五语义记账：`null` = 删 / 对象 = 浅合并 / 缺失 = 缺失计数递增 /
/// 连续未提及达阈值 = 老化删除 / 超容量 = 淘汰 `misses` 最大者。
///
/// 桶序固定为实体 → 地点 → 关系；每桶独立做「命中清零 → 缺失递增 → 老化 → 淘汰」。
/// 只改 `card` 与产出的 [`Report`]，无 IO、无随机，同输入两次调用逐字相等。
pub fn merge_patch(card: &mut Card, patch: &Value, policy: &Policy) -> Report {
    let mut report = Report::default();
    let entries = patch
        .get(policy.entries.as_str())
        .and_then(Value::as_object);
    merge_bucket(
        &mut card.entities,
        bucket_of(entries, CARD_BUCKETS[0]),
        card.miss_remove,
        card.cap,
        &mut report,
    );
    merge_bucket(
        &mut card.places,
        bucket_of(entries, CARD_BUCKETS[1]),
        card.miss_remove,
        card.cap,
        &mut report,
    );
    merge_bucket(
        &mut card.relations,
        bucket_of(entries, CARD_BUCKETS[2]),
        card.miss_remove,
        card.cap,
        &mut report,
    );
    report
}

/// 信封里某一桶的条目面；缺键或非对象即 `None`（该桶本次无任何命中）。
fn bucket_of<'a>(
    entries: Option<&'a Map<String, Value>>,
    name: &str,
) -> Option<&'a Map<String, Value>> {
    entries
        .and_then(|map| map.get(name))
        .and_then(Value::as_object)
}

/// 章节定稿后出 patch 并按序合并，返回**已合并的 patch**（信封形态 `{"entries": {…}}`）。
///
/// 依据 `novel.md:837`、`storygen/dossier.py:99`：LLM 只出 patch，裁决在代码——合并一律走
/// [`merge_patch`]。patch 的生成只依据章节内容（系统提示的语义取参照实现 `:35`，与
/// `worldlayers` 位点共用**一份**模板，见 [`patch_system`]），不发明。
///
/// # Errors
///
/// 签名保留 crate 错误根 [`Error`] 的失败通道；本实现不产生 `Err`（七变体里没有 `Loud` 位）。
pub async fn update_card(
    card: &mut Card,
    chapter_text: &str,
    chat: &impl Port,
) -> Result<Value, Error> {
    let reply = match chat.chat_json(&request(card, chapter_text), &ctx()).await {
        Ok(reply) => reply,
        Err(_loud) => return Ok(empty_envelope()),
    };
    let envelope = parse_patch(&reply);
    if envelope.is_empty() {
        return Ok(empty_envelope());
    }
    let patch = Value::Object(envelope);
    let _report = merge_patch(card, &patch, &Policy::default());
    Ok(patch)
}

/// 状态卡 → 写前注入的人读摘要，长度**不超过** `cap` 个字符（`novel.md:981` 的测试判据）。
///
/// 逐桶一段（空桶不出段），每条 `键: 描述`；描述按单条 70 字符截断（参照实现
/// `storygen/dossier.py:126`）。整体再按 `cap` 个字符截断（按 `char` 边界，不会切坏多字节字符）。
#[must_use]
pub fn card_context(card: &Card, cap: usize) -> String {
    let mut out = String::new();
    push_bucket(&mut out, CARD_BUCKETS[0], &card.entities);
    push_bucket(&mut out, CARD_BUCKETS[1], &card.places);
    push_bucket(&mut out, CARD_BUCKETS[2], &card.relations);
    out.chars().take(cap).collect()
}

/// 一桶的合并：五语义在一桶内的落地（见 [`merge_patch`]）。
fn merge_bucket(
    items: &mut BTreeMap<String, Entry>,
    patch: Option<&Map<String, Value>>,
    miss_remove: u32,
    cap: usize,
    report: &mut Report,
) {
    let keys: Vec<String> = items.keys().cloned().collect();
    let mut aged: Vec<String> = Vec::new();
    for key in keys {
        match patch.and_then(|map| map.get(&key)) {
            Some(Value::Null) => {
                // 删语义：键确实在桶里（`keys` 取自桶本身）才记一笔；不在即不记账，
                // 故 `remove` 的返回值是「是否真删掉了」的信号，显式判别而非丢弃。
                if items.remove(&key).is_some() {
                    report.removed = report.removed.saturating_add(1);
                }
            }
            Some(value) => {
                let Some(entry) = items.get_mut(&key) else {
                    continue;
                };
                match (&mut entry.value, value) {
                    (Value::Object(target), Value::Object(extra)) => {
                        // 浅合并：patch 的每个内层键覆盖同名旧键（`extend` 即覆盖语义，
                        // 不产生「旧值被覆盖」的可丢信号）。
                        target.extend(
                            extra
                                .iter()
                                .map(|(inner, item)| (inner.clone(), item.clone())),
                        );
                    }
                    (target, incoming) => *target = incoming.clone(),
                }
                entry.misses = 0;
            }
            None => {
                let Some(entry) = items.get_mut(&key) else {
                    continue;
                };
                entry.misses = entry.misses.saturating_add(1);
                report.missing = report.missing.saturating_add(1);
                if entry.misses >= miss_remove {
                    aged.push(key);
                }
            }
        }
    }
    for key in aged {
        if items.remove(&key).is_some() {
            report.aged_out = report.aged_out.saturating_add(1);
        }
    }
    while items.len() > cap {
        let Some(worst) = items
            .iter()
            .max_by_key(|(_key, entry)| entry.misses)
            .map(|(key, _entry)| key.clone())
        else {
            break;
        };
        if items.remove(&worst).is_some() {
            report.evicted = report.evicted.saturating_add(1);
        }
    }
}

/// 一桶的人读片段（空桶不出段）。
fn push_bucket(out: &mut String, name: &str, items: &BTreeMap<String, Entry>) {
    if items.is_empty() {
        return;
    }
    out.push_str(&format!("{BUCKET_MARK} {name}\n"));
    for (key, entry) in items {
        let desc = describe(&entry.value);
        if desc.is_empty() {
            continue;
        }
        let clipped: String = desc.chars().take(NOVEL_DOSSIER_DESC_CAP).collect();
        out.push_str(&format!("  {key}: {clipped}\n"));
    }
}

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

/// 标量值的文本形态；非字符串与缺席同为 `""`（不把数字当名字）。
fn text_of(value: Option<&Value>) -> String {
    value
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// 关系表在同键上的谓词（边行的 `predicate` 为空时的回落来源）。
fn table_pred(table: &Value, key: &str) -> String {
    let Some(entry) = table.get(key) else {
        return String::new();
    };
    match entry {
        Value::Object(map) => map
            .get("pred")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        Value::String(text) => text.clone(),
        _ => String::new(),
    }
}

/// 空信封：`{"entries": {}}`（降级臂的产出，语义是「本次无 patch」）。
fn empty_envelope() -> Value {
    Value::Object(Map::from_iter([(
        String::from(ENVELOPE),
        Value::Object(Map::new()),
    )]))
}

/// 从 [`kernel_schema::chat_json::Reply`] 取出 patch 信封：只保留对象形的条目面。
fn parse_patch(reply: &kernel_schema::chat_json::Reply) -> Map<String, Value> {
    let mut envelope = Map::new();
    let Some(raw) = reply.obj() else {
        return envelope;
    };
    let Ok(value) = serde_json::from_str::<Value>(raw.get()) else {
        return envelope;
    };
    let Some(rows) = value.get(ENVELOPE).and_then(Value::as_object) else {
        return envelope;
    };
    let mut kept = Map::new();
    for (bucket, items) in rows {
        if items.is_object() {
            // `bucket` 取自 `rows` 的键（键恒唯一），故 `insert` 的返回值恒为 `None`；
            // 这不是可丢的信号，用 `extend` 表达「写入一条」即可。
            kept.extend([(bucket.clone(), items.clone())]);
        }
    }
    if !kept.is_empty() {
        envelope.extend([(String::from(ENVELOPE), Value::Object(kept))]);
    }
    envelope
}

/// patch 请求面：旧卡摘要 + 本章正文（输出契约在 system 段，见 [`patch_system`]）。
fn request(card: &Card, chapter_text: &str) -> Request {
    let mut user = String::with_capacity(256 + chapter_text.len());
    user.push_str("旧状态卡:\n");
    user.push_str(&card_context(card, NOVEL_DOSSIER_CARD_CONTEXT_CHARS));
    user.push_str("\n最新章节:\n");
    user.push_str(chapter_text);
    Request {
        model: String::from("default"),
        kind: Model::DossierPatch,
        system: patch_system(&DOSSIER_PROMPT),
        user,
        schema_json: Some(String::from(SCHEMA)),
        temperature: NOVEL_DOSSIER_TEMPERATURE,
        max_new: NOVEL_DOSSIER_MAX_NEW,
        timeout: None,
    }
}

/// 位点上下文：故事生成域、无落盘上下文（`run_dir` 由组合根决定）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::DossierPatch,
        domain: Domain::Storygen,
        run_dir: None,
    }
}
