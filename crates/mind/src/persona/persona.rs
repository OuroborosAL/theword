//! 画像四件事：把画像面 `Persona` 送进四个构造侧判定位点。
//!
//! 位点面：四件事各取一个 `Model::Construction*` 位点（`construction.profile_consistency` /
//! `construction.relation_dynamics` / `construction.identity_batch` /
//! `construction.identity_single`，`08-能力-底座与叙事侧.md:165-172`）。**位点名只在
//! `Model` 那一张表里**（`08-能力-底座与叙事侧.md:106-114`）：本模块不写位点字符串、
//! 不新增位点、不另立位点闭集（`Model` 就是那个闭集，闭集唯一，`02-crate与目标文件.md:21`）。
//!
//! 判定派发只经 `kernel::schema::port::Ask`（`08-能力-底座与叙事侧.md:658-660`）：
//! 本模块只收 `&impl Ask` 形参，判定骨架与五个可判别失败语义统一在
//! [`crate::persona::construction::judge`] 一处（`02-crate与目标文件.md:280`），本模块不重写派发。
//!
//! 降级：叙事域「仍可返回」的情形一律记账、不走 `Err`（`05-涌现叙事与小说构造.md:496`）；
//! 记账走 `crate::adapter::degrade` 的适配层出口（`02-crate与目标文件.md:256`），
//! 本 crate 不新增 `Kind` 变体（`02-crate与目标文件.md:21`）。

use core::fmt::Write as _;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ask, Ctx, Kind, Request, Sink};
use kernel::schema::tuning::NARRATIVE_AGENT_PERSONA_TEMPERATURE;
use serde_json::Value;

use crate::persona::error::Error;

/// 画像面：L1 的 `Persona`（8 字段）在此**转发**，不重新定义。
///
/// 字段面见 `01-契约与错误面.md:394`：6 必填（`freud.id` / `freud.core_conflict` /
/// `freud.defenses` / `jung.archetype` / `jung.individuation_stage` / `consistency_rules`）
/// 与 2 个可选（`freud.superego` / `jung.shadow`）。缺必填字段在反序列化期即拒收
/// （L1 的 `#[serde(deny_unknown_fields)]` + 非 `Option` 字段），两个可选字段缺省为 `None`。
pub use kernel::schema::material_pack::Persona;

/// 请求侧模型名（本 crate 不自选位点、只填请求面）。
const MODEL: &str = "narrative-agent";

// ---------------------------------------------------------------------------
// 提示词面（`specs/narrative_agent.md` §3 `persona.rs`「提示词面」条）
//
// 四件事各一段专属判据 + 各一段回包契约，共用的只有末尾那句输出指令：
// 位点串不进提示词（§1.8「位点串不进提示词」——位点串是代码事实，由
// `Request.kind` / `Ctx.kind` 承载，模型不据位点串反推任务范围）。
//
// 纪律：
//
// - **公式化**：判据写成判定条件与允许/禁止清单；不写「酌情」「尽量」这类软措辞。
// - **不写示例**：判据段与契约段不出现示例值、示例 JSON、占位名。
// - **不写词表**：不写「哪些字算违背画像」的判定表（被违反的字面由画像输入面给定）。
// - **不写画像键面副本**：画像八键由入参承载（`render` 逐行下发），提示词只点出
//   承载约束语义的那几键。
// ---------------------------------------------------------------------------

/// 共用的输出指令段（四个位点共用；`specs/narrative_agent.md` §1.8「模板只保留
/// 共用的输出指令段」）。
///
/// 「不写 Markdown 围栏」与 decon 侧修订腿字面同口径（`decon/src/core/prompts.rs` 的
/// `PROMPT_PSYCHE_REVISION`）：围栏是排版噪声，落在回包里就是解析面拒收的字符。
const OUTPUT_INSTRUCTION: &str = "只输出一个 JSON 对象，不输出任何解释，不写 Markdown 围栏。";

/// 「待判文本与画像面是否相抵触」的**共用判定句**。
///
/// **不写段**：不写位点串；不写示例；不写「什么字算违背画像」的词表。
pub(crate) const PROFILE_CONFLICT_CRITERION: &str = "\
判定待判文本与送入的画像面是否相抵触：待判文本里的一处断言与画像面相抵触才算命中。";

/// 画像一致性位点的判据段（共用判定句之后的一段）。
///
/// 判据式：命中 ⟺ 待判文本里的一处断言与该人物的画像约束相抵触；画像约束取自
/// 画像面里承载约束语义的那几键（`freud.core_conflict` / `freud.defenses` /
/// `consistency_rules` / `jung.archetype` / `jung.individuation_stage`）。
/// 只判这一件事：不判事实真伪、不判文风。
///
/// **不写段**：不写位点串；不写示例（不写样例画像、不写样例违例、不写示例 JSON）；
/// 不写「什么字算违背画像」的词表；不写画像八键的键名清单副本（画像面由入参承载）。
const PROFILE_CONSISTENCY_CRITERION: &str = "\
画像约束取自画像面里承载约束语义的那几键（freud.core_conflict / freud.defenses / \
consistency_rules / jung.archetype / jung.individuation_stage）。\
只判这一件事：不判事实真伪，不判文风。";

/// 关系动态位点的判据段。
///
/// 判据式：命中 ⟺ 待判文本里两人关系的描述与画像面推出的允许关系相抵触。
/// 只判这一件事：不判事件因果、不判文风。
///
/// **缺省**：画像面推不出任何允许关系时，本段判据无成立对象——不算相抵触（不硬凑一条
/// 违例）。「允许关系」指从画像面推出的、该人物与他人可成立的关系集合。
///
/// **不写段**：不写位点串；不写示例；不写「什么字算相抵触」的词表；不写画像八键的
/// 键名清单副本。
const RELATION_DYNAMICS_CRITERION: &str = "\
判定待判文本里两人关系的描述与该人物画像推出的允许关系是否相抵触：相抵触才算命中。\
允许关系指从画像面推出的、该人物与他人可成立的关系集合；画像面推不出任何允许关系时不算相抵触。\
只判这一件事：不判事件因果，不判文风。";

/// 批量身份位点的判据段。
///
/// 判据式：命中 ⟺ 待判文本里一处人名指称与画像面 `freud.id` 指向的角色不是同一角色；
/// 逐条给结论，不给整体结论。只判这一件事：不判事实真伪、不判文风。
///
/// **不写段**：不写位点串；不写示例；不写「什么字算指称」的词表。
const IDENTITY_BATCH_CRITERION: &str = "\
判定待判文本里每一处人名指称是不是画像面 freud.id 指向的那个角色：不是同一角色才算命中。\
逐条给结论，不给整体结论。只判这一件事：不判事实真伪，不判文风。";

/// 单条身份位点的判据段（判据面只有一条指称）。
///
/// 判据式：命中 ⟺ 待判文本里唯一一处人名指称与画像面 `freud.id` 指向的角色不是同一角色。
/// 只判这一件事：不判事实真伪、不判文风。
///
/// **不写段**：不写位点串；不写示例；不写「什么字算指称」的词表。
const IDENTITY_SINGLE_CRITERION: &str = "\
判定待判文本里唯一一处人名指称是不是画像面 freud.id 指向的那个角色：不是同一角色才算命中。\
只判这一件事：不判事实真伪，不判文风。";

/// 一致与违例两个位点（画像一致性、关系动态）共用的回包契约段。
///
/// **不写段**：不写位点串；不写示例（不写样例违例、不写示例 JSON）；不写违例类别
/// 的词表。
const CONSISTENT_VIOLATIONS_CONTRACT: &str = "\
回包只有两个键：consistent（布尔）与 violations（数组）；两个键都要给。\
violations 的每个元素只有两个键：rule（字符串）与 evidence（字符串）；两个键都要给。\
rule 逐字取自画像面里被违反的那条约束，不得改写、不得拼接、不得跨条目；\
evidence 逐字取自待判文本里与该约束抵触的那处，不得改写、不得拼接、不得跨段。\
没有违例时 violations 给空数组、consistent 给真。\
解析侧容错（不影响上面的必给要求）：violations 缺失或不是数组时按空清单处理；\
consistent 缺失时按 violations 的长度推定（清单非空即不一致）；\
rule 或 evidence 缺失或为空时丢弃该条违例。";

/// 身份两个位点**共用**的一段结论契约（键面与取值域的唯一真源）。
///
/// 一位点一套、且**两个身份位点共用一套**：`construction.identity_batch` 与
/// `construction.identity_single` 的结论对象都是 `{same, reason}` 两键——键名、取值域、
/// 约束、缺省行为与引用域只在此处写一次（写者边界内的单源纪律：两个位点的契约若各写
/// 一份，两份字面就会漂移）。两个位点的差别只在**回包的条数**（见
/// [`IDENTITY_BATCH_ENVELOPE`] 与 [`IDENTITY_SINGLE_ENVELOPE`]），不在结论的键面。
///
/// **不写段**：不写位点串；不写示例（不写样例人名指称、不写示例 JSON）；不写「什么字算
/// 指称」的词表。
const IDENTITY_CONCLUSION: &str = "\
只有两个键：same（布尔）与 reason（字符串）；两个键都要给。\
same 只取真或假：真表示该处人名指称与画像面 freud.id 指向的角色是同一角色，\
假表示不是同一角色。\
角色候选闭集：同指判定只在输入名册范围内选择，严禁引入未在名册中登记的外部虚构名称或代词。\
reason 取值域是字符串：逐字取自待判文本与画像面两处的片段，不得改写、不得拼接。\
解析侧容错（不影响上面的必给要求）：same 缺失时按不是同一角色处理；\
reason 缺失或为空时给空串。";

/// 批量身份位点的回包信封（条数面）：逐条给结论，不给整体结论。
///
/// 结论的键面与取值域在 [`IDENTITY_CONCLUSION`]，本段只说条数与顺序。
const IDENTITY_BATCH_ENVELOPE: &str = "\
回包是一个数组，数组的每一项是一段结论，数组项与待判文本里的每一处人名指称逐条对应，\
顺序与出现顺序一致；每一项的键面与取值域：";

/// 单条身份位点的回包信封：判据面只有一条指称 ⇒ 回包是一段结论。
const IDENTITY_SINGLE_ENVELOPE: &str = "回包是一段结论，它的键面与取值域：";

// 请求侧采样温度（`NARRATIVE_AGENT_PERSONA_TEMPERATURE`）与生成上限
// （`NARRATIVE_AGENT_PERSONA_MAX_NEW`）：数值单源在 `kernel::schema::tuning`

/// 画像一致性判定。
pub async fn profile_consistency(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    input: &str,
) -> Result<Value, Error> {
    dispatch(
        port,
        sink,
        Model::ConstructionProfileConsistency,
        system_of(&[
            PROFILE_CONFLICT_CRITERION,
            PROFILE_CONSISTENCY_CRITERION,
            CONSISTENT_VIOLATIONS_CONTRACT,
        ]),
        persona,
        input,
    )
    .await
}

/// 关系动力判定。
///
/// 四件事的切分待定（依据同上）：本函数占用 `construction.relation_dynamics` 位点。
/// 返回面口径同 [`profile_consistency`]。
pub async fn relation_dynamics(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    input: &str,
) -> Result<Value, Error> {
    dispatch(
        port,
        sink,
        Model::ConstructionRelationDynamics,
        system_of(&[RELATION_DYNAMICS_CRITERION, CONSISTENT_VIOLATIONS_CONTRACT]),
        persona,
        input,
    )
    .await
}

/// 批量身份判定。
///
/// 四件事的切分待定（依据同上）：本函数占用 `construction.identity_batch` 位点。
/// 返回面口径同 [`profile_consistency`]。
pub async fn identity_batch(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    input: &str,
) -> Result<Value, Error> {
    dispatch(
        port,
        sink,
        Model::ConstructionIdentityBatch,
        system_of(&[
            IDENTITY_BATCH_CRITERION,
            IDENTITY_BATCH_ENVELOPE,
            IDENTITY_CONCLUSION,
        ]),
        persona,
        input,
    )
    .await
}

/// 单条身份判定。
///
/// 四件事的切分待定（依据同上）：本函数占用 `construction.identity_single` 位点。
/// 返回面口径同 [`profile_consistency`]。
pub async fn identity_single(
    port: &impl Ask,
    sink: &mut dyn Sink,
    persona: &Persona,
    input: &str,
) -> Result<Value, Error> {
    dispatch(
        port,
        sink,
        Model::ConstructionIdentitySingle,
        system_of(&[
            IDENTITY_SINGLE_CRITERION,
            IDENTITY_SINGLE_ENVELOPE,
            IDENTITY_CONCLUSION,
        ]),
        persona,
        input,
    )
    .await
}

/// 四件事的共同派发：组装请求面，转调唯一的判定骨架。
///
/// 位点形参直接取 [`Model`]（L1 的位点闭集，本模块不另立第二份位点表）。
///
/// 降级口径：画像四件必填文本面**全空**时，判定无内容可依 —— 这是「降级仍可返回」的
/// 情形（`05-涌现叙事与小说构造.md:496`），记一笔 `Kind::MaterialPackPsycheUnavailable`
/// （该变体的触发语义正是「素材里的心理面取不到」，`:487`）后返回
/// `Ok(Value::Null)`，不走 `Err`。
async fn dispatch(
    port: &impl Ask,
    sink: &mut dyn Sink,
    kind: Model,
    system: String,
    persona: &Persona,
    input: &str,
) -> Result<Value, Error> {
    if blank(persona) {
        let note = "画像面缺内容：四件必填文本面全空，判定降级为无结论";
        // 降级适配层的非严格出口恒返回 `Ok(())`（`crate::adapter::degrade::degrade_with`），
        // 故此处显式丢弃 `Result` 而不 `unwrap` / `expect`（库代码零 panic）。
        let _ = crate::adapter::degrade::degrade_with(
            sink,
            Kind::MaterialPackPsycheUnavailable,
            ctx_of(kind),
            note,
        ); // 已申报 §11.16.9 #4
        return Ok(Value::Null);
    }
    let req = request(kind, system, persona, input);
    crate::persona::construction::judge::<Value>(port, &req).await
}

/// 画像面是否「无内容可判」：四条必填文本串同时为空。
fn blank(persona: &Persona) -> bool {
    persona.freud_id.trim().is_empty()
        && persona.freud_core_conflict.trim().is_empty()
        && persona.jung_archetype.trim().is_empty()
        && persona.jung_individuation_stage.trim().is_empty()
}

/// 降级上下文：位点类别 + 叙事域 + 无落盘上下文。
fn ctx_of(kind: Model) -> Ctx<'static> {
    Ctx {
        kind,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// 一致与违例位点（`profile_consistency` / `relation_dynamics`）的 JSON Schema。
pub(crate) const CONSISTENT_VIOLATIONS_SCHEMA: &str = r#"{"type":"object","required":["consistent","violations"],"properties":{"consistent":{"type":"boolean"},"violations":{"type":"array","items":{"type":"object","required":["rule","evidence"],"properties":{"rule":{"type":"string"},"evidence":{"type":"string"}},"additionalProperties":false}}},"additionalProperties":false}"#;

/// 单条身份判定（`identity_single`）的 JSON Schema。
pub(crate) const IDENTITY_SINGLE_SCHEMA: &str = r#"{"type":"object","required":["same","reason"],"properties":{"same":{"type":"boolean"},"reason":{"type":"string"}},"additionalProperties":false}"#;

/// 批量身份判定（`identity_batch`）的 JSON Schema（根为数组，元素同 `IDENTITY_SINGLE_SCHEMA`）。
pub(crate) const IDENTITY_BATCH_SCHEMA: &str = r#"{"type":"array","items":{"type":"object","required":["same","reason"],"properties":{"same":{"type":"boolean"},"reason":{"type":"string"}},"additionalProperties":false}}"#;

/// 按位点选取对应的严格 JSON Schema。
pub(crate) fn schema_for(kind: Model) -> Option<&'static str> {
    match kind {
        Model::ConstructionProfileConsistency | Model::ConstructionRelationDynamics => {
            Some(CONSISTENT_VIOLATIONS_SCHEMA)
        }
        Model::ConstructionIdentitySingle => Some(IDENTITY_SINGLE_SCHEMA),
        Model::ConstructionIdentityBatch => Some(IDENTITY_BATCH_SCHEMA),
        _ => None,
    }
}

/// 请求面：位点即形参，载荷是画像面 + 待判文本的渲染结果。
fn request(kind: Model, system: String, persona: &Persona, input: &str) -> Request {
    Request {
        model: String::from(MODEL),
        kind,
        system,
        user: render(persona, input),
        schema_json: schema_for(kind).map(String::from),
        temperature: NARRATIVE_AGENT_PERSONA_TEMPERATURE,
        timeout: None,
    }
}

/// 系统段：判据段 + 契约段（可多段）+ 共用的输出指令段。
///
/// `segments` 按位点给出：判据段在前，契约段在后（身份两个位点的契约段由「信封段 +
/// 共用的结论契约段」两段组成 ⇒ 两个位点的结论键面只有一份字面）。
fn system_of(segments: &[&str]) -> String {
    let mut out = String::with_capacity(512);
    for segment in segments {
        // 格式化进已有 `String`，不产生中间 `String`（RUST-FEATURES.md「`format_into` / `write!`」）；
        // `String` 的 `fmt::Write` 不失败，显式丢弃 `Result` 以避免 `unwrap`/`expect`。
        let _ = writeln!(out, "{segment}");
    }
    let _ = write!(out, "{OUTPUT_INSTRUCTION}");
    out
}

/// 用户段：画像八字段的键面渲染（键名逐字取 `01-契约与错误面.md:394`）+ 待判文本。
pub(crate) fn render(persona: &Persona, input: &str) -> String {
    let mut out = String::with_capacity(256);
    let _ = writeln!(out, "freud.id={}", persona.freud_id);
    let _ = writeln!(out, "freud.core_conflict={}", persona.freud_core_conflict);
    let _ = writeln!(out, "freud.defenses={}", persona.freud_defenses.join(" / "));
    let _ = writeln!(out, "jung.archetype={}", persona.jung_archetype);
    let _ = writeln!(
        out,
        "jung.individuation_stage={}",
        persona.jung_individuation_stage
    );
    let _ = writeln!(
        out,
        "consistency_rules={}",
        persona.consistency_rules.join(" / ")
    );
    if let Some(superego) = persona.freud_superego.as_deref() {
        let _ = writeln!(out, "freud.superego={superego}");
    }
    if let Some(shadow) = persona.jung_shadow.as_deref() {
        let _ = writeln!(out, "jung.shadow={shadow}");
    }
    let _ = writeln!(out, "输入：{input}");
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
    use serde_json::{Value, json};
    use support::assert_matches;

    use super::{
        CONSISTENT_VIOLATIONS_CONTRACT, IDENTITY_BATCH_CRITERION, IDENTITY_BATCH_ENVELOPE,
        IDENTITY_CONCLUSION, IDENTITY_SINGLE_CRITERION, IDENTITY_SINGLE_ENVELOPE,
        PROFILE_CONSISTENCY_CRITERION, Persona, RELATION_DYNAMICS_CRITERION, profile_consistency,
        system_of,
    };

    /// 最小执行器：把 future 跑到就绪（不引第三方运行时，`02-crate与目标文件.md:22`）。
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

    /// 假判定端口：恒答同一段载荷文本，并记下被问到的位点。
    #[derive(Debug)]
    struct Fake {
        /// 应答文本。
        text: &'static str,
        /// 被问到的位点序列。
        seen: Mutex<Vec<Model>>,
    }

    impl Fake {
        /// 新夹具：应答文本固定。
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

    /// 记录型账本：只收降级 kind，不持明细镜像。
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

    /// 画像夹具：六必填齐、两可选缺省。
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

    /// 四个位点：本模块四件事各占一个，取自 `Model` 的 `Construction*` 组。
    const SITES: [Model; 4] = [
        Model::ConstructionProfileConsistency,
        Model::ConstructionRelationDynamics,
        Model::ConstructionIdentityBatch,
        Model::ConstructionIdentitySingle,
    ];

    #[test]
    fn four_sites_are_distinct_construction_kinds() {
        assert_eq!(SITES.len(), 4);
        let wires: Vec<&'static str> = SITES.iter().map(|kind| kind.as_str()).collect();
        assert_eq!(
            wires,
            vec![
                "construction.profile_consistency",
                "construction.relation_dynamics",
                "construction.identity_batch",
                "construction.identity_single",
            ]
        );
        // 四个位点两两不同（四件事不折叠成同一件事）。
        for (index, left) in SITES.iter().enumerate() {
            for right in SITES.iter().skip(index + 1) {
                assert_ne!(left, right);
            }
        }
    }

    #[test]
    fn profile_consistency_dispatches_its_own_site() {
        let port = Fake::new(r#"{"consistent":true}"#);
        let mut sink = Recorder::default();
        let out = block_on(profile_consistency(&port, &mut sink, &persona(), "正文")).unwrap();
        assert_eq!(out, json!({"consistent": true}));
        assert_eq!(port.seen(), vec![Model::ConstructionProfileConsistency]);
        assert!(sink.kinds.is_empty(), "成功路径不记账");
    }

    #[test]
    fn blank_persona_degrades_instead_of_failing() {
        let port = Fake::new("{}");
        let mut sink = Recorder::default();
        let empty = Persona {
            freud_id: String::new(),
            freud_core_conflict: String::new(),
            freud_defenses: Vec::new(),
            jung_archetype: String::new(),
            jung_individuation_stage: String::new(),
            consistency_rules: Vec::new(),
            freud_superego: None,
            jung_shadow: None,
        };
        let out = block_on(profile_consistency(&port, &mut sink, &empty, "正文")).unwrap();
        assert_eq!(out, Value::Null);
        assert_eq!(sink.kinds, vec![Kind::MaterialPackPsycheUnavailable]);
        assert!(port.seen().is_empty(), "降级路径不派发判定");
    }

    #[test]
    fn empty_payload_surfaces_judge_error() {
        // 空应答 ⇒ 判定骨架的 `Empty` 变体（五变体之一）原样上抛给调用点，
        // 由调用点决定降级记账（本模块对画像「有内容」的路径不做二次折叠）。
        let port = Fake::new("");
        let mut sink = Recorder::default();
        let out = block_on(profile_consistency(&port, &mut sink, &persona(), "正文"));
        assert_matches!(
            out,
            Err(crate::persona::error::Error::Judge {
                why: crate::persona::error::Cause::Empty
            })
        );
        assert!(sink.kinds.is_empty(), "判定骨架自身的失败不在本模块记账");
    }

    #[test]
    fn optional_fields_default_to_none() {
        // 六个必填键齐、两个可选键缺：反序列化成功且两字段是 `None`
        // （`01-契约与错误面.md:423` 闸 10）。
        let text = r#"{
            "freud.id": "林",
            "freud.core_conflict": "索取与自守",
            "freud.defenses": ["理智化"],
            "jung.archetype": "孤儿",
            "jung.individuation_stage": "分离",
            "consistency_rules": ["不轻信承诺"]
        }"#;
        let parsed: Persona = serde_json::from_str(text).unwrap();
        assert_eq!(parsed.freud_superego, None);
        assert_eq!(parsed.jung_shadow, None);
        assert_eq!(parsed.freud_defenses, vec![String::from("理智化")]);
    }

    #[test]
    fn missing_required_field_is_rejected() {
        // 缺 `freud.id`：`Option` 只覆盖两个可选键，必填键缺失在反序列化期即拒收
        // （字段面由 L1 的类型定义固定，本 crate 不可增删字段 ⇒ 缺字段是编译错误，
        // 运行期只能经反序列化面断言）。
        let text = r#"{
            "freud.core_conflict": "索取与自守",
            "freud.defenses": [],
            "jung.archetype": "孤儿",
            "jung.individuation_stage": "分离",
            "consistency_rules": []
        }"#;
        assert!(serde_json::from_str::<Persona>(text).is_err());
    }

    #[test]
    fn persona_serializes_six_required_keys_and_omits_absent_optional() {
        // 契约（kernel material_pack::Persona）：6 必填恒在；2 可选为 None 时**不序列化**
        // （skip_serializing_if）——"没有就是没有"，不写 null 不占键位。
        // 本夹具两可选皆 None，故序列化恰为 6 键。
        let value = serde_json::to_value(persona()).unwrap();
        let map = value.as_object().unwrap();
        assert_eq!(map.len(), 6);
        let mut keys: Vec<&str> = map.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec![
                "consistency_rules",
                "freud.core_conflict",
                "freud.defenses",
                "freud.id",
                "jung.archetype",
                "jung.individuation_stage",
            ]
        );

        // 反方向：可选键在场（Some）时照常序列化，键集扩为 8。
        let mut full = persona();
        full.freud_superego = Some(String::from("禁忌感"));
        full.jung_shadow = Some(String::from("报复心"));
        let map = serde_json::to_value(&full).unwrap();
        assert_eq!(map.as_object().unwrap().len(), 8);
    }

    #[test]
    fn identity_sites_share_one_conclusion_contract() {
        // F11 落定：`construction.identity_batch` 与 `construction.identity_single` 的回包
        // 契约**同源**——键名、取值域、约束、缺省行为只有 [`IDENTITY_CONCLUSION`] 一份。
        let batch = system_of(&[
            IDENTITY_BATCH_CRITERION,
            IDENTITY_BATCH_ENVELOPE,
            IDENTITY_CONCLUSION,
        ]);
        let single = system_of(&[
            IDENTITY_SINGLE_CRITERION,
            IDENTITY_SINGLE_ENVELOPE,
            IDENTITY_CONCLUSION,
        ]);
        for system in [&batch, &single] {
            assert!(system.contains("same"));
            assert!(system.contains("reason"));
            assert!(system.contains("布尔"));
            assert!(system.contains("字符串"));
        }
        // 两段结论契约字面**逐字相同**（不是两份近似的副本）：从结论段的起头到末尾，
        // 两个位点的这段文字完全一致（信封段在它之前，长度可以不同）。
        let marker = "只有两个键：same";
        let batch_contract = batch[batch.find(marker).unwrap_or_default()..].to_owned();
        let single_contract = single[single.find(marker).unwrap_or_default()..].to_owned();
        assert_eq!(batch_contract, single_contract);
        assert!(batch_contract.contains("reason（字符串）"));
        assert!(batch_contract.contains("same 缺失时按不是同一角色处理"));
        // 差别只在信封（条数面）：批量位点逐条给结论，单条位点给一条结论。
        assert!(batch.contains("回包是一个数组"));
        assert!(single.contains("回包是一段结论"));
    }

    #[test]
    fn identity_sites_do_not_carry_the_speaker_contract() {
        // 引语说话人归属（`speaker` + `confidence`）独立成位点 `Model::QuoteSpeaker`
        // （归属 `crate::adapter::tasks::overrides`）；本模块的四个位点一个字都不带
        // 那套契约（D9 / D12 ③ 的互斥消解）。
        for system in [
            system_of(&[
                IDENTITY_BATCH_CRITERION,
                IDENTITY_BATCH_ENVELOPE,
                IDENTITY_CONCLUSION,
            ]),
            system_of(&[
                IDENTITY_SINGLE_CRITERION,
                IDENTITY_SINGLE_ENVELOPE,
                IDENTITY_CONCLUSION,
            ]),
        ] {
            assert!(!system.contains("speaker"));
            assert!(!system.contains("confidence"));
            assert!(!system.contains("说话人"));
            assert!(!system.contains("置信度"));
        }
    }

    #[test]
    fn no_site_prompt_carries_the_site_wire_string() {
        // 位点串是代码事实（`Request.kind` 承载），不进提示词正文（§1.8）。
        for system in [
            system_of(&[
                PROFILE_CONSISTENCY_CRITERION,
                CONSISTENT_VIOLATIONS_CONTRACT,
            ]),
            system_of(&[RELATION_DYNAMICS_CRITERION, CONSISTENT_VIOLATIONS_CONTRACT]),
            system_of(&[
                IDENTITY_BATCH_CRITERION,
                IDENTITY_BATCH_ENVELOPE,
                IDENTITY_CONCLUSION,
            ]),
            system_of(&[
                IDENTITY_SINGLE_CRITERION,
                IDENTITY_SINGLE_ENVELOPE,
                IDENTITY_CONCLUSION,
            ]),
        ] {
            for kind in SITES {
                assert!(!system.contains(kind.as_str()));
            }
        }
    }

    #[test]
    fn persona_sites_attach_valid_closed_json_schemas() {
        for kind in SITES {
            let schema_text = super::schema_for(kind).unwrap();
            let parsed: Value = serde_json::from_str(schema_text).unwrap();
            match kind {
                Model::ConstructionIdentityBatch => {
                    assert_eq!(parsed["type"], "array");
                    assert_eq!(parsed["items"]["type"], "object");
                    assert_eq!(parsed["items"]["additionalProperties"], false);
                }
                _ => {
                    assert_eq!(parsed["type"], "object");
                    assert_eq!(parsed["additionalProperties"], false);
                }
            }
        }
    }
}
