//! 画像增信：用心理配置的取值面补齐画像的既有键。
//!
//! 两条出口：
//!
//! - [`from_psyche`]：纯投影，零 LLM、零 IO（心理配置 → 画像八键）；
//! - [`augment`]：一次判定位点调用（[`SITE`] = `construction.persona_patch`），
//!   把心理配置里画像缺的内容补齐。
//!
//! 降级：判定不可用 / 载荷坏 / 载荷带表外键 ⇒ 记账后返回**原画像**，不走 `Err`
//! （`05-涌现叙事与小说构造.md:496`），不新开错误枚举（`01-契约与错误面.md:156`）。
//!
//! 三段面逐字一致（宣告面 = 载荷面 = 下发面）：system prompt 列出的八个键
//! （[`request`]）、载荷 [`Patch`] 认的八个键、[`render`] 下发的八键现值三者是同一张
//! 键表——宣告了某个键而载荷不认，会让模型按提示返回的键被 `deny_unknown_fields` 拒收、
//! 把「结构漏键」记成「载荷坏」（同形对照 `personality_evolution.rs` 的三键三面一致）。

use core::fmt::Write as _;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Ctx, Kind, Request, Sink};
use kernel::schema::tuning::NARRATIVE_AGENT_PSYCHE_CONF_TEMPERATURE;
use serde::Deserialize;

use crate::persona::persona::Persona;
use crate::persona::persona_templates::Axis;
use crate::primitives::models::{Freud, Jung, Psyche};

/// 本模块的 LLM 位点：**画像补丁**位点（`construction.persona_patch`）。
///
/// 与 `crate::adapter::tasks::psyche` 的 `construction.psychoanalytic_screen` 是**两个任务**：
/// 本件给画像面的空键补值（回画像八键 patch，附带闭合 JSON Schema）；
/// 那件判正文与画像是否一致并归三类违例（回包 `{consistent, violations}`）。
/// 早前两者共用一个位点 ⇒ 同一位点两套互斥契约（本轮复评抓出的 blocking 项）。已拆开。
///
/// 位点闭集只在 `kernel::schema::consts`（`08-能力-底座与叙事侧.md:153-187`）；
/// 本模块不写位点字符串，落盘串经 [`Model::as_str`] 取得。
pub const SITE: Model = Model::PersonaPatch;

/// 请求侧模型名。
const MODEL: &str = "narrative-agent";

// 请求侧采样温度（`NARRATIVE_AGENT_PSYCHE_CONF_TEMPERATURE`）与生成上限
// （`NARRATIVE_AGENT_PSYCHE_CONF_MAX_NEW`）：数值单源在 `kernel::schema::tuning`

/// 心理配置 → 画像面：纯投影，零 LLM、零 IO。
///
/// 键面映射（八键逐字取 `01-契约与错误面.md:394`）：
///
/// - `freud.id` ← `psyche.freud.id`；`freud.core_conflict` ← `psyche.freud.core_conflict`；
///   `freud.defenses` ← 防御机制对的机制名（`psyche.freud.defenses` 的二元组首位）；
///   `freud.superego` ← 超我（空串 ⇒ `None`）；
/// - `jung.archetype` / `jung.individuation_stage` ← 对应字段；`jung.shadow` ← 阴影
///   （空串 ⇒ `None`）；
/// - `consistency_rules` ← `psyche.consistency_rules`。
///
/// 心理配置里没有画像八键之外的东西被带出：画像字段集恒为 8 键。
#[must_use]
pub fn from_psyche(psyche: &crate::primitives::models::Psyche) -> Persona {
    Persona {
        freud_id: psyche.freud.id.clone(),
        freud_core_conflict: psyche.freud.core_conflict.clone(),
        freud_defenses: psyche
            .freud
            .defenses
            .iter()
            .map(|(mechanism, _evidence)| mechanism.clone())
            .collect(),
        jung_archetype: psyche.jung.archetype.clone(),
        jung_individuation_stage: psyche.jung.individuation_stage.clone(),
        consistency_rules: psyche.consistency_rules.clone(),
        freud_superego: some_non_empty(&psyche.freud.superego),
        jung_shadow: some_non_empty(&psyche.jung.shadow),
    }
}

/// 从自由 JSON 值（如 `material_pack::Row.psyche`）安全解析 [`Psyche`]。
///
/// 必填字段（`freud.{id,core_conflict}`、`jung.{archetype,individuation_stage}`）缺失或
/// 任一字段类型不符时安全返回 `None`，不 panic。
#[must_use]
pub fn psyche_from_value(v: &serde_json::Value) -> Option<Psyche> {
    let root = v.as_object()?;
    let freud_obj = root.get("freud")?.as_object()?;
    let jung_obj = root.get("jung")?.as_object()?;

    let freud = Freud {
        id: required_str(freud_obj, "id")?,
        ego: optional_str(freud_obj, "ego")?,
        superego: optional_str(freud_obj, "superego")?,
        core_conflict: required_str(freud_obj, "core_conflict")?,
        defenses: optional_pairs(freud_obj, "defenses", "mechanism", "evidence")?,
    };
    let jung = Jung {
        archetype: required_str(jung_obj, "archetype")?,
        persona: optional_str(jung_obj, "persona")?,
        shadow: optional_str(jung_obj, "shadow")?,
        functions: optional_str_map(jung_obj, "functions")?,
        individuation_stage: required_str(jung_obj, "individuation_stage")?,
    };
    Some(Psyche {
        freud,
        jung,
        consistency_rules: optional_str_vec(root, "consistency_rules")?,
        ooc_risks: optional_str_vec(root, "ooc_risks")?,
        evidence: optional_pairs(root, "evidence", "quote", "interpretation")?,
        state: optional_str_map(root, "state")?,
        ooc_canon_suspend: optional_pairs(root, "ooc_canon_suspend", "evidence", "confidence")?,
    })
}

fn required_str(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    map.get(key)?.as_str().map(str::to_owned)
}

fn optional_str(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<String> {
    match map.get(key) {
        None | Some(serde_json::Value::Null) => Some(String::new()),
        Some(val) => val.as_str().map(str::to_owned),
    }
}

fn optional_str_vec(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<Vec<String>> {
    match map.get(key) {
        None | Some(serde_json::Value::Null) => Some(Vec::new()),
        Some(val) => {
            let items = val.as_array()?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(item.as_str()?.to_owned());
            }
            Some(out)
        }
    }
}

fn optional_str_map(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
) -> Option<std::collections::BTreeMap<String, String>> {
    match map.get(key) {
        None | Some(serde_json::Value::Null) => Some(std::collections::BTreeMap::new()),
        Some(val) => {
            let obj = val.as_object()?;
            let mut out = std::collections::BTreeMap::new();
            for (k, v) in obj {
                out.insert(k.clone(), v.as_str()?.to_owned());
            }
            Some(out)
        }
    }
}

fn optional_pairs(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    first_key: &str,
    second_key: &str,
) -> Option<Vec<(String, String)>> {
    match map.get(key) {
        None | Some(serde_json::Value::Null) => Some(Vec::new()),
        Some(val) => {
            let items = val.as_array()?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                if let Some(arr) = item.as_array() {
                    if arr.len() != 2 {
                        return None;
                    }
                    out.push((arr[0].as_str()?.to_owned(), arr[1].as_str()?.to_owned()));
                } else if let Some(obj) = item.as_object() {
                    let first = obj.get(first_key)?.as_str()?.to_owned();
                    let second = obj.get(second_key)?.as_str()?.to_owned();
                    out.push((first, second));
                } else {
                    let text = item.as_str()?;
                    out.push((text.to_owned(), String::new()));
                }
            }
            Some(out)
        }
    }
}

/// 空串 / 纯空白 ⇒ `None`（画像的两个可选键缺省即 `None`）。
fn some_non_empty(text: &str) -> Option<String> {
    if text.trim().is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

/// 画像增信：一次判定位点调用，用心理配置补齐画像的**空值**键。
pub async fn augment(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    psyche: &crate::primitives::models::Psyche,
) -> Persona {
    let req = request(persona, psyche);
    match crate::persona::construction::judge::<Patch>(port, &req).await {
        Ok(patch) => merge(persona, &patch),
        Err(error) => {
            let mut note = String::from("画像增信降级：判定失败，画像保持原值（");
            // 格式化进已有 `String`，不产生中间 `String`；`fmt::Write` 不失败。
            let _ = write!(note, "{error}）");
            let _ = crate::adapter::degrade::degrade_with(
                sink,
                Kind::MaterialPackPsycheUnavailable,
                ctx(),
                &note,
            ); // 已申报 §11.16.9 #6
            persona.clone()
        }
    }
}

/// 增信载荷：只认画像八键，表外键一律拒收（`deny_unknown_fields`）。
///
/// 这一条是「增信不得新增画像字段」的落地：载荷带 `goals` / `needs` 一类画像面之外的键 ⇒
/// 反序列化失败 ⇒ 判定骨架给 `Cause::Malformed` ⇒ 降级并保持原画像。
///
/// 八键全员在此，缺一不可：system prompt 宣告的是同一张八键表
/// （见 [`request`]），少认一个键就会把模型按提示返回的合法键判成「载荷坏」。
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    /// `freud.id`。
    #[serde(rename = "freud.id", default)]
    freud_id: Option<String>,
    /// `freud.core_conflict`。
    #[serde(rename = "freud.core_conflict", default)]
    core_conflict: Option<String>,
    /// `freud.defenses`。
    #[serde(rename = "freud.defenses", default)]
    defenses: Option<Vec<String>>,
    /// `jung.archetype`。
    #[serde(rename = "jung.archetype", default)]
    archetype: Option<String>,
    /// `jung.individuation_stage`。
    #[serde(rename = "jung.individuation_stage", default)]
    stage: Option<String>,
    /// `freud.superego`。
    #[serde(rename = "freud.superego", default)]
    superego: Option<String>,
    /// `jung.shadow`。
    #[serde(rename = "jung.shadow", default)]
    shadow: Option<String>,
    /// `consistency_rules`。
    #[serde(default)]
    consistency_rules: Option<Vec<String>>,
}

/// 合并：只补空值，不覆盖已有取值；画像字段集不增不减。
fn merge(persona: &Persona, patch: &Patch) -> Persona {
    let mut out = persona.clone();
    if out.freud_id.trim().is_empty()
        && let Some(value) = patch.freud_id.as_deref()
        && !value.trim().is_empty()
    {
        out.freud_id = String::from(value);
    }
    if out.freud_core_conflict.trim().is_empty()
        && let Some(value) = patch.core_conflict.as_deref()
        && !value.trim().is_empty()
    {
        out.freud_core_conflict = String::from(value);
    }
    if out.freud_defenses.is_empty()
        && let Some(values) = patch.defenses.as_deref()
        && !values.is_empty()
    {
        out.freud_defenses = values.to_vec();
    }
    if out.jung_archetype.trim().is_empty()
        && let Some(value) = patch.archetype.as_deref()
        && !value.trim().is_empty()
    {
        out.jung_archetype = String::from(value);
    }
    if out.jung_individuation_stage.trim().is_empty()
        && let Some(value) = patch.stage.as_deref()
        && !value.trim().is_empty()
    {
        out.jung_individuation_stage = String::from(value);
    }
    if out.freud_superego.is_none()
        && let Some(value) = patch.superego.as_deref()
        && !value.trim().is_empty()
    {
        out.freud_superego = Some(String::from(value));
    }
    if out.jung_shadow.is_none()
        && let Some(value) = patch.shadow.as_deref()
        && !value.trim().is_empty()
    {
        out.jung_shadow = Some(String::from(value));
    }
    if out.consistency_rules.is_empty()
        && let Some(values) = patch.consistency_rules.as_deref()
        && !values.is_empty()
    {
        out.consistency_rules = values.to_vec();
    }
    out
}

/// 降级上下文：位点 / 叙事域 / 无落盘上下文。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: SITE,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// `construction.persona_patch` 位点的 JSON Schema（与 [`Patch`] 严格同源）。
pub(crate) const SCHEMA: &str = r#"{"type":"object","required":[],"properties":{"freud.id":{"type":"string"},"freud.core_conflict":{"type":"string"},"freud.defenses":{"type":"array","items":{"type":"string"}},"freud.superego":{"type":"string"},"jung.archetype":{"type":"string"},"jung.individuation_stage":{"type":"string"},"jung.shadow":{"type":"string"},"consistency_rules":{"type":"array","items":{"type":"string"}}},"additionalProperties":false}"#;

/// 请求面：载荷是画像八键现值 + 心理配置的证据面。
fn request(persona: &Persona, psyche: &crate::primitives::models::Psyche) -> Request {
    Request {
        model: String::from(MODEL),
        kind: SITE,
        system: String::from(
            "你是叙事侧的心理配置筛查器。只输出一个 JSON 对象，键只允许画像面的八个键 \
             （\"freud.id\" / \"freud.core_conflict\" / \"freud.defenses\" / \"freud.superego\" / \
             \"jung.archetype\" / \"jung.individuation_stage\" / \"jung.shadow\" / \
             \"consistency_rules\"），只补当前为空的键，已有取值的键省略，给出的值不得为空白串。\
             不输出任何解释。",
        ),
        user: render(persona, psyche),
        schema_json: Some(String::from(SCHEMA)),
        temperature: NARRATIVE_AGENT_PSYCHE_CONF_TEMPERATURE,
        timeout: None,
    }
}

/// 用户段：画像八键现值 + 心理配置的证据面。
fn render(persona: &Persona, psyche: &crate::primitives::models::Psyche) -> String {
    let mut out = String::with_capacity(384);
    let _ = writeln!(out, "画像现值：");
    let _ = writeln!(out, "{}={}", Axis::FreudId.key(), persona.freud_id);
    let _ = writeln!(
        out,
        "{}={}",
        Axis::FreudCoreConflict.key(),
        persona.freud_core_conflict
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::FreudDefenses.key(),
        persona.freud_defenses.join(" / ")
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::FreudSuperego.key(),
        persona.freud_superego.as_deref().unwrap_or("")
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::JungArchetype.key(),
        persona.jung_archetype
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::JungIndividuationStage.key(),
        persona.jung_individuation_stage
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::JungShadow.key(),
        persona.jung_shadow.as_deref().unwrap_or("")
    );
    let _ = writeln!(
        out,
        "{}={}",
        Axis::ConsistencyRules.key(),
        persona.consistency_rules.join(" / ")
    );
    let _ = writeln!(out, "心理配置证据：");
    for (quote, interpretation) in &psyche.evidence {
        let _ = writeln!(out, "原文：{quote}｜解读：{interpretation}");
    }
    for risk in &psyche.ooc_risks {
        let _ = writeln!(out, "越界风险：{risk}");
    }
    out
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use std::collections::BTreeMap;
    use std::future::Future;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    use crate::primitives::models::{Freud, Jung, Psyche};
    use kernel::schema::consts::Model;
    use kernel::schema::port::{Ask, Kind, Loud, Pending, Reply, Request, Sink};

    use super::{SITE, augment, from_psyche};
    use crate::persona::persona::Persona;

    /// 最小执行器：把 future 跑到就绪（不引第三方运行时）。
    fn block_on<F: Future>(future: F) -> F::Output {
        // 空唤醒器用标准库 `Waker::noop()`（1.99 稳定），不自写 `Wake` 实现。
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        let mut future = std::pin::pin!(future);
        loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(value) => return value,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    /// 假判定端口：恒答同一段文本；并记下被问到的位点。
    #[derive(Debug)]
    struct Fake {
        /// 应答文本。
        text: &'static str,
        /// 被问到的位点序列。
        seen: Mutex<Vec<Model>>,
    }

    impl Fake {
        /// 新夹具。
        fn new(text: &'static str) -> Self {
            Self {
                text,
                seen: Mutex::new(Vec::new()),
            }
        }

        /// 取走过的位点序列。
        fn seen(&self) -> Vec<Model> {
            self.seen
                .lock()
                .map(|held| held.clone())
                .unwrap_or_default()
        }
    }

    impl Ask for Fake {
        fn ask<'a>(&'a self, req: &'a Request) -> Pending<'a> {
            if let Ok(mut held) = self.seen.lock() {
                held.push(req.kind);
            }
            let text = self.text.to_string();
            Box::pin(async move { Ok(Reply { text }) })
        }
    }

    /// 记录型账本：只收降级 kind。
    #[derive(Debug, Default)]
    struct Recorder {
        /// 记下的降级 kind。
        kinds: Vec<Kind>,
    }

    impl Sink for Recorder {
        fn degrade(&mut self, kind: Kind, _ctx: kernel::schema::port::Ctx<'_>, _note: &str) {
            self.kinds.push(kind);
        }

        fn drop_item(&mut self, _kind: Kind, _ctx: kernel::schema::port::Ctx<'_>, _note: &str) {}

        fn tick(&mut self, _kind: Kind, _n: u64) {}

        fn fail(&mut self, kind: Kind, _ctx: kernel::schema::port::Ctx<'_>, note: &str) -> Loud {
            Loud {
                kind,
                note: note.to_string(),
            }
        }
    }

    /// 心理配置夹具：证据面非空，阴影与超我都是空串（画像侧应落 `None`）。
    fn psyche() -> Psyche {
        Psyche {
            freud: Freud {
                id: String::from("林"),
                ego: String::from("自我"),
                superego: String::new(),
                core_conflict: String::from("索取与自守"),
                defenses: vec![
                    (String::from("理智化"), String::from("把情绪讲成套话")),
                    (String::from("投射"), String::from("把自己的意图读进对方")),
                ],
            },
            jung: Jung {
                archetype: String::from("孤儿"),
                persona: String::from("可靠的长辈"),
                shadow: String::new(),
                functions: BTreeMap::new(),
                individuation_stage: String::from("分离"),
            },
            consistency_rules: vec![String::from("不轻信承诺")],
            ooc_risks: vec![String::from("被逼问时改口")],
            evidence: vec![(String::from("我不会再等了"), String::from("自守"))],
            state: BTreeMap::new(),
            ooc_canon_suspend: Vec::new(),
        }
    }

    /// 画像夹具：两个必填文本面为空（供增信补）。
    fn sparse_persona() -> Persona {
        Persona {
            freud_id: String::from("林"),
            freud_core_conflict: String::new(),
            freud_defenses: Vec::new(),
            jung_archetype: String::from("孤儿"),
            jung_individuation_stage: String::new(),
            consistency_rules: Vec::new(),
            freud_superego: None,
            jung_shadow: None,
        }
    }

    #[test]
    fn site_wire_is_persona_patch() {
        assert_eq!(SITE.as_str(), "construction.persona_patch");
    }

    #[test]
    fn from_psyche_omits_absent_optional_keys() {
        let persona = from_psyche(&psyche());
        assert_eq!(persona.freud_id, "林");
        assert_eq!(persona.freud_core_conflict, "索取与自守");
        assert_eq!(
            persona.freud_defenses,
            vec![String::from("理智化"), String::from("投射")]
        );
        assert_eq!(persona.jung_archetype, "孤儿");
        assert_eq!(persona.jung_individuation_stage, "分离");
        assert_eq!(persona.consistency_rules, vec![String::from("不轻信承诺")]);
        // 空串的可选键落 `None`，不落 `Some("")`。
        assert_eq!(persona.freud_superego, None);
        assert_eq!(persona.jung_shadow, None);
        // 两可选键 None → 序列化省略（skip 契约），恰为 6 必填键。
        let value = serde_json::to_value(&persona).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 6);
    }

    #[test]
    fn augment_fills_only_missing_keys() {
        // 长载荷拆成三段 `concat!`：单行 raw string 会超 100 列（E31），语义不变。
        let port = Fake::new(concat!(
            r#"{"freud.core_conflict":"索取与自守","#,
            r#""jung.individuation_stage":"整合","#,
            r#""jung.shadow":"报复心"}"#,
        ));
        let mut sink = Recorder::default();
        let persona = sparse_persona();
        let out = block_on(augment(&port, &mut sink, &persona, &psyche()));
        assert_eq!(port.seen(), vec![Model::PersonaPatch]);
        assert_eq!(out.freud_core_conflict, "索取与自守");
        assert_eq!(out.jung_individuation_stage, "整合");
        assert_eq!(out.jung_shadow.as_deref(), Some("报复心"));
        // 已有取值不被覆盖。
        assert_eq!(out.jung_archetype, "孤儿");
        assert_eq!(out.freud_id, "林");
        assert!(sink.kinds.is_empty(), "成功路径不记账");
        // 键数遵循 skip 契约：6 必填 + 本次填上的 jung.shadow；freud.superego 仍缺省不序列化。
        let value = serde_json::to_value(&out).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 7);
    }

    #[test]
    fn augment_fills_freud_id_when_only_that_key_returned() {
        // 宣告面 / 载荷面一致：system prompt 列了 `freud.id`，载荷必须认它。
        let port = Fake::new(r#"{"freud.id":"林"}"#);
        let mut sink = Recorder::default();
        let persona = Persona {
            freud_id: String::new(),
            ..sparse_persona()
        };
        let out = block_on(augment(&port, &mut sink, &persona, &psyche()));
        assert_eq!(out.freud_id, "林");
        assert!(sink.kinds.is_empty(), "只含 freud.id 的载荷不降级");
        // 增信不新增字段：两可选键仍缺省不序列化，恰为 6 必填键。
        let value = serde_json::to_value(&out).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 6);
    }

    #[test]
    fn augment_keeps_existing_values() {
        let port = Fake::new(r#"{"jung.archetype":"旅人","freud.core_conflict":"另一个"}"#);
        let mut sink = Recorder::default();
        let persona = Persona {
            freud_core_conflict: String::from("既有冲突"),
            ..sparse_persona()
        };
        let out = block_on(augment(&port, &mut sink, &persona, &psyche()));
        assert_eq!(out.freud_core_conflict, "既有冲突");
        assert_eq!(out.jung_archetype, "孤儿");
    }

    #[test]
    fn augment_degrades_on_unknown_key_payload() {
        let port = Fake::new(r#"{"goals":["活下去"]}"#);
        let mut sink = Recorder::default();
        let persona = sparse_persona();
        let out = block_on(augment(&port, &mut sink, &persona, &psyche()));
        // 表外键 ⇒ 反序列化拒收 ⇒ 降级 + 原画像。
        assert_eq!(
            serde_json::to_value(&out).unwrap(),
            serde_json::to_value(&persona).unwrap()
        );
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
    }

    #[test]
    fn augment_degrades_on_bad_payload() {
        let port = Fake::new("这不是 JSON");
        let mut sink = Recorder::default();
        let persona = sparse_persona();
        let out = block_on(augment(&port, &mut sink, &persona, &psyche()));
        assert_eq!(
            serde_json::to_value(&out).unwrap(),
            serde_json::to_value(&persona).unwrap()
        );
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
    }

    #[test]
    fn request_attaches_closed_eight_key_json_schema() {
        let req = super::request(&sparse_persona(), &psyche());
        let parsed: serde_json::Value =
            serde_json::from_str(req.schema_json.as_deref().unwrap()).unwrap();
        assert_eq!(parsed["type"], "object");
        assert_eq!(parsed["additionalProperties"], false);
        assert_eq!(parsed["required"], serde_json::json!([]));
        let props = parsed["properties"].as_object().unwrap();
        assert_eq!(props.len(), 8);
        for key in [
            "freud.id",
            "freud.core_conflict",
            "freud.defenses",
            "freud.superego",
            "jung.archetype",
            "jung.individuation_stage",
            "jung.shadow",
            "consistency_rules",
        ] {
            assert!(props.contains_key(key));
        }
    }

    #[test]
    fn psyche_from_value_parses_valid_and_rejects_malformed() {
        let valid = serde_json::json!({
            "freud": {
                "id": "林",
                "ego": "克制",
                "superego": "守信",
                "core_conflict": "索取与自守",
                "defenses": [
                    ["理智化", "讲套话"],
                    {"mechanism": "投射", "evidence": "疑人"},
                    "压抑"
                ]
            },
            "jung": {
                "archetype": "孤儿",
                "persona": "长辈",
                "shadow": "报复",
                "functions": {"dominant": "Ti"},
                "individuation_stage": "分离"
            },
            "consistency_rules": ["不轻信承诺"],
            "ooc_risks": ["盲从"],
            "evidence": [["不会再等", "自守"]],
            "state": {"mood": "警觉"},
            "ooc_canon_suspend": [{"evidence": "崩溃", "confidence": "0.8"}]
        });
        let parsed = super::psyche_from_value(&valid).unwrap();
        assert_eq!(parsed.freud.id, "林");
        assert_eq!(parsed.freud.defenses.len(), 3);
        assert_eq!(parsed.freud.defenses[2], ("压抑".to_owned(), String::new()));
        assert_eq!(
            parsed.jung.functions.get("dominant").map(String::as_str),
            Some("Ti")
        );
        assert_eq!(parsed.evidence.len(), 1);
        assert_eq!(parsed.ooc_canon_suspend.len(), 1);

        // Missing required keys or wrong types return None cleanly.
        assert!(super::psyche_from_value(&serde_json::json!(null)).is_none());
        assert!(super::psyche_from_value(&serde_json::json!({})).is_none());
        assert!(
            super::psyche_from_value(&serde_json::json!({
                "freud": {"id": "林"},
                "jung": {"archetype": "孤儿", "individuation_stage": "分离"}
            }))
            .is_none()
        );
        assert!(
            super::psyche_from_value(&serde_json::json!({
                "freud": {"id": "林", "core_conflict": "冲突"},
                "jung": {"archetype": "孤儿", "individuation_stage": "分离"},
                "consistency_rules": "should-be-array"
            }))
            .is_none()
        );
    }
}
