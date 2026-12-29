//! 荣格四层演化：只改画像面 `jung.*` 三键的演化步。
//!
//! 位点：`Model::PersonalityReflect`（落盘串 `"personality.reflect"`，
//! `08-能力-底座与叙事侧.md:179`）。位点闭集只有 `kernel::schema::consts` 一张表
//! （`08-能力-底座与叙事侧.md:153-187`），本模块不写位点字符串。
//!
//! 派发：经 S3 同胞 [`crate::persona::construction::judge`]（同层 `use crate::persona::sibling::` 任意方向合法，
//! `00-实施总纲.md:429`；判定骨架唯一，`02-crate与目标文件.md:280`）。
//!
//! 降级：LLM 失败 / 解析失败一律记账后返回**未演化**的画像，不走 `Err`
//! （`05-涌现叙事与小说构造.md:496`「降级仍可返回的情形一律 `sink.degrade(..)`，不走 `Err`」），
//! 不新开错误枚举（`01-契约与错误面.md:156`）。

use core::fmt::Write as _;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Ctx, Kind, Request, Sink};
use kernel::schema::tuning::NARRATIVE_AGENT_PERSONALITY_EVOLUTION_TEMPERATURE;
use serde::Deserialize;

use crate::persona::error::{Cause, Error};
use crate::persona::persona::Persona;
use crate::persona::persona_templates::Axis;

/// 本模块的 LLM 位点：荣格四层演化的反思位点。
///
/// 落盘串 `"personality.reflect"` 由 [`Model::as_str`] 给出
/// （`08-能力-底座与叙事侧.md:179`），本模块不另写该字符串。
pub const SITE: Model = Model::PersonalityReflect;

/// 请求侧模型名。
const MODEL: &str = "narrative-agent";

// 请求侧采样温度（`NARRATIVE_AGENT_PERSONALITY_EVOLUTION_TEMPERATURE`）与生成上限
// （`NARRATIVE_AGENT_PERSONALITY_EVOLUTION_MAX_NEW`）：数值单源在 `kernel::schema::tuning`

/// 一次演化的结果：演化后的画像 + 实际变动过的键名。
///
/// [`Shift::changed`] 的取值只能是 `jung.*` 三键的键名（来自
/// [`Axis::key`]，不是本模块另写的字面表）；未变动时为空的。
#[derive(Clone, Debug)]
pub struct Shift {
    /// 演化后的画像（字段集恒为 8 键，本类型不新增字段）。
    pub persona: Persona,
    /// 实际变动过的画像键名（`jung.archetype` / `jung.individuation_stage` / `jung.shadow`）。
    pub changed: Vec<&'static str>,
}

impl Shift {
    /// 未演化：原画像原样返回，变动键为空。
    fn unchanged(persona: &Persona) -> Self {
        Self {
            persona: persona.clone(),
            changed: Vec::new(),
        }
    }
}

/// 演化载荷：只认 `jung.*` 三键，其余键一律拒收（`deny_unknown_fields`）。
///
/// 这一条 `deny_unknown_fields` 是「演化不得新增画像字段」的落地：载荷若带
/// `freud.id` 一类别的键，反序列化失败 ⇒ 判定骨架给 `Cause::Malformed`
/// ⇒ 本模块降级并保持画像不变。
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    /// 新的原型（缺省 = 不变）。
    #[serde(rename = "jung.archetype", default)]
    archetype: Option<String>,
    /// 新的个体化阶段（缺省 = 不变）。
    #[serde(rename = "jung.individuation_stage", default)]
    stage: Option<String>,
    /// 新的阴影（缺省 = 不变）。
    #[serde(rename = "jung.shadow", default)]
    shadow: Option<String>,
}

/// 一次荣格四层演化：判定位点 `personality.reflect`，只改画像面 `jung.*` 三键。
///
/// 降级（判定不可用、载荷坏、载荷为空）⇒ 记账后返回 `Shift::unchanged`，
/// **不**返回 `Err`（`05-涌现叙事与小说构造.md:496`）。
pub async fn evolve(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    trigger: &str,
) -> Shift {
    let req = request(persona, trigger);
    let judged = crate::persona::construction::judge::<Change>(port, &req).await;
    match judged {
        Ok(change) if change_is_vacant(&change) => {
            // `{}` 与三键皆空串都能过 `required: []` 的 schema 与全可选 `Change`，
            // 但没有任何可落地的 jung 变更：按空载荷降级，不当成一次成功的空演化。
            degrade(sink, &Error::Judge { why: Cause::Empty });
            Shift::unchanged(persona)
        }
        Ok(change) => apply(persona, &change),
        Err(error) => {
            degrade(sink, &error);
            Shift::unchanged(persona)
        }
    }
}

/// 载荷是否没有任何可落地的 `jung.*` 变更（缺键或空白串都算空）。
fn change_is_vacant(change: &Change) -> bool {
    fn vacant(value: &Option<String>) -> bool {
        value.as_deref().map(str::trim).is_none_or(str::is_empty)
    }
    vacant(&change.archetype) && vacant(&change.stage) && vacant(&change.shadow)
}

/// 把载荷合进画像：只动 `jung.*` 三键，空串按「不变」处理。
fn apply(persona: &Persona, change: &Change) -> Shift {
    let mut out = persona.clone();
    let mut changed = Vec::with_capacity(3);
    if let Some(archetype) = change.archetype.as_deref()
        && !archetype.trim().is_empty()
        && out.jung_archetype != archetype
    {
        out.jung_archetype = String::from(archetype);
        changed.push(Axis::JungArchetype.key());
    }
    if let Some(stage) = change.stage.as_deref()
        && !stage.trim().is_empty()
        && out.jung_individuation_stage != stage
    {
        out.jung_individuation_stage = String::from(stage);
        changed.push(Axis::JungIndividuationStage.key());
    }
    if let Some(shadow) = change.shadow.as_deref()
        && !shadow.trim().is_empty()
        && out.jung_shadow.as_deref() != Some(shadow)
    {
        out.jung_shadow = Some(String::from(shadow));
        changed.push(Axis::JungShadow.key());
    }
    Shift {
        persona: out,
        changed,
    }
}

/// 降级记账：LLM 失败 / 载荷失败的唯一出口（不新开错误枚举）。
fn degrade(sink: &mut dyn Sink, error: &Error) {
    let mut note = String::from("人格演化降级：判定失败，画像保持原值（");
    // 格式化进已有 `String`，不产生中间 `String`；`fmt::Write` 不失败，显式丢弃 `Result`。
    let _ = write!(note, "{error}）");
    let _ = crate::adapter::degrade::degrade_with(
        sink,
        Kind::MaterialPackPsycheUnavailable,
        ctx(),
        &note,
    ); // 已申报 §11.16.9 #5
}

/// 降级上下文：位点 / 叙事域 / 无落盘上下文。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: SITE,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// `personality.reflect` 位点的 JSON Schema（与 [`Change`] 严格同源）。
pub(crate) const SCHEMA: &str = r#"{"type":"object","required":[],"properties":{"jung.archetype":{"type":"string"},"jung.individuation_stage":{"type":"string"},"jung.shadow":{"type":"string"}},"additionalProperties":false}"#;

/// 请求面：载荷是 `jung.*` 三键现值 + 触发事件。
fn request(persona: &Persona, trigger: &str) -> Request {
    Request {
        model: String::from(MODEL),
        kind: SITE,
        system: String::from(
            "你是叙事侧的人格演化判定器。只输出一个 JSON 对象，键只允许 \
             \"jung.archetype\" / \"jung.individuation_stage\" / \"jung.shadow\"，\
             值都是字符串；只给发生变化的键，其余键省略，给出的值不得为空串。\
             不输出任何解释。",
        ),
        user: render(persona, trigger),
        schema_json: Some(String::from(SCHEMA)),
        temperature: NARRATIVE_AGENT_PERSONALITY_EVOLUTION_TEMPERATURE,
        timeout: None,
    }
}

/// 用户段：三键现值 + 触发事件。
fn render(persona: &Persona, trigger: &str) -> String {
    let mut out = String::with_capacity(160);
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
    let _ = writeln!(out, "触发：{trigger}");
    out
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use std::future::Future;
    use std::sync::Mutex;
    use std::task::{Context, Poll, Waker};

    use kernel::schema::consts::Model;
    use kernel::schema::port::{Ask, Kind, Loud, Pending, Reply, Request, Sink};

    use super::{SITE, evolve};
    use crate::persona::persona::Persona;
    use crate::persona::persona_templates::Axis;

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

    /// 假判定端口：恒答同一段文本，或恒失败；并记下被问到的位点。
    #[derive(Debug)]
    struct Fake {
        /// 应答文本；`None` ⇒ 端口层失败（零应答）。
        text: Option<&'static str>,
        /// 被问到的位点序列。
        seen: Mutex<Vec<Model>>,
    }

    impl Fake {
        /// 新夹具：应答文本固定。
        fn answering(text: &'static str) -> Self {
            Self {
                text: Some(text),
                seen: Mutex::new(Vec::new()),
            }
        }

        /// 新夹具：端口层失败。
        fn failing() -> Self {
            Self {
                text: None,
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
            let text = self.text.map(String::from);
            Box::pin(async move {
                match text {
                    Some(text) => Ok(Reply { text }),
                    None => Err(Loud {
                        kind: Kind::MaterialPackPsycheUnavailable,
                        note: String::from("夹具端口零应答"),
                    }),
                }
            })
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

    /// 画像夹具。
    fn persona() -> Persona {
        Persona {
            freud_id: String::from("林"),
            freud_core_conflict: String::from("索取与自守"),
            freud_defenses: vec![String::from("理智化")],
            jung_archetype: String::from("孤儿"),
            jung_individuation_stage: String::from("分离"),
            consistency_rules: vec![String::from("不轻信承诺")],
            freud_superego: None,
            jung_shadow: None,
        }
    }

    #[test]
    fn site_wire_is_personality_reflect() {
        assert_eq!(SITE.as_str(), "personality.reflect");
    }

    #[test]
    fn evolve_only_touches_jung_keys() {
        let port =
            Fake::answering(r#"{"jung.archetype":"旅人","jung.individuation_stage":"整合"}"#);
        let mut sink = Recorder::default();
        let before = persona();
        let shift = block_on(evolve(&port, &mut sink, &before, "一次背叛"));
        assert_eq!(port.seen(), vec![Model::PersonalityReflect]);
        assert_eq!(shift.persona.jung_archetype, "旅人");
        assert_eq!(shift.persona.jung_individuation_stage, "整合");
        // `jung.*` 之外的键逐字不变。
        assert_eq!(shift.persona.freud_id, before.freud_id);
        assert_eq!(
            shift.persona.freud_core_conflict,
            before.freud_core_conflict
        );
        assert_eq!(shift.persona.freud_defenses, before.freud_defenses);
        assert_eq!(shift.persona.consistency_rules, before.consistency_rules);
        assert!(sink.kinds.is_empty(), "成功路径不记账");
        // 变动键名 ⊆ `jung.*` 三键（不产生第二份层名表）。
        let jung_keys = [
            Axis::JungArchetype.key(),
            Axis::JungIndividuationStage.key(),
            Axis::JungShadow.key(),
        ];
        for key in &shift.changed {
            assert!(jung_keys.contains(key), "变动键越出 jung.* 键面：{key}");
        }
        assert_eq!(shift.changed.len(), 2);
    }

    #[test]
    fn evolve_ignores_non_jung_keys_in_payload() {
        let port = Fake::answering(r#"{"freud.id":"另一个人"}"#);
        let mut sink = Recorder::default();
        let before = persona();
        let shift = block_on(evolve(&port, &mut sink, &before, "触发"));
        // 载荷带画像面上的其它键 ⇒ 反序列化拒收 ⇒ 降级 + 画像不变。
        assert_eq!(
            serde_json::to_value(&shift.persona).unwrap(),
            serde_json::to_value(&before).unwrap()
        );
        assert!(shift.changed.is_empty());
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
    }

    #[test]
    fn evolve_empty_object_degrades_instead_of_succeeding() {
        let port = Fake::answering("{}");
        let mut sink = Recorder::default();
        let before = persona();
        let shift = block_on(evolve(&port, &mut sink, &before, "触发"));
        assert_eq!(
            serde_json::to_value(&shift.persona).unwrap(),
            serde_json::to_value(&before).unwrap()
        );
        assert!(shift.changed.is_empty());
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
    }

    #[test]
    fn evolve_degrades_when_port_fails() {
        let port = Fake::failing();
        let mut sink = Recorder::default();
        let before = persona();
        let shift = block_on(evolve(&port, &mut sink, &before, "触发"));
        assert_eq!(
            serde_json::to_value(&shift.persona).unwrap(),
            serde_json::to_value(&before).unwrap()
        );
        assert!(shift.changed.is_empty());
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
    }

    #[test]
    fn evolved_persona_serializes_only_present_keys() {
        let port = Fake::answering(r#"{"jung.shadow":"被压下的报复心"}"#);
        let mut sink = Recorder::default();
        let shift = block_on(evolve(&port, &mut sink, &persona(), "触发"));
        // skip 契约：6 必填 + 演化填上的 jung.shadow；freud.superego 仍缺省不序列化。
        let value = serde_json::to_value(&shift.persona).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 7);
        assert_eq!(shift.persona.jung_shadow.as_deref(), Some("被压下的报复心"));
        assert_eq!(shift.changed, vec!["jung.shadow"]);
    }

    #[test]
    fn request_attaches_closed_json_schema() {
        let req = super::request(&persona(), "触发");
        let parsed: serde_json::Value =
            serde_json::from_str(req.schema_json.as_deref().unwrap()).unwrap();
        assert_eq!(parsed["type"], "object");
        assert_eq!(parsed["additionalProperties"], false);
        assert_eq!(parsed["required"], serde_json::json!([]));
        let props = parsed["properties"].as_object().unwrap();
        assert_eq!(props.len(), 3);
        for key in ["jung.archetype", "jung.individuation_stage", "jung.shadow"] {
            assert!(props.contains_key(key));
        }
    }
}
