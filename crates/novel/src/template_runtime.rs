//! 模板库运行时：人格 / 剧情 / 世界三节模板的读取、最近原型匹配与精神分析闸裁决。
//!
//! 三条结构纪律：

use std::path::Path;

use kernel_schema::tuning::{
    NOVEL_TEMPLATE_ACCUMULATION_CAP, NOVEL_TEMPLATE_SUPPORTED_CAP, NOVEL_TEMPLATE_SUPPORTED_FULL,
};
use serde_json::{Map, Value};

/// 模板库所在的目录名（装配期常量；参照实现取 `CFG.data_dir / "templates"`，
/// `storygen/template_runtime.py:25`）。
///
/// 本模块从**进程工作目录**下的该目录取库（`novel` 不持数据根配置，数据根由组合根决定——
/// `02-crate与目标文件.md:354`）。
pub(crate) const DIR: &str = "templates";

/// 模板库的三节键名（人格 / 剧情 / 世界），与参照实现 `{"personality","plot","world"}`
/// 逐字对齐（`storygen/template_runtime.py:35-38`）。
pub(crate) const SECTIONS: [&str; 3] = ["personality", "plot", "world"];

/// 模板库运行时错误面：模板树键面越界（唯一定义处，`01-契约与错误面.md:197`）。
///
/// 闭集只有一个变体，不加 `#[non_exhaustive]`：新增变体要让每处 `match` 报错
/// （`01-契约与错误面.md:263-143`）。`key` 是越界 / 缺键的键名（节名，或 `<节名>.templates`）。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 模板库的某一节不可用：读失败 / 解析失败 / 非对象 / 缺 `templates` 键。
    #[error("模板键面越界: {key}")]
    BadTemplate {
        /// 越界或缺失的键名。
        key: String,
    },
}

/// 模板库是否可用：人格节至少有一条模板（参照 `storygen/template_runtime.py:45`）。
///
/// 模板库不可用（缺文件 / 缺键）时返回 `false`，不 panic、不上抛——调用方据此退回自由推演。
#[must_use]
pub fn available() -> bool {
    match load_section("personality") {
        Ok(section) => templates_of(&section).is_some_and(|tpls| !tpls.is_empty()),
        Err(_) => false,
    }
}

/// 取一次模板库：返回 `{"personality": {...}, "plot": {...}, "world": {...}}`
/// （参照 `storygen/template_runtime.py:30`）。
///
/// `force` 只表达「是否重新取一次模板库」的语义（`novel.md:308`）；本模块**不持缓存**，
/// 两条路径都是现读，故对同一模板库 `load(true)` 与 `load(false)` 的结果逐字相等。
///
/// 三节里任何一节读失败 / 解析失败 / 不是对象 / 缺 `templates` 键，即落
/// `Error::BadTemplate { key }`（`key` 为那一节的键名；缺 `templates` 键时为
/// `<节名>.templates`）——越界当场报，不静默吞成空库。
pub fn load(force: bool) -> Result<Value, Error> {
    let mut raw = Map::new();
    for section in SECTIONS {
        raw.insert(section.to_owned(), load_section(section)?);
    }
    load_of(force, &Value::Object(raw))
}

/// 读一节模板（`<DIR>/<section>.json`）并校验键面：读失败 / 解析失败 / 非对象 /
/// 缺 `templates` 键 ⇒ `Error::BadTemplate`。
///
/// 供 [`load`]（三节齐取）与 `plot_chain::load_templates`（只取剧情节）共用同一读面与同一
/// 错误面；本 crate 的只读调用点集中在此一处。
pub(crate) fn load_section(section: &str) -> Result<Value, Error> {
    let text = std::fs::read_to_string(Path::new(DIR).join(format!("{section}.json")))
        .map_err(|_| bad(section))?;
    section_of_text(section, &text)
}

/// 注入式取库：把一整个模板库值交给键面校验。
///
/// 这是 `novel.md:308` 落定段「取库由调用方注入的读取面完成」的落地点——[`load`] 先用自己的
/// 读取面把三节取成值，再交给本函数做键面校验与装配（`plot_chain::load_templates` 亦经同一
/// 校验路径取剧情节）。规格的公开取库入口只有 [`load`]（`novel.md:228` 的逐字签名无注入位），
/// 故本函数保持 crate 内可见，不增公开接口。
///
/// `force` 的语义与 [`load`] 相同（是否重新取一次模板库）；本模块不持缓存，故同一 `library`
/// 上 `force = true` 与 `force = false` 的返回值逐字相等。
///
/// 缺节 / 某节非对象 / 某节缺 `templates` 键，一律 `Error::BadTemplate { key }`
/// （`key` 为节名，缺 `templates` 时为 `<节名>.templates`）。
pub(crate) fn load_of(force: bool, library: &Value) -> Result<Value, Error> {
    // `force` 只是取库意图：本模块无缓存，两条路径都走同一次键面校验与装配。
    let _refresh = force;
    let mut lib = Map::new();
    for section in SECTIONS {
        let value = library.get(section).ok_or_else(|| bad(section))?;
        check_section(section, value)?;
        lib.insert(section.to_owned(), value.clone());
    }
    Ok(Value::Object(lib))
}

/// 按（原型, 主防御）部分匹配最近的人格模板，并把该书特有事实 `delta` 挂进 persona 骨架
/// （参照 `storygen/template_runtime.py:52` 的匹配与 `:75` 的 `persona_from_template`）。
///
/// 匹配规则逐条对齐参照实现：原型命中 +1、主防御命中 +1、高频模板微加分
/// `min(0.5, n / 40)`；得分严格高于当前最优才替换（同分取先出现的，确定性）。
/// 模板库不可用 / 无人格模板时返回 `serde_json::Value::Null`（「空」），不 panic。
#[must_use]
pub fn pick_personality(archetype: &str, top_defense: &str, delta: Option<&Value>) -> Value {
    // 只取人格节：别的节缺失不该让「最近原型」匹配失效（参照实现按节各取一次，
    // `storygen/template_runtime.py:52` 只读 `personality.templates`）。
    let Ok(section) = load_section("personality") else {
        return Value::Null;
    };
    personality_of(&section, archetype, top_defense, delta)
}

/// 取一条剧情结构模板：`shape_hint` 命中模板 `shape` 时取第一条命中，否则取第一条
/// （参照 `storygen/template_runtime.py:94`）。模板库不可用 / 无剧情模板返回 `None`。
#[must_use]
pub fn pick_plot(shape_hint: &str) -> Option<Value> {
    let Ok(section) = load_section("plot") else {
        return None;
    };
    plot_of(&section, shape_hint)
}

/// 取一个世界参数包：按 `world_type` 前缀匹配键名，`era` 非空时先取「前六字出现在键名里」
/// 的那一条，落空再退回纯前缀匹配（参照 `storygen/template_runtime.py:105`）。
///
/// `era` 的前六字按**字符**取（不按字节切片，中文不会切在半个字上）。模板库不可用 /
/// 无匹配返回 `None`。
#[must_use]
pub fn pick_world(world_type: &str, era: &str) -> Option<Value> {
    let Ok(section) = load_section("world") else {
        return None;
    };
    world_of(&section, world_type, era)
}

/// 模板角色的行动过精神分析闸（参照 `storygen/template_runtime.py:119`）。
///
/// 返回 `{"passed": bool, "violations": [..]}`；`state` 的四个键面逐字对齐参照实现：
/// `accumulation`（蓄积）/ `provoked`（被激惹）/ `trust_events`（信任事件数）/
/// `narcissistic_blow`（自恋受挫）。三条判定同参照实现：
///
/// - 闸写「攻击」而行动带攻击词、蓄积 `< 0.5`、且未被激惹 ⇒ 违例；
/// - 闸写「亲密」而行动带亲密词、信任事件 `< 1` ⇒ 违例；
/// - 闸写「自省」而行动带自省词、且未自恋受挫 ⇒ 违例。
///
/// 纯函数：同一（persona, action, state）两次调用返回值逐字相等。
#[must_use]
pub fn validate_action(persona: &Value, action: &str, state: &Value) -> Value {
    let gates: &[Value] = match persona.get("gates").and_then(Value::as_array) {
        Some(gates) => gates.as_slice(),
        None => &[],
    };
    let accumulation = number_of(state, "accumulation");
    let provoked = flag_of(state, "provoked");
    let trust = number_of(state, "trust_events");
    let blow = flag_of(state, "narcissistic_blow");
    let aggressive = contains_any(action, &ATTACK_WORDS);
    let intimate = contains_any(action, &INTIMATE_WORDS);
    let admit = contains_any(action, &ADMIT_WORDS);
    let mut violations: Vec<Value> = Vec::new();
    for gate in gates {
        let condition = gate.get("if").and_then(Value::as_str).unwrap_or_default();
        let then = gate.get("then").and_then(Value::as_str).unwrap_or_default();
        let hit = (condition.contains("攻击")
            && aggressive
            && accumulation < NOVEL_TEMPLATE_ACCUMULATION_CAP
            && !provoked)
            || (condition.contains("亲密") && intimate && trust < 1.0)
            || (condition.contains("自省") && admit && !blow);
        if hit {
            violations.push(Value::String(format!("{condition} → {then}")));
        }
    }
    let mut out = Map::new();
    out.insert("passed".to_owned(), Value::Bool(violations.is_empty()));
    out.insert("violations".to_owned(), Value::Array(violations));
    Value::Object(out)
}

/// 攻击类行动词（参照实现三组词表之一，`storygen/template_runtime.py:126`）。
const ATTACK_WORDS: [&str; 9] = [
    "攻击", "杀", "动手", "出手", "殴", "刺", "斩", "开枪", "爆发",
];

/// 亲密类行动词（`storygen/template_runtime.py:128`）。
const INTIMATE_WORDS: [&str; 4] = ["求助", "袒露", "亲密", "坦白"];

/// 自省类行动词（`storygen/template_runtime.py:129`）。
const ADMIT_WORDS: [&str; 3] = ["承认错误", "自省", "道歉"];

/// 解析一节模板文本并校验键面（`plot_chain` 复用同一处解析与同一份错误面）。
///
/// `section` 只用于诊断键名；文本必须是带 `templates` 键的 JSON 对象，
/// 否则 `Error::BadTemplate`（解析失败 ⇒ 节名；缺键 ⇒ `<节名>.templates`）。
pub(crate) fn section_of_text(section: &str, text: &str) -> Result<Value, Error> {
    let value: Value = serde_json::from_str(text).map_err(|_| bad(section))?;
    check_section(section, &value)?;
    Ok(value)
}

/// 校验一节模板的值面：必须是对象且带 `templates` 键。
fn check_section(section: &str, value: &Value) -> Result<(), Error> {
    if !value.is_object() {
        return Err(bad(section));
    }
    if value.get("templates").is_none() {
        return Err(bad(&format!("{section}.templates")));
    }
    Ok(())
}

/// 构造 `BadTemplate`（越界键名的唯一折叠处）。
fn bad(key: &str) -> Error {
    Error::BadTemplate {
        key: key.to_owned(),
    }
}

/// 人格节匹配（入参是人格节对象本身；供 [`pick_personality`] 使用）。
fn personality_of(
    section: &Value,
    archetype: &str,
    top_defense: &str,
    delta: Option<&Value>,
) -> Value {
    let Some(tpls) = templates_of(section) else {
        return Value::Null;
    };
    let mut best: Option<(f64, &Value)> = None;
    for tpl in tpls {
        let score = personality_score(tpl, archetype, top_defense);
        match best {
            Some((best_score, _)) if score <= best_score => {}
            _ => best = Some((score, tpl)),
        }
    }
    let Some((_, tpl)) = best else {
        return Value::Null;
    };
    persona_from_template(tpl, delta)
}

/// 剧情节取模板（入参是剧情节对象本身）。
fn plot_of(section: &Value, shape_hint: &str) -> Option<Value> {
    let tpls = templates_of(section)?;
    let first = tpls.first()?;
    if !shape_hint.is_empty()
        && let Some(hit) = tpls.iter().find(|tpl| {
            tpl.get("shape")
                .and_then(Value::as_str)
                .is_some_and(|shape| shape.contains(shape_hint))
        })
    {
        return Some(hit.clone());
    }
    Some(first.clone())
}

/// 世界节取参数包（入参是世界节对象本身，其 `templates` 是「键名 → 参数包」的对象）。
fn world_of(section: &Value, world_type: &str, era: &str) -> Option<Value> {
    let Value::Object(world) = section.get("templates")? else {
        return None;
    };
    let era_prefix: String = era.chars().take(6).collect();
    if !era_prefix.is_empty()
        && let Some((_, tpl)) = world
            .iter()
            .find(|(key, _)| key.starts_with(world_type) && key.contains(&era_prefix))
    {
        return Some(tpl.clone());
    }
    world
        .iter()
        .find(|(key, _)| key.starts_with(world_type))
        .map(|(_, tpl)| tpl.clone())
}

/// 取一节的 `templates` 数组（`personality` / `plot` 两节是数组；`world` 节是对象，见
/// [`world_of`]）。
fn templates_of(section: &Value) -> Option<&[Value]> {
    match section.get("templates")? {
        Value::Array(tpls) => Some(tpls.as_slice()),
        _ => None,
    }
}

/// 一节模板的 `templates` 数组（入参是该节对象本身，不是整库；`plot_chain` 复用同一解析与
/// 同一错误面）。
pub(crate) fn plot_templates_of(section: &Value) -> Vec<Value> {
    templates_of(section).map_or_else(Vec::new, <[Value]>::to_vec)
}

/// 人格模板打分：原型命中 +1、主防御命中 +1、高频模板微加分 `min(0.5, n / 40)`。
fn personality_score(tpl: &Value, archetype: &str, top_defense: &str) -> f64 {
    fn hit(got: &str, want: Option<&str>) -> f64 {
        if !got.is_empty() && want.is_some_and(|want| want == got) {
            1.0
        } else {
            0.0
        }
    }
    let field = |key: &str| tpl.get(key).and_then(Value::as_str);
    let supported = tpl.get("n").and_then(Value::as_f64).unwrap_or(0.0);
    hit(archetype, field("archetype"))
        + hit(top_defense, field("top_defense"))
        + (supported / NOVEL_TEMPLATE_SUPPORTED_FULL).min(NOVEL_TEMPLATE_SUPPORTED_CAP)
}

/// 模板 → persona 骨架（参照 `storygen/template_runtime.py:75` 的 `persona_from_template`）。
///
/// 六个键面同参照实现：`jung.archetype` / `defenses`（取 `defense_profile` 的前三个机制）/
/// `consistency_rules` / `ooc_risks` / `gates` / `source`；`delta` 存在时挂 `book_delta`
/// （该书特有事实，AI 只填这个）。
fn persona_from_template(tpl: &Value, delta: Option<&Value>) -> Value {
    let mut jung = Map::new();
    jung.insert(
        "archetype".to_owned(),
        tpl.get("archetype").cloned().unwrap_or(Value::Null),
    );
    let defenses: Vec<Value> = mechanisms(tpl)
        .into_iter()
        .take(3)
        .map(|mechanism| {
            let mut item = Map::new();
            item.insert("mechanism".to_owned(), Value::String(mechanism));
            Value::Object(item)
        })
        .collect();
    let key = tpl.get("key").and_then(Value::as_str).unwrap_or("?");
    let mut persona = Map::new();
    persona.insert("jung".to_owned(), Value::Object(jung));
    persona.insert("defenses".to_owned(), Value::Array(defenses));
    persona.insert(
        "consistency_rules".to_owned(),
        array_of(tpl, "consistency_rules"),
    );
    persona.insert("ooc_risks".to_owned(), array_of(tpl, "ooc_risks"));
    persona.insert("gates".to_owned(), array_of(tpl, "gates"));
    persona.insert(
        "source".to_owned(),
        Value::String(format!("template:{key}")),
    );
    if let Some(delta) = delta {
        persona.insert("book_delta".to_owned(), delta.clone());
    }
    Value::Object(persona)
}

/// `defense_profile` 的机制名（对象键序，稳定；缺省 / 类型不符给空表）。
fn mechanisms(tpl: &Value) -> Vec<String> {
    match tpl.get("defense_profile") {
        Some(Value::Object(map)) => map.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// 数组型字段：缺省 / 类型不符时给空数组（模板条目是开放结构，缺键不 panic）。
fn array_of(tpl: &Value, key: &str) -> Value {
    match tpl.get(key) {
        Some(value @ Value::Array(_)) => value.clone(),
        _ => Value::Array(Vec::new()),
    }
}

/// 数值字段读取：缺省 / 类型不符取 `0.0`。
fn number_of(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// 布尔字段读取：缺省 / 类型不符取 `false`。
fn flag_of(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 行动文本是否含词表里任一词。
fn contains_any(action: &str, words: &[&str]) -> bool {
    words.iter().any(|word| action.contains(word))
}
