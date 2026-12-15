//! 大纲模板树：精神分析状态快照、模板闸、真数据打分、链选型与章节槽位填充。
//!
//! 错误面：**本模块不持错误枚举**——`Error::BadTemplate { key }` 的唯一定义处在
//! [`crate::template_runtime`]（`01-契约与错误面.md:197`）；本模块的越界情形经该错误面承载
//! （`novel.md:219`）。六个 `pub fn` 的返回型按 `novel.md:214-217` 的逐字签名，均不返回
//! `Result`；模板库不可用时以「空树 / 空链 + 违例清单」表达，不 panic。
//!
//! - [`psycho_state`] 的蓄积 / 信任取自角色画像的既有字段（`psyche.accumulation` /
//!   `psyche.libido_supply` 与 `psyche.narcissistic_supply` 的较小者），防御层级取自
//!   `defense_level` 的单一映射表——参照实现从 `sim.drives` 的 `Drive` 派生
//!   （`storygen/template_outline.py:52` 起），而重写版 `narrative_sim::drives::Drive`
//!   的字段面只有 `needs` / `pad` / `plan`（`crates/narrative_sim/src/drives.rs`），
//!   没有力比多 / 自恋供给，故按画像字段取同量。
//! - [`score_templates`] 的返回值是 `Vec<(Vec<String>, Value)>`（`novel.md:216` 逐字），
//!   参照实现的分值是 `(命中数, 语料支撑数)` 二元组（`storygen/template_outline.py:123`）；
//!   故二元组按两串十进制文本承载（`[命中数, 支撑数]`），顺序即排序键序。

use std::collections::BTreeMap;

// 本模块只 `use`，不得就地定义。定义点与文档正文见 `kernel_schema::tuning`。
use kernel_schema::tuning::TRUST_FLOOR;
use serde_json::{Map, Value};

use crate::plot_chain;

/// 章字典里随章进提示词的模板字段（全部来自模板自身，不再加工；
/// `storygen/template_outline.py:35` 的 `_TPL_FIELDS` 前五项）。
///
/// 私有：五键是参照实现的既有语义（`novel.md:212`），但规格没有把它列为公开面，故不导出。
const FIELDS: [&str; 5] = ["signature", "shape", "slots", "entry_state", "exit_state"];

/// 链的主角：角色表里第一个带 psyche 画像的人，退而取首个具名者（参照
/// `storygen/template_outline.py:42`）。
///
/// 角色表路径是 `d.dissection.characters`；没有可用角色时返回空对象（参照实现的空字典 `{}`）。
#[must_use]
pub fn main_character(d: &Value) -> Value {
    let empty = Value::Object(Map::new());
    let Some(characters) = d
        .get("dissection")
        .and_then(|dissection| dissection.get("characters"))
        .and_then(Value::as_array)
    else {
        return empty;
    };
    let named: Vec<&Value> = characters
        .iter()
        .filter(|candidate| has_name(candidate))
        .collect();
    if let Some(with_psyche) = named
        .iter()
        .copied()
        .find(|candidate| has_psyche(candidate))
    {
        return with_psyche.clone();
    }
    named.first().copied().cloned().unwrap_or(empty)
}

/// 角色 → 精神分析状态快照（蓄积 / 信任 / 防御），供 [`template_gate`] 与开卷连续性闸消费
/// （参照 `storygen/template_outline.py:52`）。
///
/// `name` 为空时返回空快照（闸会据此跳过，不误报）。键面同参照实现：`name` /
/// `psyche_present` / `persona_category` / `behavior_templates` / `defenses_filled` /
/// `accumulation` / `trust` / `trust_floor` / `defense` / `defense_level` / `note`。
/// 其中 `persona_category` / `behavior_templates` / `defenses_filled` 在重写版没有
/// 对应来源（参照实现的 `persona_templates` 模块不在 `novel` 的依赖面内），保持空值。
#[must_use]
pub fn psycho_state(char: &Value) -> Value {
    let name = char.get("name").and_then(Value::as_str).unwrap_or_default();
    let psyche = char.get("psyche");
    let defenses = defense_names(char);
    let top = defenses.first().cloned().unwrap_or_default();
    let mut state = Map::new();
    state.insert("name".to_owned(), Value::String(name.to_owned()));
    state.insert("psyche_present".to_owned(), Value::Bool(psyche.is_some()));
    state.insert("persona_category".to_owned(), Value::String(String::new()));
    state.insert("behavior_templates".to_owned(), Value::Array(Vec::new()));
    state.insert("defenses_filled".to_owned(), Value::Array(Vec::new()));
    state.insert(
        "accumulation".to_owned(),
        number(snapshot_accumulation(char)),
    );
    state.insert("trust".to_owned(), number(snapshot_trust(char)));
    state.insert("trust_floor".to_owned(), number(TRUST_FLOOR));
    state.insert("defense".to_owned(), Value::String(top.clone()));
    state.insert("defense_level".to_owned(), number(defense_level(&top)));
    state.insert("defenses".to_owned(), string_array(defenses));
    state.insert("note".to_owned(), Value::String(snapshot_note(char)));
    Value::Object(state)
}

/// 模板**入场**过精神分析闸（参照 `storygen/template_outline.py:100`）：返回违例清单，
/// 空表即通过。
///
/// 判的是角色画像层面的两件事（选型期就能判）：
///
/// - 循环段（经典母题要反复成立）需要联结供给——`trust` 低于 `trust_floor` 即立不住；
/// - 危机段（直接释放）要求角色够得着行为化——主防御层级高于危机段所需即 OOC。
///
/// 无可判角色（`name` 为空）时不假装判过：返回空清单，只按结构拼接。
/// 纯函数：同一（模板, 状态）两次调用返回值逐字相等。
#[must_use]
pub fn template_gate(tpl: &Value, state: &Value) -> Vec<String> {
    let need = plot_chain::psycho_requirements(tpl);
    let mut violations: Vec<String> = Vec::new();
    if text_of(state, "name").is_empty() {
        return violations;
    }
    let motif = text_of(tpl, "motif");
    let label = if motif.is_empty() {
        text_of(tpl, "signature")
    } else {
        motif
    };
    let trust = number_of(state, "trust");
    let trust_floor = number_of(state, "trust_floor");
    if flag_of(&need, "trust") && trust < trust_floor {
        violations.push(format!(
            "信任匮乏({trust} < {trust_floor}): 循环段({label})立不住"
        ));
    }
    let level = number_of(state, "defense_level");
    let defense_max = number_of(&need, "defense_max");
    if flag_of(&need, "discharge") && level > defense_max {
        let defense = text_of(state, "defense");
        let shown = if defense.is_empty() {
            String::from("?")
        } else {
            defense
        };
        violations.push(format!(
            "防御层级{level}({shown}) > 危机段所需{defense_max}: 不会行为化(OOC)"
        ));
    }
    violations
}

/// 打分排序（参照 `storygen/template_outline.py:123`）：**只用真数据**——本书事件触发词与模板
/// `example_triggers` 的重合数，同分时按模板的语料支撑数 `n` 排；再同分按签名升序。
///
/// 返回 `Vec<(Vec<String>, Value)>`（`novel.md:216` 逐字签名），二元组的第一项是两串十进制
/// 文本 `[命中数, 支撑数]`，顺序即排序键序（降序）。
#[must_use]
pub fn score_templates(anchors: &[Value], tpls: &[Value]) -> Vec<(Vec<String>, Value)> {
    let mut triggers: BTreeMap<String, u64> = BTreeMap::new();
    for anchor in anchors {
        let event = anchor
            .get("event")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if event.is_empty() {
            continue;
        }
        *triggers.entry(event.to_owned()).or_insert(0) += 1;
    }
    let mut scored: Vec<(Vec<String>, Value)> = tpls
        .iter()
        .map(|tpl| {
            let hits = template_hits(tpl, &triggers);
            let support = tpl.get("n").and_then(Value::as_u64).unwrap_or(0);
            (vec![hits.to_string(), support.to_string()], tpl.clone())
        })
        .collect();
    scored.sort_by(|left, right| {
        let left_key = (parse_count(&left.0, 0), parse_count(&left.0, 1));
        let right_key = (parse_count(&right.0, 0), parse_count(&right.0, 1));
        right_key
            .cmp(&left_key)
            .then_with(|| signature_of(&left.1).cmp(&signature_of(&right.1)))
    });
    scored
}

/// 选一条 `n` 段的模板链（参照 `storygen/template_outline.py:135`）：过闸的模板 → 按真数据
/// 打分 → 逐段按拼接三法则拼接。
///
/// 返回 `{"valid": bool, "keys": [..], "chain": [..], "junctions": [..],
/// "violations": [..], "gated_out": [..]}`。模板不足时给**短链**（`keys` 短于 `n`），
/// 短链本身仍按三法则校验，不越界、不 panic。
#[must_use]
pub fn select_chain(anchors: &[Value], n: usize, character: Option<&Value>) -> Value {
    let tpls = match plot_chain::load_templates() {
        Ok(tpls) => tpls,
        Err(err) => {
            return chain_report(
                false,
                Vec::new(),
                Vec::new(),
                vec![format!("模板库不可用: {err}")],
                Vec::new(),
            );
        }
    };
    if tpls.is_empty() {
        return chain_report(
            false,
            Vec::new(),
            Vec::new(),
            vec![String::from("模板库为空: templates/plot.json 里没有模板")],
            Vec::new(),
        );
    }
    let state = psycho_state(character.unwrap_or(&Value::Null));
    let scored = score_templates(anchors, &tpls);
    let mut pool: Vec<Value> = Vec::new();
    let mut gated_out: Vec<String> = Vec::new();
    let mut first_violation = String::new();
    for (_, tpl) in scored {
        let violations = template_gate(&tpl, &state);
        if violations.is_empty() {
            pool.push(tpl);
            continue;
        }
        if first_violation.is_empty()
            && let Some(first) = violations.first()
        {
            first_violation.clone_from(first);
        }
        gated_out.push(signature_of(&tpl));
    }
    if pool.is_empty() {
        let reason = if first_violation.is_empty() {
            String::from("无模板过精神分析闸")
        } else {
            format!(
                "无模板过精神分析闸({} 个被排除): {first_violation}",
                gated_out.len()
            )
        };
        return chain_report(false, Vec::new(), Vec::new(), vec![reason], gated_out);
    }
    let steps = n.max(1);
    let mut keys: Vec<String> = Vec::with_capacity(steps);
    for index in 0..steps {
        let last = keys
            .last()
            .and_then(|key| plot_chain::find_template(key, Some(tpls.as_slice())));
        let candidate = pool
            .iter()
            .find(|tpl| fits(tpl, last.as_ref(), &keys, index, steps, &pool));
        let Some(tpl) = candidate else {
            // 池内模板互不衔接：给短链（已选段保留），不硬凑。
            break;
        };
        keys.push(signature_of(tpl));
    }
    if keys.is_empty() {
        return chain_report(
            false,
            Vec::new(),
            Vec::new(),
            vec![String::from("模板链一段都拼不起来(池内模板互不衔接)")],
            gated_out,
        );
    }
    let report = plot_chain::validate_chain(&keys, Some(tpls.as_slice()));
    let violations = match report.get("violations") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    };
    let valid = report
        .get("valid")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let chain = report
        .get("chain")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let junctions = report
        .get("junctions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let mut out = chain_report(valid, keys, chain, violations, gated_out);
    if let Value::Object(map) = &mut out {
        map.insert("junctions".to_owned(), Value::Array(junctions));
    }
    out
}

/// 大纲段接线总入口（参照 `storygen/template_outline.py:266`）：模板链选型 → 槽位填充 →
/// 连接段简报 → 衔接断言交给质量运行时闸。
///
/// 返回 `{"outline": .., "chain": <plot_chain 报告 + keys/gated_out/states>}`。
/// 库空 / 无模板过闸 / 链断 ⇒ **不阻塞生成**（容错教义），但 `chain.valid` 为假且
/// `violations` 写明原因（不静默）。
#[must_use]
pub fn build_outline(outline: &Value, anchors: &[Value], d: &Value) -> Value {
    let chapters: Vec<Value> = outline
        .get("chapters")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let character = main_character(d);
    let state = psycho_state(&character);
    let mut result = Map::new();
    result.insert("outline".to_owned(), outline.clone());
    if chapters.is_empty() {
        let chain = chain_report(
            false,
            Vec::new(),
            Vec::new(),
            vec![String::from("大纲没有章")],
            Vec::new(),
        );
        result.insert("chain".to_owned(), chain);
        return Value::Object(result);
    }
    let mut chain = select_chain(anchors, chapters.len(), Some(&character));
    if let Value::Object(map) = &mut chain {
        let name = text_of(&state, "name");
        let mut states = Map::new();
        if !name.is_empty() {
            states.insert(name, state.clone());
        }
        map.insert("states".to_owned(), Value::Object(states));
    }
    let valid = chain.get("valid").and_then(Value::as_bool).unwrap_or(false);
    let keys: Vec<String> = chain
        .get("keys")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    if !valid || keys.is_empty() {
        result.insert("chain".to_owned(), chain);
        return Value::Object(result);
    }
    let tpls = match plot_chain::load_templates() {
        Ok(tpls) => tpls,
        Err(err) => {
            // 链已选中但模板库此刻读不到：把失败写进报告面并返回（不静默吞成空表）。
            if let Value::Object(map) = &mut chain {
                map.insert("valid".to_owned(), Value::Bool(false));
                map.insert(
                    "violations".to_owned(),
                    Value::Array(vec![Value::String(format!("模板库不可用: {err}"))]),
                );
            }
            result.insert("chain".to_owned(), chain);
            return Value::Object(result);
        }
    };
    let chain_tpls: Vec<Value> = keys
        .iter()
        .filter_map(|key| plot_chain::find_template(key, Some(tpls.as_slice())))
        .collect();
    let junctions = chain
        .get("junctions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let filled = fill_slots(&chapters, &chain_tpls, &junctions, &text_of(&state, "name"));
    let mut tree = match outline {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    tree.insert("chapters".to_owned(), Value::Array(filled));
    let mut summary = Map::new();
    summary.insert(
        "keys".to_owned(),
        Value::Array(keys.iter().map(|key| Value::String(key.clone())).collect()),
    );
    summary.insert("junctions".to_owned(), Value::Array(junctions));
    summary.insert("角色".to_owned(), Value::String(text_of(&state, "name")));
    tree.insert("模板链".to_owned(), Value::Object(summary));
    result.insert("outline".to_owned(), Value::Object(tree));
    result.insert("chain".to_owned(), chain);
    Value::Object(result)
}

/// 模板自带的五个字段 + 槽位序号 + 触发样例（参照 `storygen/template_outline.py:215`
/// 的 `_tpl_slot`；私有，不进 crate 根白名单）。
fn tpl_slot(tpl: &Value, position: usize, total: usize) -> Value {
    let mut slot = Map::new();
    for field in FIELDS {
        if let Some(value) = tpl.get(field)
            && !value.is_null()
        {
            slot.insert(field.to_owned(), value.clone());
        }
    }
    // 槽位序号是「第几段/共几段」（参照实现 `f"{pos}/{total}"`）。
    let position_text = format!("{position}/{total}");
    slot.insert("槽位".to_owned(), Value::String(position_text));
    let triggers: Vec<Value> = tpl
        .get("example_triggers")
        .and_then(Value::as_array)
        .map(|items| items.iter().take(4).cloned().collect())
        .unwrap_or_default();
    slot.insert("触发样例".to_owned(), Value::Array(triggers));
    Value::Object(slot)
}

/// 槽位填充 + 连接段插入（参照 `storygen/template_outline.py:225` 的 `fill_slots`）。
///
/// 链与章一一对应（链长取自章数）；拼接处需要过渡时，在开启下一段的那一章**前面**插过渡章。
/// 链比章短时，余章不贴模板（不硬凑）。章号是最终章号（从 1 起连续）。
fn fill_slots(chapters: &[Value], chain: &[Value], junctions: &[Value], pov: &str) -> Vec<Value> {
    let total = chain.len();
    let mut out: Vec<Value> = Vec::with_capacity(chapters.len() + junctions.len());
    for (index, chapter) in chapters.iter().enumerate() {
        let Some(tpl) = chain.get(index) else {
            out.push(chapter.clone());
            continue;
        };
        let junction = index
            .checked_sub(1)
            .and_then(|previous| junctions.get(previous));
        if let Some(junction) = junction
            && junction.get("bridge").and_then(Value::as_bool) == Some(true)
            && let Some(brief) = junction.get("brief")
            && !brief.is_null()
        {
            out.push(connector_chapter(
                brief,
                if pov.is_empty() {
                    chapter
                        .get("pov")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                } else {
                    pov
                },
                0,
            ));
        }
        let mut filled = match chapter {
            Value::Object(map) => map.clone(),
            _ => Map::new(),
        };
        filled.insert("剧情模板".to_owned(), tpl_slot(tpl, index + 1, total));
        if let Some(junction) = junction {
            let mut join = Map::new();
            join.insert("角色".to_owned(), Value::String(pov.to_owned()));
            join.insert(
                "带入".to_owned(),
                junction.get("carry_in").cloned().unwrap_or(Value::Null),
            );
            join.insert(
                "要求".to_owned(),
                junction.get("need").cloned().unwrap_or(Value::Null),
            );
            filled.insert("精神分析衔接".to_owned(), Value::Object(join));
            if let Some(brief) = junction.get("brief")
                && !brief.is_null()
            {
                filled.insert("连接段简报".to_owned(), brief.clone());
            }
        }
        out.push(Value::Object(filled));
    }
    for (index, chapter) in out.iter_mut().enumerate() {
        if let Value::Object(map) = chapter {
            let number = u64::try_from(index).unwrap_or(u64::MAX).saturating_add(1);
            map.insert("no".to_owned(), Value::from(number));
        }
    }
    out
}

/// 连接段（过渡幕）章（参照 `storygen/template_outline.py:239` 的 `connector_chapter`）：
/// 内容交给 AI 推演，但张力走向 / 心理连续性作为硬约束进简报。`beats` 留空——拍形由 AI 写
/// （空列表让张力形状校验明说不可判，而不是拿假拍凑形状）。
fn connector_chapter(brief: &Value, pov: &str, number: u64) -> Value {
    let from_signature = brief
        .get("from")
        .and_then(|from| from.get("signature"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let to_signature = brief
        .get("to")
        .and_then(|to| to.get("signature"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let to_state = brief
        .get("to")
        .and_then(|to| to.get("state"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let from_state = brief
        .get("from")
        .and_then(|from| from.get("state"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut chapter = Map::new();
    chapter.insert("no".to_owned(), Value::from(number));
    chapter.insert("kind".to_owned(), Value::String(String::from("connector")));
    chapter.insert(
        "title".to_owned(),
        Value::String(format!("过渡: {from_signature}→{to_signature}")),
    );
    chapter.insert("pov".to_owned(), Value::String(pov.to_owned()));
    chapter.insert("conflict".to_owned(), Value::String(text_of(brief, "task")));
    chapter.insert(
        "events".to_owned(),
        Value::Array(
            brief
                .get("constraints")
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default(),
        ),
    );
    chapter.insert("beats".to_owned(), Value::Array(Vec::new()));
    chapter.insert("连接段简报".to_owned(), brief.clone());
    chapter.insert(
        "hook".to_owned(),
        Value::String(format!("把 {from_state} 交棒到 {to_state}({to_signature})")),
    );
    Value::Object(chapter)
}

/// 候选是否可放在第 `index` 段（参照 `storygen/template_outline.py:176` 的 `_fits`）。
///
/// - 法则①：与上一段状态衔接（[`plot_chain::validate_transition`] 无违例）；
/// - 法则②：同签名连续重复只允许 `insertable` 且 ≤2 次；
/// - 末段不得终止于危机（链不能悬而不决）；
/// - 非末段还要留得下接得住自己的下一段，否则链会中途断掉。
fn fits(
    tpl: &Value,
    last: Option<&Value>,
    keys: &[String],
    index: usize,
    steps: usize,
    pool: &[Value],
) -> bool {
    if let Some(last) = last
        && !plot_chain::validate_transition(last, tpl).is_empty()
    {
        return false;
    }
    if !repeat_ok(keys, tpl) {
        return false;
    }
    let exit_state = text_of(tpl, "exit_state");
    if index.saturating_add(1) == steps {
        return exit_state != "危机";
    }
    pool.iter().any(|candidate| {
        plot_chain::validate_transition(tpl, candidate).is_empty()
            && text_of(candidate, "exit_state") != "危机"
    })
}

/// 同签名连续重复：只允许 `insertable`（经典循环）且 ≤2 次（参照
/// `storygen/template_outline.py:194` 的 `_repeat_ok`）。
fn repeat_ok(keys: &[String], tpl: &Value) -> bool {
    let signature = signature_of(tpl);
    match keys.last() {
        Some(last) if last == &signature => flag_of(tpl, "insertable") && trailing_run(keys) < 2,
        _ => true,
    }
}

/// 末尾连续同签名个数（`keys` 已含最后一段，返回 `n` 表示再拼一次会成 `n + 1` 段；
/// 参照 `storygen/template_outline.py:202` 的 `_trailing_run`）。
fn trailing_run(keys: &[String]) -> usize {
    let Some(last) = keys.last() else {
        return 0;
    };
    keys.iter().rev().take_while(|key| *key == last).count()
}

/// 整链报告对象（`valid` / `keys` / `chain` / `junctions` / `violations` / `gated_out`）。
fn chain_report(
    valid: bool,
    keys: Vec<String>,
    chain: Vec<Value>,
    violations: Vec<String>,
    gated_out: Vec<String>,
) -> Value {
    let mut out = Map::new();
    out.insert("valid".to_owned(), Value::Bool(valid));
    out.insert(
        "keys".to_owned(),
        Value::Array(keys.into_iter().map(Value::String).collect()),
    );
    out.insert("chain".to_owned(), Value::Array(chain));
    out.insert("junctions".to_owned(), Value::Array(Vec::new()));
    out.insert(
        "violations".to_owned(),
        Value::Array(violations.into_iter().map(Value::String).collect()),
    );
    out.insert(
        "gated_out".to_owned(),
        Value::Array(gated_out.into_iter().map(Value::String).collect()),
    );
    Value::Object(out)
}

/// 模板触发词命中数：模板 `example_triggers` 里出现在锚点触发词表中的项，按其出现次数累计。
fn template_hits(tpl: &Value, triggers: &BTreeMap<String, u64>) -> u64 {
    let Some(items) = tpl.get("example_triggers").and_then(Value::as_array) else {
        return 0;
    };
    items
        .iter()
        .filter_map(Value::as_str)
        .filter_map(|trigger| triggers.get(trigger))
        .fold(0_u64, |sum, count| sum.saturating_add(*count))
}

/// 读打分二元组的第 `index` 项（解析失败取 0；只用于排序比较）。
fn parse_count(parts: &[String], index: usize) -> u64 {
    parts
        .get(index)
        .and_then(|text| text.parse::<u64>().ok())
        .unwrap_or(0)
}

/// 角色是否有具名字段（`name` 非空即算具名者）。
fn has_name(character: &Value) -> bool {
    character
        .get("name")
        .and_then(Value::as_str)
        .is_some_and(|name| !name.is_empty())
}

/// 角色是否带 psyche 画像（非空对象）。
fn has_psyche(character: &Value) -> bool {
    match character.get("psyche") {
        Some(Value::Object(map)) => !map.is_empty(),
        Some(Value::Null) | None => false,
        Some(_) => true,
    }
}

/// 角色画像里的防御机制名（`psyche.freud.defenses[].mechanism`，参照
/// `storygen/template_outline.py:66` 的同一读法）。
fn defense_names(character: &Value) -> Vec<String> {
    let Some(defenses) = character
        .get("psyche")
        .and_then(|psyche| psyche.get("freud"))
        .and_then(|freud| freud.get("defenses"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    defenses
        .iter()
        .filter_map(|item| item.get("mechanism").and_then(Value::as_str))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// 防御机制的 DMRS 层级映射（参照实现的 `sim/lexicon.DEFENSE_LEVELS` 既有档位；
/// 重写版 `narrative_sim` 尚未落该表，故在此取一份单一映射，表外取 `4`＝未判）。
fn defense_level(mechanism: &str) -> f64 {
    match mechanism {
        "行动化" | "退行" | "躯体化" => 1.0,
        "投射" | "否认" => 3.0,
        "压抑" | "理智化" => 6.0,
        "升华" | "幽默" | "利他" => 7.0,
        _ => 4.0,
    }
}

/// 快照的蓄积量：画像里 `psyche.accumulation`（`0..=1`）优先，缺省取 `0`。
fn snapshot_accumulation(character: &Value) -> f64 {
    character
        .get("psyche")
        .and_then(|psyche| psyche.get("accumulation"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0)
        .clamp(0.0, 1.0)
}

/// 快照的信任量：力比多供给与自恋供给的较小者（参照
/// `storygen/template_outline.py:81`）；二者缺一即取 `0`。
fn snapshot_trust(character: &Value) -> f64 {
    let psyche = character.get("psyche");
    let libido = psyche
        .and_then(|psyche| psyche.get("libido_supply"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    let narcissistic = psyche
        .and_then(|psyche| psyche.get("narcissistic_supply"))
        .and_then(Value::as_f64)
        .unwrap_or(0.0);
    libido.min(narcissistic).clamp(0.0, 1.0)
}

/// 快照的注记（参照实现的 `Drive.note()`；重写版无驱力对象，故以画像里的既有文本承载）。
fn snapshot_note(character: &Value) -> String {
    let name = character
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let note = character
        .get("psyche")
        .and_then(|psyche| psyche.get("note"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    if note.is_empty() {
        format!("{name}: 画像在场")
    } else {
        format!("{name}: {note}")
    }
}

/// 模板签名（缺省空串）。
fn signature_of(tpl: &Value) -> String {
    tpl.get("signature")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 字符串字段（缺省空串）。
fn text_of(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// 数值字段（缺省 `0.0`）。
fn number_of(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// 布尔字段（缺省 `false`）。
fn flag_of(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

/// `f64` → JSON 数值（非有限值落 `Null`）。
fn number(raw: f64) -> Value {
    serde_json::Number::from_f64(raw).map_or(Value::Null, Value::Number)
}

/// 字符串列表 → JSON 数组。
fn string_array(items: Vec<String>) -> Value {
    Value::Array(items.into_iter().map(Value::String).collect())
}
