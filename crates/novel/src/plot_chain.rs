//! 剧情模板树与拼接校验：模板查询、拼接三法则、心理需求派生、枢纽断言与连接段简报。
//!
//! 两条结构纪律：
//!
//! 1. **本模块不另立错误枚举**：模板键面越界复用 [`crate::template_runtime::Error`] 的
//!    `BadTemplate { key }`（`01-契约与错误面.md:197` 是唯一定义处，`:140` 的「错误枚举只
//!    定义一次」禁止本模块再定义一份同形枚举）。
//! 2. **剧情条目以 `serde_json::Value` 承载**：三组键（签名 / 状态 / 张力）与心理需求不另立
//!    类型面（`novel.md:240`）。
//!
//! 待定精度：本模块 `accumulation_of` 的返回型按 `novel.md:319` 的**逐字签名**取 `f64`
//! （规划 brief 里写作 `f32`，但签名块是契约面且 `serde_json` 的数值面本就是 `f64`，
//! 故以签名块为准，避免一次无谓的窄化转换）。算术全程在 `f64` 上做，不做 `as` 截断。

use kernel_schema::tuning::NOVEL_PLOT_CHAIN_MAX_REPEAT;
use serde_json::{Map, Value};

use crate::template_runtime::{self, Error};

/// 状态兼容表：前置 `exit_state` → 允许的后置 `entry_state`（参照 `storygen/plot_chain.py:22`）。
///
/// 危机 → 危机 只在后段 `insertable` 时成立（升级型循环），由 [`validate_transition`] 的
/// 第二条判定查；表里保留 `危机` 是它的前提。
fn compatible(prev_exit: &str) -> &'static [&'static str] {
    match prev_exit {
        "平" => &["平", "谜面", "危机"],
        "谜面" => &["真相", "危机", "谜面"],
        "危机" => &["真相", "平", "危机"],
        "真相" => &["谜面", "平", "危机"],
        // 表外状态按「平」处理（参照实现 `_COMPAT.get(pe, {"平"})` 的缺省臂）。
        _ => &["平"],
    }
}

/// 张力峰值状态名（参照 `_PEAK`，`storygen/plot_chain.py:29`）。
const PEAK: &str = "危机";

/// 叙事状态 → DMRS 防御层级档（参照 `_DEF_LEVEL`，`storygen/plot_chain.py:33`）。
///
/// 层级本身取自 `narrative_sim` 的既有档位；这里只做四个叙事状态到档位的单一映射，
/// 不再有第二张数值表。表外状态取 `5`（参照实现的缺省臂）。
fn defense_level(state: &str) -> f64 {
    match state {
        "平" => 5.0,
        "谜面" => 5.0,
        "危机" => 2.0,
        "真相" => 6.0,
        _ => 5.0,
    }
}

/// 模板自带张力档（1–4）→ 蓄积下限（参照 `_TENSION_ACC`，`storygen/plot_chain.py:35`）。
fn tension_accumulation(tension: i64) -> f64 {
    match tension {
        1 => 0.25,
        2 => 0.5,
        3 => 0.75,
        4 => 1.0,
        // 表外张力档取最低档（参照实现 `_TENSION_ACC.get(.., 0.25)`）。
        _ => 0.25,
    }
}

/// 读剧情模板库（参照 `storygen/plot_chain.py:41`）。
///
/// 取库走 [`crate::template_runtime::load`]（与模板库运行时同一读面、同一错误面）；
/// 返回剧情节的 `templates` 数组。库不可用 / 键面越界 ⇒ `Error::BadTemplate { key }`。
pub fn load_templates() -> Result<Vec<Value>, Error> {
    let plot = template_runtime::load_section("plot")?;
    Ok(template_runtime::plot_templates_of(&plot))
}

/// 按签名或形状查模板（参照 `storygen/plot_chain.py:49`）。
///
/// `templates` 为 `None` 时现读剧情模板库；读库失败即 `None`（查询面不承载错误面）。
/// 匹配口径：`signature` 或 `shape` 等于 `key`。
#[must_use]
pub fn find_template(key: &str, templates: Option<&[Value]>) -> Option<Value> {
    match templates {
        Some(tpls) => find_in(key, tpls),
        // 查询面返回 `Option`：读库失败即「查不到」，不 panic、不上抛。
        None => match load_templates() {
            Ok(tpls) => find_in(key, &tpls),
            Err(_) => None,
        },
    }
}

/// 两模板拼接校验（参照 `storygen/plot_chain.py:57`）：返回违例清单，空表即可拼。
///
/// 两条判定：状态不衔接；危机后无收束且后段非可插入循环（张力连续爆）。
/// 纯函数：同一对 `(prev, nxt)` 两次调用返回逐字相等的清单。
#[must_use]
pub fn validate_transition(prev: &Value, nxt: &Value) -> Vec<String> {
    let prev_exit = state_of(prev, "exit_state");
    let next_entry = state_of(nxt, "entry_state");
    let mut violations: Vec<String> = Vec::new();
    let compatible_states = compatible(&prev_exit);
    if !compatible_states.contains(&next_entry.as_str()) {
        violations.push(format!("状态不衔接: {prev_exit}→{next_entry}"));
    }
    if prev_exit == PEAK && next_entry == PEAK && !flag_of(nxt, "insertable") {
        violations.push(String::from("危机后无收束且后段非可插入循环(张力连续爆)"));
    }
    violations
}

/// 整条链校验（参照 `storygen/plot_chain.py:68`）：逐段衔接 + 危机后必收束 +
/// 可插入循环连续 ≤2 + 链条不得终止于危机。
///
/// 返回 `{"valid": bool, "violations": [..], "chain": [..], "junctions": [..]}`；
/// 模板不存在时 `violations` 含缺键名、`chain` 与 `junctions` 为空。
/// 链的边序判定用 `array_windows::<2>()`，零手写下标。
#[must_use]
pub fn validate_chain(keys: &[String], templates: Option<&[Value]>) -> Value {
    match templates {
        Some(tpls) => chain_of(keys, tpls),
        None => match load_templates() {
            Ok(tpls) => chain_of(keys, &tpls),
            Err(err) => library_error(err),
        },
    }
}

/// 整链校验的值面实现：`tpls` 已由调用方取好（注入或现读）。
fn chain_of(keys: &[String], tpls: &[Value]) -> Value {
    let mut chain: Vec<Value> = Vec::with_capacity(keys.len());
    let mut missing: Vec<String> = Vec::new();
    for key in keys {
        match find_in(key, tpls) {
            Some(tpl) => chain.push(tpl),
            None => missing.push(key.clone()),
        }
    }
    if !missing.is_empty() {
        let mut out = Map::new();
        out.insert("valid".to_owned(), Value::Bool(false));
        out.insert(
            "violations".to_owned(),
            Value::Array(vec![Value::String(format!("模板不存在: {missing:?}"))]),
        );
        out.insert("chain".to_owned(), Value::Array(Vec::new()));
        out.insert("junctions".to_owned(), Value::Array(Vec::new()));
        return Value::Object(out);
    }
    let mut violations: Vec<String> = Vec::new();
    let mut repeat: u32 = 1;
    for pair in chain.array_windows::<2>() {
        let prev = &pair[0];
        let nxt = &pair[1];
        let prev_signature = signature_of(prev);
        let next_signature = signature_of(nxt);
        if prev_signature == next_signature {
            if flag_of(nxt, "insertable") {
                repeat = repeat.saturating_add(1);
                if repeat > NOVEL_PLOT_CHAIN_MAX_REPEAT {
                    violations.push(format!("可插入循环连续 >2 次: {next_signature}"));
                }
            } else {
                violations.push(format!("同签名重复且不可插入: {next_signature}"));
            }
        } else {
            repeat = 1;
        }
        for item in validate_transition(prev, nxt) {
            violations.push(format!("[{prev_signature}→{next_signature}] {item}"));
        }
        // 收尾规则在循环外判定（见下）；循环内只做衔接与重复。
    }
    if let Some(last) = chain.last()
        && state_of(last, "exit_state") == PEAK
    {
        violations.push(String::from("链条终止于危机(悬而不决)——需收束段或标注分卷"));
    }
    let valid = violations.is_empty();
    let mut out = Map::new();
    out.insert("valid".to_owned(), Value::Bool(valid));
    out.insert(
        "violations".to_owned(),
        Value::Array(violations.into_iter().map(Value::String).collect()),
    );
    out.insert(
        "chain".to_owned(),
        Value::Array(chain.iter().map(chain_row).collect()),
    );
    out.insert(
        "junctions".to_owned(),
        Value::Array(junction_assertions(&chain)),
    );
    Value::Object(out)
}

/// 模板自带张力档 → 蓄积量（参照 `storygen/plot_chain.py:107`）。
///
/// `_TENSION_ACC` 的唯一入口：下限与「带入量」是同一个量。缺省 / 越界张力档取最低档。
#[must_use]
pub fn accumulation_of(tpl: &Value) -> f64 {
    tension_accumulation(tension_of(tpl))
}

/// 模板 → 进入该段的精神分析要求（参照 `storygen/plot_chain.py:112`）。
///
/// 五个键只从模板自有字段派生，不另造数值表：
///
/// - `discharge`：入口或出口是危机段（直接释放）；
/// - `accumulation_min`：燃料下限，即 [`accumulation_of`]；
/// - `trust`：循环段（`insertable`）靠联结供给反复成立；
/// - `defense_max`：入口与出口两端的**更原始**那一档（危机段要角色够得着行为化）；
/// - `tension` / `entry_state` / `exit_state`：模板自带值，原样带出。
#[must_use]
pub fn psycho_requirements(tpl: &Value) -> Value {
    let entry = state_of(tpl, "entry_state");
    let exit = state_of(tpl, "exit_state");
    let discharge = entry == PEAK || exit == PEAK;
    let defense_max = defense_level(&entry).min(defense_level(&exit));
    let mut out = Map::new();
    out.insert("discharge".to_owned(), Value::Bool(discharge));
    out.insert(
        "accumulation_min".to_owned(),
        number_value(accumulation_of(tpl)),
    );
    out.insert("trust".to_owned(), Value::Bool(flag_of(tpl, "insertable")));
    out.insert("defense_max".to_owned(), number_value(defense_max));
    out.insert(
        "tension".to_owned(),
        tpl.get("tension_exit").cloned().unwrap_or(Value::Null),
    );
    out.insert("entry_state".to_owned(), Value::String(entry));
    out.insert("exit_state".to_owned(), Value::String(exit));
    Value::Object(out)
}

/// 拼接处断言（参照 `storygen/plot_chain.py:131`）：上一段的结局（蓄积 / 防御 / 张力）
/// 带入下一段，由质量运行时的精神分析闸消费。
///
/// 需要 AI 连接段（过渡幕）的拼接处一并产出 `connector_brief` 简报：状态不同
/// （平→危机 / 危机→平 …）或上一段收在高张力（`>= 3`）时，中间的过渡交给 AI 推演。
/// 相邻判定用 `array_windows::<2>()`，零手写下标。
#[must_use]
pub fn junction_assertions(chain: &[Value]) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for (index, pair) in chain.array_windows::<2>().enumerate() {
        let prev = &pair[0];
        let nxt = &pair[1];
        let prev_tension = tension_of(prev);
        let bridge =
            state_of(prev, "exit_state") != state_of(nxt, "entry_state") || prev_tension >= 3;
        let mut carry_in = Map::new();
        carry_in.insert(
            "accumulation".to_owned(),
            number_value(accumulation_of(prev)),
        );
        carry_in.insert(
            "defense_level".to_owned(),
            number_value(defense_level(&state_of(prev, "exit_state"))),
        );
        carry_in.insert(
            "exit_state".to_owned(),
            Value::String(state_of(prev, "exit_state")),
        );
        carry_in.insert("tension".to_owned(), Value::from(prev_tension));
        let mut row = Map::new();
        // `at` 是拼接处的后段下标（参照实现的 `i`，1 起）。
        row.insert(
            "at".to_owned(),
            Value::from(u32::try_from(index).unwrap_or(u32::MAX).saturating_add(1)),
        );
        row.insert("from".to_owned(), signature_value(prev));
        row.insert("to".to_owned(), signature_value(nxt));
        row.insert("carry_in".to_owned(), Value::Object(carry_in));
        row.insert("need".to_owned(), psycho_requirements(nxt));
        row.insert("bridge".to_owned(), Value::Bool(bridge));
        row.insert(
            "brief".to_owned(),
            if bridge {
                connector_brief(prev, nxt)
            } else {
                Value::Null
            },
        );
        out.push(Value::Object(row));
    }
    out
}

/// 拼接建议（参照 `storygen/plot_chain.py:156`）：与前一模板兼容的候选里取语料支撑数最高者。
///
/// 无候选（前模板不存在 / 库里没有可接的模板）⇒ `None`，不 panic。
/// 危机出口时只保留收束段（真相 / 平）或可插入循环，与参照实现的过滤一致。
#[must_use]
pub fn suggest_next(prev_key: &str, templates: Option<&[Value]>) -> Option<String> {
    match templates {
        Some(tpls) => suggest_in(prev_key, tpls),
        None => match load_templates() {
            Ok(tpls) => suggest_in(prev_key, &tpls),
            Err(_) => None,
        },
    }
}

/// 拼接建议的值面实现：`tpls` 已由调用方取好（注入或现读）。
fn suggest_in(prev_key: &str, tpls: &[Value]) -> Option<String> {
    let prev = find_in(prev_key, tpls)?;
    let at_peak = state_of(&prev, "exit_state") == PEAK;
    let mut candidates: Vec<&Value> = tpls
        .iter()
        .filter(|tpl| signature_of(tpl) != signature_of(&prev))
        .filter(|tpl| validate_transition(&prev, tpl).is_empty())
        .filter(|tpl| {
            !at_peak
                || matches!(state_of(tpl, "exit_state").as_str(), "真相" | "平")
                || flag_of(tpl, "insertable")
        })
        .collect();
    // 语料支撑数降序；同分取先出现的（稳定排序，确定性）。
    candidates.sort_by(|a, b| {
        let left = a.get("n").and_then(Value::as_i64).unwrap_or(0);
        let right = b.get("n").and_then(Value::as_i64).unwrap_or(0);
        right.cmp(&left)
    });
    candidates
        .first()
        .map(|tpl| signature_of(tpl))
        .filter(|key| !key.is_empty())
}

/// AI 连接段简报（参照 `storygen/plot_chain.py:176`）：模板间的过渡剧情交给 AI 推演，
/// 但张力走向与心理连续性作为硬约束写进简报（模板可控、连接段自由）。
#[must_use]
pub fn connector_brief(prev: &Value, nxt: &Value) -> Value {
    let from_tension = tension_of(prev);
    let to_tension = nxt
        .get("entry_tension")
        .and_then(Value::as_i64)
        .or_else(|| nxt.get("tension_exit").and_then(Value::as_i64))
        .unwrap_or(1);
    let cooling = if to_tension < from_tension {
        "(需先降温再蓄势)"
    } else {
        "(可保持或升温)"
    };
    let mut from = Map::new();
    from.insert("signature".to_owned(), signature_value(prev));
    from.insert(
        "state".to_owned(),
        Value::String(state_of(prev, "exit_state")),
    );
    from.insert("tension".to_owned(), Value::from(from_tension));
    let mut to = Map::new();
    to.insert("signature".to_owned(), signature_value(nxt));
    to.insert(
        "state".to_owned(),
        Value::String(state_of(nxt, "entry_state")),
    );
    to.insert("tension".to_owned(), Value::from(to_tension));
    let constraints = vec![
        Value::String(format!(
            "张力从 {from_tension} 过渡到 {to_tension}{cooling}"
        )),
        Value::String(String::from(
            "承接上一段的结局状态(人物位置/心理蓄积/未决事项)",
        )),
        Value::String(String::from("为下一段的入场状态铺垫动机")),
    ];
    let mut out = Map::new();
    out.insert(
        "task".to_owned(),
        Value::String(String::from(
            "写作两段剧情模板之间的连接场景(过渡章/过渡幕)",
        )),
    );
    out.insert("from".to_owned(), Value::Object(from));
    out.insert("to".to_owned(), Value::Object(to));
    out.insert("constraints".to_owned(), Value::Array(constraints));
    out.insert(
        "psycho_note".to_owned(),
        Value::String(String::from(
            "连接段同样过精神分析闸: 角色行为须符合其防御机制与蓄积状态",
        )),
    );
    Value::Object(out)
}

/// 在给定表里按签名或形状查模板。
fn find_in(key: &str, tpls: &[Value]) -> Option<Value> {
    tpls.iter()
        .find(|tpl| signature_of(tpl) == key || shape_of(tpl) == key)
        .cloned()
}

/// 链的一行摘要（参照实现的 `chain` 行面：签名 / 形状 / 入出状态 / 张力）。
fn chain_row(tpl: &Value) -> Value {
    let mut row = Map::new();
    row.insert("signature".to_owned(), signature_value(tpl));
    row.insert("shape".to_owned(), Value::String(shape_of(tpl)));
    row.insert("entry".to_owned(), option_string(tpl.get("entry_state")));
    row.insert("exit".to_owned(), option_string(tpl.get("exit_state")));
    row.insert(
        "tension".to_owned(),
        tpl.get("tension_exit").cloned().unwrap_or(Value::Null),
    );
    Value::Object(row)
}

/// 读库失败时的整链报告（`valid=false`，不 panic、不静默）。
fn library_error(err: Error) -> Value {
    let mut out = Map::new();
    out.insert("valid".to_owned(), Value::Bool(false));
    out.insert(
        "violations".to_owned(),
        Value::Array(vec![Value::String(format!("模板库不可用: {err}"))]),
    );
    out.insert("chain".to_owned(), Value::Array(Vec::new()));
    out.insert("junctions".to_owned(), Value::Array(Vec::new()));
    Value::Object(out)
}

/// 模板签名（缺省空串；空签名在 [`suggest_next`] 里被过滤掉）。
fn signature_of(tpl: &Value) -> String {
    tpl.get("signature")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 签名作为 JSON 值（缺省 `Null`）。
fn signature_value(tpl: &Value) -> Value {
    tpl.get("signature").cloned().unwrap_or(Value::Null)
}

/// 模板形状（缺省空串）。
fn shape_of(tpl: &Value) -> String {
    tpl.get("shape")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 状态字段（缺省「平」，与参照实现的 `get(.., "平")` 对齐）。
fn state_of(tpl: &Value, key: &str) -> String {
    match tpl.get(key).and_then(Value::as_str) {
        Some(state) if !state.is_empty() => state.to_owned(),
        _ => String::from("平"),
    }
}

/// 布尔字段（缺省 `false`）。
fn flag_of(tpl: &Value, key: &str) -> bool {
    tpl.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// 张力档（缺省 1）。
fn tension_of(tpl: &Value) -> i64 {
    tpl.get("tension_exit").and_then(Value::as_i64).unwrap_or(1)
}

/// `f64` → JSON 数值（`serde_json` 的 `Value::from` 从 `f64` 构造，非有限值落 `Null`）。
fn number_value(raw: f64) -> Value {
    serde_json::Number::from_f64(raw).map_or(Value::Null, Value::Number)
}

/// 可选字符串字段：`Null` 保持 `Null`，字符串原样。
fn option_string(value: Option<&Value>) -> Value {
    value.cloned().unwrap_or(Value::Null)
}
