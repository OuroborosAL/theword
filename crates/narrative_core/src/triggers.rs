//! 触发集：谓词**装载期解析、运行期零求值**的状态机 + 画像规则文本的**形制化**。
//!
//! 迁移说明（自 `decon::psyche::triggers` 搬移，行为逐字不变）：
//!
//! 纪律：
//!
//! - **一位点一套契约**：形制化位点 `Model::TriggerShape` 的系统提示词只存注册表一处
//!   （`crate::tasks::overrides::sys_prompt`），回包 schema 字面由**本件**自持（随
//!   `Request.schema_json` 下发）⇒ 同一提示词不得配两套 schema。
//! - **零调用前置**：规则文本为空 ⇒ 直接返回空行集、**不发请求**（零输入短路，不是失败
//!   兜底）。
//! - **装载期零求值**：[`load`] 只解析谓词、不读事实面；运行期求值的唯一入口是
//!   [`Triggers::cycle`]。

use std::collections::{BTreeMap, BTreeSet};

use indexmap::IndexMap;
use kernel_schema::chat_json::{Reply, State};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request as PortRequest};
use kernel_schema::tuning::{
    NARRATIVE_CORE_OVERRIDES_MAX_NEW, NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
};
use kernel_schema::{Domain, Model};
use serde::{Deserialize, Serialize};

use crate::tasks::overrides::{MODEL, sys_prompt};

// 触发源闭集：`origin` 决定状态的回弹语义（`base` / `message` / `timed` / `session`）。
//
// 落盘串由同一张表展开（`WIRE` / `as_str` / `TryFrom<&str>` 同源）；闭集唯一，不手写
// 第二份四值表（`02-crate与目标文件.md:21`）。宏展开自带文档（`wire_closed_set!` 生成的
// 枚举带 `#[doc]`），故此处用普通注释而非文档注释。
kernel_schema::wire_closed_set!(Origin {
    Base => "base",
    Message => "message",
    Timed => "timed",
    Session => "session",
});

// 装载期违规的码字面（闭集）：契约违规的出声类型化，不是一句消息串。
//
// 四个主码逐字沿用旧件（`specs/narrative_core.md` §3 `triggers.rs` 错误面条钉死的四个）：
// `trigger_self_ref`（覆盖层含 `state` 键 ⇒ 自指）/ `trigger_shift_unknown`
// （目标状态名不在状态表）/ `trigger_ttl_missing`（限时态而限时秒数缺）/
// `trigger_base_unknown`（基准态不在状态表）；其余码字面同样是旧件的落盘串
// （谓词文法违例与闭包域越界），本件不另立第二份码表。
//
// 表末的 `trigger_state_too_long` **不是旧件落盘串**：它是本树新增的「状态名长度闸」码
// （规格 `specs/narrative_core.md:561` / `:605`：状态名非空且 ≤ 40 字，越界即此码），
// 由 [`Id::new`] 单一触发。
kernel_schema::wire_closed_set!(Code {
    TriggerSelfRef => "trigger_self_ref",
    TriggerShiftUnknown => "trigger_shift_unknown",
    TriggerTtlMissing => "trigger_ttl_missing",
    TriggerBaseUnknown => "trigger_base_unknown",
    TriggerStateOutOfScope => "trigger_state_out_of_scope",
    TriggerKeyOutOfScope => "trigger_key_out_of_scope",
    TriggerPredicateEmpty => "trigger_predicate_empty",
    TriggerPredicateTail => "trigger_predicate_tail",
    TriggerPredicateParen => "trigger_predicate_paren",
    TriggerPredicateKey => "trigger_predicate_key",
    TriggerPredicateQuote => "trigger_predicate_quote",
    TriggerShapeUnregistered => "trigger_shape_unregistered",
    TriggerStateTooLong => "trigger_state_too_long",
});

/// 本件的错误面（模块级错误枚举；本 crate 无 crate 级错误根）。
#[derive(Clone, Debug, thiserror::Error)]
pub enum Error {
    /// 推理层硬失败（L1 的 `Loud`）。
    #[error("llm hard failure: {0}")]
    Loud(#[from] Loud),
    /// 契约违规：装载期发现非法规则（配置错，不进运行期记账）。
    #[error("触发规则契约违规：{}：{why}", code.as_str())]
    Contract {
        /// 违规码字面（闭集）。
        code: Code,
        /// 违规理由（可判别的细节：越界的名字 / 缺的字段等）。
        why: String,
    },
}

/// 状态 id：`states` 的键，也是 `active` 与 `Rule::shift_to` 的取值域。
///
/// 已知缺口（不在本件的最小修复面内）：`Deserialize` 派生仍给落盘反序列化留了旁路
/// （反序列化不经 [`Id::new`]，长度闸不生效）——规格给 `Id` 挂了 `#[derive(Deserialize)]`
/// 却未给自定义反序列化的形状，消此旁路须另立形状。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Id(
    /// 状态名（自拟，≤40 字；装载期只做非空 + 长度校验，无词表）。
    String,
);

impl Id {
    /// 装载期唯一构造口：非空且 ≤ 40 字符，否则 [`Error::Contract`]（码
    /// [`Code::TriggerStateTooLong`]）。
    pub fn new(name: &str) -> Result<Self, Error> {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed.chars().count() > 40 {
            return Err(violation(
                Code::TriggerStateTooLong,
                String::from("状态名越界：空或超 40 字"),
            ));
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// 空 id（**私有**兜底口）：只在「状态表为空」的边界上用（[`smallest`] 的空表分支）。
    fn empty() -> Self {
        Self(String::new())
    }

    /// 取状态名字面。
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// 状态规格：该状态的事实覆盖层（`facts` 键面，**禁自指**：不含 `state` 键）。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spec {
    /// 覆盖层：事实键 → 值。
    pub overlay: BTreeMap<String, String>,
}

/// 闭包域：装载期校验的两张取值域清单（目标状态名 + 事实键）。
///
/// 两条闭包约束（装载期 `Err`，不记账——启动期注册，错了就是配置错）：
///
/// 1. 目标状态名（`Row::shift_to`）只许取自 [`Scope::states`]；
/// 2. 谓词里引用的事实键只许取自 [`Scope::keys`]。
///
/// 两张清单**由当次入参给定**（本件零词表：不维护任何状态名清单 / 事实键清单）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scope<'a> {
    /// 目标状态名清单（行面 `shift_to` 的取值域）。
    pub states: &'a [String],
    /// 事实键面清单（谓词里引用的键的取值域）。
    pub keys: &'a [String],
}

impl<'a> Scope<'a> {
    /// 状态名是否在域内（清单项按去空白后逐字比较）。
    #[must_use]
    pub fn has_state(&self, name: &str) -> bool {
        self.states.iter().any(|item| item.trim() == name)
    }

    /// 事实键是否在域内（清单项按去空白后逐字比较）。
    #[must_use]
    pub fn has_key(&self, key: &str) -> bool {
        self.keys.iter().any(|item| item.trim() == key)
    }
}

/// 谓词 AST：装载期一次解析，**可克隆、可比较、可落盘**。
///
/// 求值只发生在 [`Triggers::cycle`]；装载期零求值（`load` 只构造 AST）。
/// 文法（参照实现 `decon/triggers.py:30-106` 的 RPP-1）：事实键裸用即真值判定，
/// `键 == "值"` 为字面相等，`!` / `&&` / `||` / 括号按常规优先级。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ast {
    /// 裸键：事实值真值（缺失键为假）。
    Key(String),
    /// `键 == "值"`：字面相等（缺失键为假）。
    Eq(String, String),
    /// 取反。
    Not(Box<Ast>),
    /// 合取。
    And(Box<Ast>, Box<Ast>),
    /// 析取。
    Or(Box<Ast>, Box<Ast>),
}

impl Ast {
    /// 求值：事实键缺失一律为假（缺事实不算真）。
    ///
    /// 唯一求值点；`load` 与 [`Triggers`] 构造绝不调用本方法（装载期零求值）。
    #[must_use]
    pub fn eval(&self, facts: &BTreeMap<String, String>) -> bool {
        match self {
            Ast::Key(key) => facts.get(key).is_some_and(|value| !value.is_empty()),
            Ast::Eq(key, want) => facts.get(key).is_some_and(|value| value == want),
            Ast::Not(inner) => !inner.eval(facts),
            Ast::And(left, right) => left.eval(facts) && right.eval(facts),
            Ast::Or(left, right) => left.eval(facts) || right.eval(facts),
        }
    }

    /// 谓词引用的事实键集合（装载期闭包校验用）。
    ///
    /// `Ast::Eq` 的**比较值不是键**（比较值是字面串，不受键清单约束），只收键。
    /// 集合去重且有序（`BTreeSet`）：判定只看「是否越域」，不看出现次序。
    #[must_use]
    pub fn keys(&self) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        self.collect_keys(&mut out);
        out
    }

    /// 键收集（递归辅助；只收键，不收比较值）。
    fn collect_keys(&self, out: &mut BTreeSet<String>) {
        match self {
            Ast::Key(key) => {
                out.insert(key.clone());
            }
            Ast::Eq(key, _) => {
                out.insert(key.clone());
            }
            Ast::Not(inner) => inner.collect_keys(out),
            Ast::And(left, right) => {
                left.collect_keys(out);
                right.collect_keys(out);
            }
            Ast::Or(left, right) => {
                left.collect_keys(out);
                right.collect_keys(out);
            }
        }
    }
}

/// 触发条目（线上形）：条件文本 + 迁移目标 + 时长档 + 时长秒数。
///
/// 装载期把 `condition` 解析成 [`Ast`] 并校验 `shift_to ∈ states`、`timed` 必带 `ttl`。
///
/// 线上键名由 `serde` 的 `rename` 单点给出（`condition` / `shift_to` / `duration` /
/// `ttl_seconds`）：Rust 侧字段名不叫 `ttl_seconds`（线上名只此一处定义，schema 字面与
/// 提示词面都不另写一份）。`deny_unknown_fields`：形制之外的键在装载期即拒收。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// 谓词文本（装载期解析，非法即 `Err`）。
    pub condition: String,
    /// 迁移目标状态名（必须已在 `states` 里声明）。
    pub shift_to: String,
    /// 时长档。
    pub duration: Origin,
    /// 时长秒数（`duration == Timed` 时必需）。
    #[serde(rename = "ttl_seconds")]
    pub ttl: Option<f64>,
}

/// 已装载的触发条目：条件已解析成 AST，其余字段已校验。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// 已解析谓词。
    pub condition: Ast,
    /// 迁移目标。
    pub shift_to: Id,
    /// 时长档。
    pub duration: Origin,
    /// 时长秒数（非 `timed` 档为 0）。
    pub ttl: f64,
}

/// 触发集：九字段状态机（`states` 按插入序）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Triggers {
    /// 缺省状态（`states` 的字典序最小，或调用方显式给的那个）。
    pub base: Id,
    /// 状态表：**插入序**即遍历序。
    pub states: IndexMap<Id, Spec>,
    /// 触发条目（装载期已解析 + 已校验）。
    pub triggers: Vec<Rule>,
    /// 当前状态（装载期等于 `base`，装载期不求值）。
    pub active: Id,
    /// 当前状态被设置时的时刻。
    pub applied_at: f64,
    /// 当前状态的来源档（`Base` = 未被跳过）。
    pub applied_by: Origin,
    /// 当前状态的时长秒数。
    pub applied_ttl: f64,
    /// 当前状态由哪个 cycle 设置（`Message` 档的回弹判据）。
    pub applied_cycle: u32,
    /// 已过的评估轮次。
    pub cycle_no: u32,
}

/// 形制化入参：画像规则文本 → 触发规则行数组。
///
/// 三张清单**由当次入参给定**（本件零词表）：规则文本、目标状态名、事实键面。
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// 画像规则文本（一致性规则与越界风险，逐条给）。
    pub rules: &'a [String],
    /// 状态名清单（目标状态名只许取自此表）。
    pub states: &'a [String],
    /// 事实键面清单（谓词里的键只许取自此表的键）。
    pub fact_keys: &'a [String],
}

/// 形制化：画像规则文本 → 触发规则行数组。恰一次结构化 LLM 调用。
///
/// **零调用前置**：`rules` 为空 ⇒ 直接返回空行集、**不发请求**（零输入短路，不是失败
/// 兜底；旧件同口径：规则文本为空时零调用零成本）。
///
/// 出境面是 `crate::llm::chat_json`（叙事侧唯一 LLM 出口，`03-推理后端与客户端.md:294`），
/// 位点 `Model::TriggerShape`；系统提示词取注册表（提示词只存注册表一处），
/// 回包 schema 字面由**本件**自持（[`shape_schema`]，随 `Request.schema_json` 下发）。
///
/// 回包解析失败（结果体是 `Failed` 态 / 载荷不是合法 JSON / 行不合法）⇒ [`Error::Loud`]，
/// 不落「猜一个规则」的兜底行。
pub async fn shape<P: Port + Sync>(port: &P, req: &Request<'_>) -> Result<Vec<Row>, Error> {
    // 零输入短路：零规则文本 ⇒ 零调用零成本。
    if req.rules.is_empty() {
        return Ok(Vec::new());
    }
    let Some(system) = sys_prompt(Model::TriggerShape) else {
        return Err(Error::Contract {
            code: Code::TriggerShapeUnregistered,
            why: String::from("位点 trigger.shape 未登记在核心侧注册表内"),
        });
    };
    let port_req = PortRequest {
        model: String::from(MODEL),
        kind: Model::TriggerShape,
        system,
        user: render(req),
        schema_json: Some(shape_schema()),
        temperature: NARRATIVE_CORE_OVERRIDES_TEMPERATURE,
        max_new: NARRATIVE_CORE_OVERRIDES_MAX_NEW,
        timeout: None,
    };
    let ctx = Ctx {
        kind: Model::TriggerShape,
        domain: Domain::Storygen,
        run_dir: None,
    };
    let reply = crate::llm::chat_json(port, &port_req, &ctx).await?;
    rows_of(&reply)
}

/// 形制化回包的 schema 字面（`SHAPE_SCHEMA`）：行面 + 时长闭集 + 必填键。
///
/// **行面与闭集由本件自持**（一位点一套契约，§1.6 D12 ①）：四个行键名
/// （`condition` / `shift_to` / `duration` / `ttl_seconds`）与嵌套层级在本字面里，
/// 时长闭集由 [`Origin::WIRE`] 展开（闭集唯一，不另抄一份落盘串）。
fn shape_schema() -> String {
    let durations: Vec<serde_json::Value> = Origin::WIRE
        .iter()
        .map(|wire| serde_json::Value::from(*wire))
        .collect();
    serde_json::json!({
        "type": "object",
        "properties": {
            "triggers": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "condition": { "type": "string" },
                        "shift_to": { "type": "string" },
                        "duration": { "type": "string", "enum": durations },
                        "ttl_seconds": { "type": "integer" }
                    },
                    "required": ["condition", "shift_to", "duration"]
                }
            }
        },
        "required": ["triggers"]
    })
    .to_string()
}

/// 形制化的入参文本：规则文本 + 两张清单。
fn render(req: &Request<'_>) -> String {
    let mut out = String::new();
    out.push_str("规则：\n");
    for rule in req.rules {
        out.push_str("- ");
        out.push_str(rule);
        out.push('\n');
    }
    out.push_str("目标状态名：");
    out.push_str(&req.states.join("、"));
    out.push_str("\n事实键：");
    out.push_str(&req.fact_keys.join("、"));
    out
}

/// 形制化结果的载荷面（行数组的壳）。
#[derive(Deserialize)]
struct Payload {
    /// 规则行数组。
    triggers: Vec<Row>,
}

/// 从结果体取规则行数组。
///
/// 结果体是 `Failed` 态 / 载荷不是合法 JSON / 行不合法 ⇒ [`Error::Loud`]（**不**落
/// 「猜一个规则」的兜底行）。
fn rows_of(reply: &Reply) -> Result<Vec<Row>, Error> {
    if reply.state() == State::Failed {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("触发规则形制化失败（state=failed）"),
        }));
    }
    let Some(obj) = reply.obj() else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("触发规则形制化没有结构化载荷"),
        }));
    };
    let Ok(payload) = serde_json::from_str::<Payload>(obj.get()) else {
        return Err(Error::Loud(Loud {
            kind: Kind::AdapterBadJson,
            note: String::from("触发规则形制化的载荷不是合法的行数组"),
        }));
    };
    Ok(payload.triggers)
}

/// 装载触发集：谓词在此期解析（非法谓词在此期 `Err`），**装载期零求值**。
///
/// 校验序（参照实现 `decon/triggers.py:188-258`，取 strict 一支——规格 §9.5 明写
/// 非法谓词是配置错，故只落 strict）：
///
/// 1. `states` 为空 → 按 `rows` 的 `shift_to` 首次出现序派生；
/// 2. 每个 `Spec.overlay` 不含 `state` 键（禁自指）；
/// 3. 逐条：`shift_to ∈ scope.states`（闭包域）、`condition` 可解析、
///    谓词引用的键 ⊆ `scope.keys`（闭包域）、`shift_to` 已在 `states`、
///    `timed` 必带 `ttl`；
/// 4. `base` 缺省 = `states` 的字典序最小键；显式 `base` 必须在 `states` 内。
///
/// 失败面统一 [`Error::Contract`]（码字面闭集 [`Code`]）。**失败不记账**
/// （启动期注册，错了就是配置错）。
///
/// **装载期零求值**：本函数不读事实面（传空事实面也装载成功）；运行期求值的唯一入口是
/// [`Triggers::cycle`]。
pub fn load(
    base: Option<&str>,
    states: &[(String, Spec)],
    rows: &[Row],
    scope: &Scope<'_>,
) -> Result<Triggers, Error> {
    let mut table: IndexMap<Id, Spec> = IndexMap::new();
    for (name, spec) in states {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !scope.has_state(trimmed) {
            // 闭包域：状态表里的状态名只许取自当次入参的状态名清单。
            return Err(violation(
                Code::TriggerStateOutOfScope,
                String::from("状态名越界"),
            ));
        }
        if spec.overlay.contains_key("state") {
            // 禁自指：状态覆盖层不许改状态自身。
            return Err(violation(
                Code::TriggerSelfRef,
                String::from("覆盖层含 state 键"),
            ));
        }
        table.insert(Id::new(trimmed)?, spec.clone());
    }

    if table.is_empty() {
        // 缺省派生：按 rows 的 shift_to 首次出现序（插入序 = 叙事序，不重排）。
        for row in rows {
            let target = row.shift_to.trim();
            if !target.is_empty() {
                table.entry(Id::new(target)?).or_default();
            }
        }
    }

    let mut triggers: Vec<Rule> = Vec::with_capacity(rows.len());
    for row in rows {
        let target = Id::new(row.shift_to.trim())?;
        if !scope.has_state(target.as_str()) {
            // 闭包域：目标状态名只许取自当次入参的状态名清单。
            return Err(violation(
                Code::TriggerStateOutOfScope,
                String::from("目标状态名越界"),
            ));
        }
        if !table.contains_key(&target) {
            return Err(violation(
                Code::TriggerShiftUnknown,
                String::from("目标状态名不在状态表内"),
            ));
        }
        let condition = parse(&row.condition)?;
        for key in condition.keys() {
            if !scope.has_key(&key) {
                // 闭包域：谓词引用的事实键只许取自当次入参的事实键清单。
                return Err(violation(
                    Code::TriggerKeyOutOfScope,
                    String::from("事实键越界"),
                ));
            }
        }
        let ttl = match (row.duration, row.ttl) {
            (Origin::Timed, Some(seconds)) => seconds,
            (Origin::Timed, None) => {
                return Err(violation(
                    Code::TriggerTtlMissing,
                    String::from("限时态缺限时秒数"),
                ));
            }
            (_, seconds) => seconds.unwrap_or(0.0),
        };
        triggers.push(Rule {
            condition,
            shift_to: target,
            duration: row.duration,
            ttl,
        });
    }

    let base = match base {
        Some(name) if !name.trim().is_empty() => {
            let id = Id::new(name.trim())?;
            if !table.contains_key(&id) {
                return Err(violation(
                    Code::TriggerBaseUnknown,
                    String::from("基准态不在状态表内"),
                ));
            }
            id
        }
        _ => smallest(&table),
    };

    Ok(Triggers {
        active: base.clone(),
        base,
        states: table,
        triggers,
        applied_at: 0.0,
        applied_by: Origin::Base,
        applied_ttl: 0.0,
        applied_cycle: 0,
        cycle_no: 0,
    })
}

impl Triggers {
    /// 一次评估：①到期 / 跨轮回弹先行（不算跳）→ ②首中唯跳 → ③每 cycle 至多一跳。
    ///
    /// 求值只在此处发生（装载期零求值）；`now` 由调用方编排保证
    /// 「每轮的首次评估时刻」（参照实现 `decon/triggers.py:134-163`）。
    /// 返回新 `active`；无匹配保持原态。
    pub fn cycle(&mut self, facts: &BTreeMap<String, String>, now: f64) -> &Id {
        let Some(next) = self.cycle_no.checked_add(1) else {
            return &self.active;
        };
        self.cycle_no = next;

        // ① 回弹先行：message 态只保当前轮；timed 态超时即回 base；session 态不回。
        let origin = self.applied_by;
        let expired = match origin {
            Origin::Message => self.applied_cycle != self.cycle_no,
            Origin::Timed => now - self.applied_at > self.applied_ttl,
            Origin::Base | Origin::Session => false,
        };
        if expired {
            self.revert();
        }

        // ② 首中唯跳：命中即停（首中语义由遍历序 + 首个命中保证）。
        let hit = self
            .triggers
            .iter()
            .find(|rule| rule.condition.eval(facts))
            .map(|rule| (rule.shift_to.clone(), rule.duration, rule.ttl));
        if let Some((target, duration, ttl)) = hit {
            self.active = target;
            self.applied_at = now;
            self.applied_by = duration;
            self.applied_ttl = ttl;
            self.applied_cycle = self.cycle_no;
        }
        &self.active
    }

    /// 消费面：命中态的事实覆盖层覆写事实面（键面与事实面同域）。
    ///
    /// 命中态无覆盖层 ⇒ 原样返回事实面（不新建等价面以外的内容）。
    /// 覆盖层禁含 `state` 键（禁自指）由装载期保证（[`load`] 的第 2 条校验）。
    #[must_use]
    pub fn apply(&self, facts: &BTreeMap<String, String>) -> BTreeMap<String, String> {
        let mut out = facts.clone();
        if let Some(spec) = self.states.get(&self.active) {
            for (key, value) in &spec.overlay {
                out.insert(key.clone(), value.clone());
            }
        }
        out
    }

    /// 回弹到 `base`（清来源档与时长）。
    fn revert(&mut self) {
        self.active = self.base.clone();
        self.applied_by = Origin::Base;
        self.applied_ttl = 0.0;
    }
}

/// 谓词解析（RPP-1 递归下降）：返回 AST，文法违例即装载期 `Err`。
pub fn parse(text: &str) -> Result<Ast, Error> {
    let chars: Vec<char> = text.chars().collect();
    let mut sink = Sink { chars, pos: 0 };
    sink.skip_space();
    if sink.peek().is_none() {
        return Err(violation(
            Code::TriggerPredicateEmpty,
            String::from("谓词为空"),
        ));
    }
    let ast = sink.expression()?;
    sink.skip_space();
    if sink.peek().is_some() {
        return Err(violation(
            Code::TriggerPredicateTail,
            String::from("谓词有尾随内容"),
        ));
    }
    Ok(ast)
}

/// 装载期失败的唯一构造点（码字面闭集 + 理由面是自有串）。
fn violation(code: Code, why: String) -> Error {
    Error::Contract { code, why }
}

/// `states` 的字典序最小键（空表给空 id）。
fn smallest(states: &IndexMap<Id, Spec>) -> Id {
    match states.keys().min() {
        Some(id) => id.clone(),
        None => Id::empty(),
    }
}

/// 递归下降的游标（私有；只在本模块内移动）。
struct Sink {
    /// 源字符（按 `char` 索引，避免字节边界问题）。
    chars: Vec<char>,
    /// 当前读位。
    pos: usize,
}

impl Sink {
    /// 当前字符（到尾部即 `None`）。
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    /// 前移一格。
    fn bump(&mut self) {
        self.pos = self.pos.saturating_add(1);
    }

    /// 跳过空白。
    fn skip_space(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.bump();
        }
    }

    /// 吞掉给定记号（前导空白容忍）。
    fn eat(&mut self, token: &str) -> bool {
        self.skip_space();
        let mut probe = self.pos;
        for want in token.chars() {
            match self.chars.get(probe) {
                Some(got) if *got == want => probe = probe.saturating_add(1),
                _ => return false,
            }
        }
        self.pos = probe;
        true
    }

    /// 析取式：`term (|| term)*`。
    fn expression(&mut self) -> Result<Ast, Error> {
        let mut left = self.term()?;
        while self.eat("||") {
            let right = self.term()?;
            left = Ast::Or(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// 合取式：`factor (&& factor)*`。
    fn term(&mut self) -> Result<Ast, Error> {
        let mut left = self.factor()?;
        while self.eat("&&") {
            let right = self.factor()?;
            left = Ast::And(Box::new(left), Box::new(right));
        }
        Ok(left)
    }

    /// 因子：`! factor` / `( expression )` / `键` / `键 == "值"`。
    fn factor(&mut self) -> Result<Ast, Error> {
        self.skip_space();
        if self.eat("!") {
            let inner = self.factor()?;
            return Ok(Ast::Not(Box::new(inner)));
        }
        if self.eat("(") {
            let inner = self.expression()?;
            if !self.eat(")") {
                return Err(violation(
                    Code::TriggerPredicateParen,
                    String::from("括号不配对"),
                ));
            }
            return Ok(inner);
        }
        let key = self.ident()?;
        if self.eat("==") {
            let value = self.quoted()?;
            return Ok(Ast::Eq(key, value));
        }
        Ok(Ast::Key(key))
    }

    /// 点分标识符（首字符字母或下划线，其后字母 / 数字 / 下划线 / 点）。
    fn ident(&mut self) -> Result<String, Error> {
        self.skip_space();
        let Some(first) = self.peek() else {
            return Err(violation(
                Code::TriggerPredicateKey,
                String::from("谓词缺键"),
            ));
        };
        if !(first.is_alphabetic() || first == '_') {
            return Err(violation(
                Code::TriggerPredicateKey,
                String::from("谓词键不合法"),
            ));
        }
        let mut out = String::new();
        out.push(first);
        self.bump();
        while let Some(ch) = self.peek() {
            if !(ch.is_alphanumeric() || ch == '_' || ch == '.') {
                break;
            }
            out.push(ch);
            self.bump();
        }
        if out.is_empty() {
            return Err(violation(
                Code::TriggerPredicateKey,
                String::from("谓词键为空"),
            ));
        }
        Ok(out)
    }

    /// 双引号串（比较值）。
    fn quoted(&mut self) -> Result<String, Error> {
        self.skip_space();
        if !self.eat("\"") {
            return Err(violation(
                Code::TriggerPredicateQuote,
                String::from("比较值不是双引号串"),
            ));
        }
        let mut out = String::new();
        loop {
            let Some(ch) = self.peek() else {
                return Err(violation(
                    Code::TriggerPredicateQuote,
                    String::from("比较值未闭合"),
                ));
            };
            self.bump();
            if ch == '"' {
                return Ok(out);
            }
            out.push(ch);
        }
    }
}
