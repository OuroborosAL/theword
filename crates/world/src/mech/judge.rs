//! `crate::mech::judge` —— 判定面：K 票 × 四步判定链、类型化结果面、失败票三态。
//!
//! 纪律：

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use kernel::engine::schedule::{self, Config as ScheduleConfig};
use kernel::schema::consts::Model;
use kernel::schema::model::{Class, Digest};
use kernel::schema::port::{Ask, Cancel, Request};
use kernel::schema::schema_actor::Need;
use kernel::schema::tuning::WORLD_MECH_JUDGE_TEMPERATURE;
use serde::{Deserialize, Serialize};

use crate::mech::config::{Error as Flaw, Snapshot};
use crate::mech::{Config, Error};

/// 判定链步名闭集（四步）：定义点在 L0 配置面（`crate::mech::config::Step`），本模块按单源
/// 纪律**再导出**，不另持第二份步名表（配置段 `judge.steps` 在装配期按同一闭集校验，
/// 表外步名即 `Err`）。
pub use crate::mech::config::Step;

// 判定类型闭集：两值（胜票 / 败票）。
//
// 旧名是复合名 `VerdictType`（`specs/world_mech.md:229-274` 与 `04-世界推演.md:451-452`
// 逐字如此写），按 E04 的修法改为单词名 `Kind`——「判定」这层语义由模块路径
// `crate::mech::judge::` 承担，`Kind` 只承担「哪种判定」；同模块的 `Verdict`（一票的
// 归约产物）与 `Kind`（该产物的两值类型）因此不再靠词形冗余区分。
// **同步状态**：台账与规格均已落 `VerdictType → Kind`（E06 已绿）——`grep -rn
// 'VerdictType' refactor-spec-v2 --include=*.md`（排除 `_work/` 与 `_audit_tmp/`）零命中；
// 消费方 `crate::asm::engine`（`use` 与 `Kind::Defeat`）也已按新名引用。
//
// 词面沿用参照实现 `worldsim/judge.py:65` 的 `_CLASSIFY_WORDS = ("成", "败")`：
// 胜侧词面「成」、败侧词面「败」。败侧是规格唯一点名的一侧（`04-世界推演.md:266`
// 本 crate 不得自造词面（如 `victory` / `success`）。
//
// 变体序 = 表序 = 协议序：平票时按此序取先者（参照实现的平票优先序口径）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Kind {
    Win => "成",
    Defeat => "败",
});

// 票态闭集：两值（`ok` / `failed`）。
//
// 落盘字面取参照实现 `worldsim/judge.py:61` 的 `AF_TICKET_STATES = ("ok", "failed")`。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(State {
    Ok => "ok",
    Failed => "failed",
});

// 回合判定态闭集：两值（`ok` / `no_judgement`）。
//
// 落盘字面取参照实现 `worldsim/judge.py:62` 的 `AF_JUDGE_STATES = ("ok", "no_judgement")`。
// 本类型是**回合判定态**；票态是 [`State`]，两者不混用（台账消歧 `State#2@judge` → `Voted`）。
// 注：闭集由宏展开，宏调用处挂 `///` 会被 rustdoc 判为「宏调用不生成文档」；先例见
// `kernel_schema/src/material_pack.rs:25-26`。
kernel::wire_closed_set!(Voted {
    Ok => "ok",
    NoJudgement => "no_judgement",
});

/// 失败原因闭集：两态。
///
/// 手写而不走 `kernel::wire_closed_set!`：该宏只展开**无载荷**变体，本闭集的
/// `Parse` 带载荷（参照实现的 `reason` 字段有值）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// 预算闸拒收（回合槽位耗尽）。
    Budget,
    /// 解析失败（原因短语）。
    Parse(&'static str),
}

/// 分类结果面：四步链第一步的产物。
#[derive(Clone, Debug, PartialEq)]
pub struct Classify {
    /// 判定类型（胜 / 败）。
    pub result: Kind,
    /// 理由（判「败」时必非空）。
    pub why: String,
    /// 防御（角色的防御机制名）。
    pub defense: String,
    /// 驱力增量（键取 L1 `kernel::schema::schema_actor::Need` 四键闭集）。
    pub drive_delta: BTreeMap<Need, f64>,
    /// 是否触发超我违规。
    pub superego_violation: bool,
    /// 置信度。
    pub confidence: f64,
    /// 证据条目。
    pub evidence: Vec<String>,
}

/// 判定结果面：一票的归约产物。
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    /// 判定类型（胜 / 败）。
    pub r#type: Kind,
    /// 防御。
    pub defense: String,
    /// 驱力增量。
    pub drive_delta: BTreeMap<Need, f64>,
    /// 是否触发超我违规。
    pub superego_violation: bool,
    /// 判定文本。
    pub text: String,
    /// 是否重大事件（**由构造期派生**，调用方不得另算）。
    pub is_major: bool,
}

impl Verdict {
    /// `is_major` 的**唯一**派生口径：`败` 或超我违规即为重大。
    #[must_use]
    pub fn is_major(verdict_type: Kind, superego_violation: bool) -> bool {
        verdict_type == Kind::Defeat || superego_violation
    }
}

/// 一票：票态 + 类型 + 失败原因 + 判定结果。
#[derive(Clone, Debug, PartialEq)]
pub struct Ticket {
    /// 票序号（K 票的独立编号）。
    pub vote: u32,
    /// 票态（`Ok` / `Failed`）。
    pub state: State,
    /// 判定类型（失败票恒为 `None`）。
    pub r#type: Option<Kind>,
    /// 失败原因（`Ok` 票以 `Why::Parse("ok")` 占位，见 [`Why`] 的待定口径）。
    pub reason: Why,
    /// 判定结果（失败票恒为 `None`）。
    pub verdict: Option<Verdict>,
}

/// 归约结果：回合判定态 + 判定结果。
///
/// **规格未给归约面的类型名与签名**（§3.5 只给「归约只数 `State::Ok` 的票」「全败 ⇒
/// `Voted::NoJudgement` 且 `verdict == None`」两条结果规则）：本件按最小实现落一个
/// 具名结构 + 一个纯函数 [`tally`]，字段面恰两项。
#[derive(Clone, Debug, PartialEq)]
pub struct Tally {
    /// 回合判定态。
    pub state: Voted,
    /// 判定结果（全败 ⇒ `None`，不冒充默认判定）。
    pub verdict: Option<Verdict>,
}

/// 判解体：无类型参数、**不持端口**。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Judge;

/// 回合计划面（只读视图）。
///
/// **跨 crate 落点说明**：`world_mech` 不得依赖 `world_asm`（`02-crate与目标文件.md:54-55-42`），
/// 而 `crate::asm::turn::Plan` 的五个字段全私有、无访问器，故本模块按本计划 notes 第 2 条
/// 的口径落一个**只读视图**，字段语义与 `crate::asm::turn::Plan` 一一对应：由
/// `crate::asm::engine` 在调用处做一次视图转换后传入。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// 行动者名。
    pub who: String,
    /// 行为类别（落盘字面；本模块不复制 `crate::asm::turn::Kind` 闭集）。
    pub kind: &'static str,
    /// 行动描述。
    pub action: String,
    /// 在场他人（逐人闭集判定问询的对象）。
    pub others: Vec<String>,
}

/// 判定面的只读环境与约束上下文（补足天况/地点/规则/生理摘要，避免判定器对黑夜或沙尘暴失明）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnvCtx {
    /// 行动者当前地点。
    pub location: Option<String>,
    /// 当前五档天况文案（如 `无风` / `沙尘暴`）。
    pub weather_text: Option<String>,
    /// 当前环境天光（0.0–1.0）。
    pub ambient_light: Option<f64>,
    /// 世界观约束规则摘要。
    pub rules: Vec<String>,
    /// 行动者关键驱力值。
    pub needs: BTreeMap<String, f64>,
    /// 行动者当前暴露剂量。
    pub exposure_dose: Option<f64>,
    /// 行动者未清债务数量。
    pub debts_count: usize,
}

/// 回合上下文（perceive 产出，判定面只读）。
#[derive(Clone, Debug)]
pub struct Ctx<'a> {
    /// 回合时刻（小时）。
    pub time: Option<f64>,
    /// 声誉值。
    pub reputation: f64,
    /// perceive 产出的状态摘要。
    pub digest: Digest,
    /// 装配期配置快照（只读）。
    pub cfg: &'a Snapshot,
    /// 调度侧配置（只读）：预算五档的取档口径。
    pub schedule: &'a ScheduleConfig,
    /// 取消句柄（与 `World` 持的是同一份）。
    pub cancel: Cancel,
    /// 回合类（预算档的选档输入）。
    pub class: Class,
    /// 可选环境/规则上下文（`None` 时退化为纯基础字段）。
    pub env: Option<EnvCtx>,
}

/// 判定面的请求模型名（占位）。
///
/// 规格未给判定面的模型名（四份冻结 YAML 里也没有该键）：机制件不做提示词工程、
/// 也不选模型（`02-crate与目标文件.md:163`），故本件取一个占位串；端口实现
/// （`app::wiring`，唯一构造 `Ask` 实现的地方）可在收到 `Request` 后改写模型名。
const MODEL: &str = "world-judge";

// 判定面的采样温度与单次生成上限（占位；规格未给该键）：定义点已迁入
// `WORLD_MECH_JUDGE_TEMPERATURE` / `WORLD_MECH_JUDGE_MAX_NEW`（原名 `TEMPERATURE` /
// `MAX_NEW` 跨 crate 重名，消歧前缀 `WORLD_MECH` + 文件词 `JUDGE`）。

/// 代理问询的答案闭集（两值；参照实现 `worldsim/judge.py:66` 的 `_AGENCY_WORDS`）。
const AGENCY_WORDS: [&str; 2] = ["Yes", "No"];

impl Judge {
    /// 判定链主入口：按配置跑 K 票并给出判定结果。
    ///
    /// 参照实现在票数足以定局时提前收口（`worldsim/judge.py:290-294`，判据是「冠军不可
    /// 超越」）——那是省出站的优化，不改变归约结果；本件按 K 票跑满，归约口径与参照
    /// 逐字一致。
    pub async fn resolve(
        &self,
        ctx: &Ctx<'_>,
        plan: &Plan,
        port: &dyn Ask,
    ) -> Result<Verdict, Error> {
        let cfg = ctx.cfg.judge().map_err(config_error)?;
        let k = votes_of(&cfg)?;
        let mut tickets: Vec<Ticket> = Vec::new();
        for vote in 0..k {
            if ctx.cancel.is_cancelled() {
                return Err(cancel_error());
            }
            tickets.push(self.vote(ctx, plan, port, vote).await?);
        }
        let tally = tally(&tickets);
        if let Some(verdict) = tally.verdict {
            return Ok(verdict);
        }
        // 无常态票：预算拒收优先（回合该中断），否则是解析 / 硬失败。
        if tickets
            .iter()
            .any(|ticket| ticket.state == State::Failed && ticket.reason == Why::Budget)
        {
            return Err(Error::BudgetExhausted {
                turn_class: ctx.class,
            });
        }
        Err(reply_error())
    }

    /// 一票：跑四步链并产出票（失败票不当票）。
    ///
    /// **规格未给该函数**（§3.5 只给了票面 `Ticket` 与结果规则）：本件按最小实现落它——
    /// K 票的调用点（[`Judge::resolve`]）逐票跑本函数，再经 [`tally`] 归约；失败票（预算
    /// / 解析 / 硬失败）恒为 `State::Failed`，且**不**折常态票。
    ///
    /// **错误面**：配置面失败（读不到判定段 / 预算档）**不是**票——它是不可恢复的装配期
    /// 错误，原样上抛 `Err(Error::Config { .. })`，不折成 `Why::Parse`（E34：把配置错伪装
    /// 成解析失败会让调用方把「配置坏了」误判为「模型输出坏了」）。
    pub async fn vote(
        &self,
        ctx: &Ctx<'_>,
        plan: &Plan,
        port: &dyn Ask,
        vote: u32,
    ) -> Result<Ticket, Error> {
        self.run(ctx, plan, port, vote).await
    }

    /// 四步链的内部执行：产出票；**只**配置面失败走 `Err`（票面失败不抛错）。
    async fn run(
        &self,
        ctx: &Ctx<'_>,
        plan: &Plan,
        port: &dyn Ask,
        vote: u32,
    ) -> Result<Ticket, Error> {
        // 预算档取自调度侧配置（槽位计数只有这一份）。
        let slots_total =
            schedule::budget_for(ctx.schedule, ctx.class).map_err(|_| Error::Config {
                origin: PathBuf::from("schedule.budget_tiers"),
                line: 0,
                why: Config::MissingKey {
                    key: "schedule.budget_tiers",
                },
            })?;
        let mut slots = Slots {
            total: slots_total,
            used: 0,
        };
        // 步序取自配置快照的 judge 段（`cfg.judge.steps`；表外 / 残缺 / 乱序在读取面即拒）。
        let judge_cfg = ctx.cfg.judge().map_err(config_error)?;
        if judge_cfg.steps.as_slice() != Step::ALL {
            return Err(Error::Config {
                origin: PathBuf::from("judge.steps"),
                line: 0,
                why: Config::OutOfRange { key: "judge.steps" },
            });
        }
        let mut classify: Option<Classify> = None;
        let mut cause = String::new();
        let mut consequences: Vec<String> = Vec::new();
        let mut agency: BTreeMap<String, String> = BTreeMap::new();
        for step in judge_cfg.steps.iter().copied() {
            if ctx.cancel.is_cancelled() {
                return Err(cancel_error());
            }
            // ① 预算闸：取不到票 ⇒ 预算耗尽（提前返回，drop-guard 归还配额）。
            let Some(mut guard) = slots.try_acquire() else {
                return Ok(failed(vote, Why::Budget));
            };
            // ② 缓存步在装配面（缓存装饰器包成 `&dyn Ask`）⇒ 本模块内不再有第二跳；
            //    ③ 出站：注入的端口调用。
            let request = build_request(step, ctx, plan);
            let reply = match port.ask(&request).await {
                Ok(reply) => reply,
                // 硬失败（`Loud`）由本模块吸收成失败票，不让回合崩（§3.5 错误面）。
                // 取消不是票面失败：上抛 Config，让回合按 RC03 口径中止。
                Err(_) if ctx.cancel.is_cancelled() => return Err(cancel_error()),
                Err(_) => return Ok(failed(vote, Why::Parse("loud"))),
            };
            if ctx.cancel.is_cancelled() {
                return Err(cancel_error());
            }
            match step {
                Step::Classify => {
                    let Some(parsed) = parse_classify(&reply.text, judge_cfg.drive_delta_limit)
                    else {
                        return Ok(failed(vote, Why::Parse("classify")));
                    };
                    classify = Some(parsed);
                }
                Step::Cause => {
                    let Some(parsed) = parse_cause(&reply.text) else {
                        return Ok(failed(vote, Why::Parse("cause")));
                    };
                    cause = parsed;
                }
                Step::Consequences => {
                    let Some(parsed) = parse_consequences(&reply.text) else {
                        return Ok(failed(vote, Why::Parse("consequences")));
                    };
                    consequences = parsed;
                }
                Step::Agency => {
                    let Some(parsed) = parse_agency(&reply.text, plan) else {
                        return Ok(failed(vote, Why::Parse("agency")));
                    };
                    agency = parsed;
                }
            }
            // 出站成功 ⇒ 该槽位消费掉（配额不再归还）。
            guard.commit();
        }
        let Some(classify) = classify else {
            return Ok(failed(vote, Why::Parse("classify")));
        };
        let verdict = Verdict {
            r#type: classify.result,
            defense: classify.defense,
            drive_delta: classify.drive_delta,
            superego_violation: classify.superego_violation,
            text: assemble_text(&cause, &consequences, &agency),
            is_major: Verdict::is_major(classify.result, classify.superego_violation),
        };
        Ok(Ticket {
            vote,
            state: State::Ok,
            r#type: Some(classify.result),
            reason: Why::Parse("ok"),
            verdict: Some(verdict),
        })
    }
}

/// 归约：票集合 ⇒ 回合判定态 + 判定结果。
///
/// 1. 失败票不折常态票——只数 `State::Ok` 的票；全败 ⇒ `Voted::NoJudgement` 且
///    `verdict == None`（不冒充默认判定）。
/// 2. 多数决取判定类型；平票按协议序（[`Kind::ALL`] 的表序，即「成」先）取先者。
///
/// **规格未给该函数**（签名与类型名是实现期定夺，见 [`Tally`] 的说明）。
#[must_use]
pub fn tally(tickets: &[Ticket]) -> Tally {
    let mut counts: BTreeMap<Kind, u32> = BTreeMap::new();
    for ticket in tickets {
        if ticket.state != State::Ok {
            continue;
        }
        let Some(kind) = ticket.r#type else {
            continue;
        };
        let counter = counts.entry(kind).or_insert(0);
        *counter = counter.saturating_add(1);
    }
    // 协议序取先者：变体序 = 表序（`Kind::ALL`）。
    let mut winner: Option<(Kind, u32)> = None;
    for kind in Kind::ALL.iter().copied() {
        let count = counts.get(&kind).copied().unwrap_or(0);
        if count == 0 {
            continue;
        }
        let better = match winner {
            None => true,
            Some((_, best)) => count > best,
        };
        if better {
            winner = Some((kind, count));
        }
    }
    let Some((kind, _)) = winner else {
        return Tally {
            state: Voted::NoJudgement,
            verdict: None,
        };
    };
    let verdict = tickets
        .iter()
        .find(|ticket| ticket.state == State::Ok && ticket.r#type == Some(kind))
        .and_then(|ticket| ticket.verdict.clone());
    Tally {
        state: Voted::Ok,
        verdict,
    }
}

/// 票数：`votes_high_enabled ? votes_high : 1`（参照实现 `worldsim/judge.py:287`）。
///
/// 取值面 fail-fast：启用高关注票制时 `votes_high` 必须是 `[1, u32::MAX]` 内的整数值，
/// 否则 `Err(Error::Config { why: Config::OutOfRange { key: "judge.votes_high" } })`
/// —— 不取兜底票数继续跑（E34：兜底值会把配置错静默成「一票」）。
fn votes_of(cfg: &crate::mech::config::Judge) -> Result<u32, Error> {
    if !cfg.votes_high_enabled {
        return Ok(1);
    }
    let raw = cfg.votes_high;
    if !raw.is_finite() || raw < 1.0 || raw.fract() != 0.0 || raw > f64::from(u32::MAX) {
        return Err(Error::Config {
            origin: PathBuf::from("judge.votes_high"),
            line: 0,
            why: Config::OutOfRange {
                key: "judge.votes_high",
            },
        });
    }
    Ok(whole(raw))
}

/// `f64` → `u32` 的整值截断（调用处已把值域闸在 `[1, u32::MAX]` 且无小数部分）。
#[expect(
    clippy::cast_possible_truncation,
    reason = "值域已闸在 [1, u32::MAX] 且 fract() == 0，落在 u32 域内"
)]
fn whole(value: f64) -> u32 {
    value as u32
}

/// 失败票：`Ok` 票的镜像面（类型恒 `None`、判定结果恒 `None`）。
fn failed(vote: u32, reason: Why) -> Ticket {
    Ticket {
        vote,
        state: State::Failed,
        r#type: None,
        reason,
        verdict: None,
    }
}

/// 判定链解析失败 / 硬失败在 `Result` 面上的落点（见 [`Judge::resolve`] 的失败映射）。
fn reply_error() -> Error {
    Error::Config {
        origin: PathBuf::from("llm-reply"),
        line: 0,
        why: Config::Syntax { line: 0 },
    }
}

/// 取消不是判定缺席：上抛非 `llm-reply` 的 `Error::Config`，回合按配置失败口径中止。
fn cancel_error() -> Error {
    Error::Config {
        origin: PathBuf::from("cancel"),
        line: 0,
        why: Config::MissingKey { key: "cancel" },
    }
}

/// 回合内判定槽位（私有）：槽位计数只有这一份（回合预算闸 + 回合账）。
#[derive(Debug)]
struct Slots {
    /// 本回合可用槽数（取自 `kernel::engine::schedule::budget_for`）。
    total: u32,
    /// 已占用槽数。
    used: u32,
}

impl Slots {
    /// 取一个槽位：取不到即 `None`（预算耗尽）。
    fn try_acquire(&mut self) -> Option<Guard<'_>> {
        if self.used >= self.total {
            return None;
        }
        self.used += 1;
        Some(Guard {
            slots: self,
            keep: false,
        })
    }
}

/// 预算票：drop-guard——提前返回（`?` / 早退）时由 `Drop` 归还配额，成功出站后
/// [`Guard::commit`] 把该槽位消费掉。
#[derive(Debug)]
struct Guard<'a> {
    /// 槽位计数（归还时写回）。
    slots: &'a mut Slots,
    /// 是否已消费（消费后 `Drop` 不归还）。
    keep: bool,
}

impl Guard<'_> {
    /// 消费该槽位（成功出站后调用）。
    fn commit(&mut self) {
        self.keep = true;
    }
}

impl<'a> Drop for Guard<'a> {
    fn drop(&mut self) {
        if !self.keep {
            self.slots.used = self.slots.used.saturating_sub(1);
        }
    }
}

/// 步 → LLM 位点 kind（一一对应；映射固定在本模块内，不另建第二份四值闭集）。
fn llm_kind(step: Step) -> Model {
    match step {
        Step::Classify => Model::JudgeClassify,
        Step::Cause => Model::JudgeCause,
        Step::Consequences => Model::JudgeConsequences,
        Step::Agency => Model::JudgeAgency,
    }
}

/// 步 → 请求的 `system` 文本（本模块内持有，不引提示词注册表、不读提示词文件）。
///
/// **公式化口径**（四步各一条判定式；阶段①裁决：四步提示词单点归本模块自持）：
///
/// - 每条文本只给四样东西：**判定对象与判定式**、**什么算通过**、**判不出时的缺省
///   行为**、**输出契约里 schema 承担不了的那部分**（引用域 / 非空 / 顺序 / 条件式）。
/// - **不重复 schema 已承担的面**（[`schema_of`] 已给：判定结果的二值闭集、后果条数的
///   下限、答复的二值闭集）——提示词只补内容约束与引用域。
/// - **不写示例**（不写占位名样例、不写示例 JSON）：旧项目实测「模型照抄示例形」造成
///   137 条括号包裹污染 + 201 条尾部标点残片。
/// - **不写紧凑排版教学**（旧件「整个 JSON 一行写完、键值紧凑不换行」那一类文本）：本
///   模块的产出是结构化回包，排版由 schema 与解析面管，不由提示词教。
/// - **不写词表**（不写「哪些字算 X」的判定表）：取值域与引用域一律取类型层闭集
///   （如驱力键取 [`Need`] 的落盘串，本模块不持第二份字面）。
/// - **缺省行为与解析面同口径**：四步的「判不出」缺省一律取**本步给不出结论**（留空 /
///   不答 / 键缺席），分别命中既有解析闸（[`parse_classify`] 判「败」而 `why` 空、
///   [`parse_cause`] 成因为空、[`parse_consequences`] 条目有空白、[`parse_agency`]
///   覆盖不全）⇒ 本票失败 ⇒ 判定缺席（**不冒充默认判定**）。提示词与解析面因此不
///   各说一套：缺省即「无结论」。
fn system_of(step: Step) -> String {
    let mut out = String::with_capacity(768);
    match step {
        Step::Classify => {
            out.push_str(
                "判据（逐条满足；判不出走末条缺省）：\n\
                 ① 判定对象：本次行动（行动者 + 行为类别 + 行动描述 + 上下文摘要）是否达成其预期结果。\n\
                 ② 判定式：达成 ⇒ 判定结果取「成」；未达成 ⇒ 取「败」。判定只依据本回合上下文给出的事实，\
                 不依据对人物的一般印象、对行动的常见预期或对后续的推测。\n\
                 ③ 追问条件（条件式，两支互斥）：判定结果为「败」时 why 必非空，须写明未达成的具体阻因\
                 （哪一步没走通、缺哪个条件、被什么挡住）；判定结果为「成」时 why 可为空串。\n\
                 ④ defense：取本次行动中实际起作用的防御机制名；本次行动未动用任何防御机制 ⇒ 空串；\
                 不得填未起作用的防御。\n\
                 ⑤ drive_delta：键只取驱力键闭集（",
            );
            let _ = write!(out, "{}", Need::WIRE.join("、"));
            out.push_str(
                "），不得新增键、不得改写键名；值取本次行动对该驱力的增减量\
                 （正负皆可，无影响则不给该键）。\n\
                 ⑥ superego_violation：本次行动违反超我要求 ⇒ true；未违反 ⇒ false；\
                 上下文不足以认定违反 ⇒ false（缺省按未违反处理）。\n\
                 ⑦ confidence：取 [0,1] 区间实数，表达本次判定的确信程度；证据不足 ⇒ 取 0。\n\
                 ⑧ evidence：逐条给出本次判定的文本依据（每条一句、条条非空、只引本回合上下文里的内容）；\
                 无文本依据 ⇒ 空数组。\n\
                 ⑨ 判不出时的缺省行为（末条优先于③的败分支）：上下文不足以判定本次行动是否达成 ⇒ \
                 本步给不出结论：判定结果取「败」、why 留空串、confidence 取 0、evidence 给空数组、\
                 defense 给空串、drive_delta 给空对象、superego_violation 取 false。留空即无结论\
                 （宁缺勿编）：不得编造理由，不得把 confidence 写成高值。\n",
            );
        }
        Step::Cause => {
            out.push_str(
                "判据（逐条满足；判不出走末条缺省）：\n\
                 ① 判定对象：本次行动的直接成因（是什么使这次行动得以发生、或使它走到这一步）。\n\
                 ② 判定式：上下文给得出成因 ⇒ 输出一句成因；成因只针对本次行动，\
                 不写成对人物或事件的一般评价、不写成背景叙述。\n\
                 ③ 句式：一句之内说完，不得含换行、不得含分号（解析面按单句拒收含换行或分号的成因）。\n\
                 ④ 什么算通过：给出一句非空成因即本步成立。\n\
                 ⑤ 判不出时的缺省行为：上下文给不出成因 ⇒ cause 留空串（宁缺勿编）\
                 ⇒ 本步不成立（成因为空即无结论）。\n",
            );
        }
        Step::Consequences => {
            out.push_str(
                "判据（逐条满足；判不出走末条缺省）：\n\
                 ① 判定对象：本次行动导致的后果（本次行动的直接后果，以及由它引出的后续后果）。\n\
                 ② 判定式：按「先直接后果、后后续后果」的顺序逐条给；每条只写一条后果；条条非空；\
                 条数按 schema 给足（不得少于 schema 的条数下限）。\n\
                 ③ 引用域：每条后果只针对本次行动，不写与本次行动无关的泛论，不写对人物的评语。\n\
                 ④ 什么算通过：条目条数达 schema 的下限、条条非空、顺序为直接后果在前，即本步成立。\n\
                 ⑤ 判不出时的缺省行为：上下文不足以判定具体后果 ⇒ 按 schema 的条数给出条目，\
                 但每条留空串（宁缺勿编）⇒ 本步不成立（条目有空白即无结论）。\n",
            );
        }
        Step::Agency => {
            out.push_str(
                "判据（逐条满足；判不出走末条缺省）：\n\
                 ① 判定对象：对在场他人逐人判断是否有主动责任（谁促成了本次行动、谁只是在场）。\n\
                 ② 判定式：逐人独立判断，互不影响；有主动责任取 schema 二值中表示肯定的那一个，\
                 无主动责任取表示否定的那一个。\n\
                 ③ 覆盖（不漏人）：answers 的键集合必须恰好等于在场他人名单——逐一给全，不漏人，\
                 也不得出现名单以外的人。\n\
                 ④ 引用域：判断只依据本次行动中与该人的实际互动，不依据身份、地位或对该人的印象。\n\
                 ⑤ 什么算通过：键集合与在场他人名单逐项相等、每个值取 schema 二值之一，即本步成立。\n\
                 ⑥ 判不出时的缺省行为：某人判不出是否有主动责任 ⇒ 该人在 answers 里不出现\
                 （宁缺勿猜）⇒ 本步不成立（覆盖不全即无结论）。\n",
            );
        }
    }
    out
}

/// 步 → 请求的 `schema_json` 文本（结构化输出的键面在此固定）。
fn schema_of(step: Step) -> &'static str {
    match step {
        Step::Classify => {
            concat!(
                r#"{"type":"object","additionalProperties":false,"required":["result","why","defense","drive_delta","#,
                r#""superego_violation","confidence","evidence"],"properties":{"result":"#,
                r#"{"type":"string","enum":["成","败"]},"why":{"type":"string"},"#,
                r#""defense":{"type":"string"},"drive_delta":{"type":"object","additionalProperties":false,"properties":{"#,
                r#""libido_supply":{"type":"number"},"narcissistic_supply":{"type":"number"},"#,
                r#""safety":{"type":"number"},"superego_pressure":{"type":"number"}}},"#,
                r#""superego_violation":{"type":"boolean"},"confidence":{"type":"number","minimum":0,"maximum":1},"#,
                r#""evidence":{"type":"array","items":{"type":"string"}}}}"#,
            )
        }
        Step::Cause => {
            r#"{"type":"object","additionalProperties":false,"required":["cause"],"properties":{"cause":{"type":"string"}}}"#
        }
        Step::Consequences => {
            concat!(
                r#"{"type":"object","additionalProperties":false,"required":["items"],"properties":{"items":"#,
                r#"{"type":"array","minItems":3,"items":{"type":"string"}}}}"#,
            )
        }
        Step::Agency => {
            concat!(
                r#"{"type":"object","additionalProperties":false,"required":["answers"],"properties":{"answers":"#,
                r#"{"type":"object","additionalProperties":"#,
                r#"{"type":"string","enum":["Yes","No"]}}}}"#,
            )
        }
    }
}

/// 步 → 请求的 `user` 文本（回合上下文 + 计划面拼装；格式化进已有 `String`）。
fn user_of(step: Step, ctx: &Ctx<'_>, plan: &Plan) -> String {
    let mut out = String::with_capacity(256);
    match ctx.time {
        Some(time) => {
            let _ = writeln!(out, "时刻：{time}");
        }
        None => {
            let _ = writeln!(out, "时刻：未知");
        }
    }
    let _ = writeln!(out, "声誉：{}", ctx.reputation);
    let _ = writeln!(out, "摘要：{}", ctx.digest.to_hex());
    let _ = writeln!(out, "行动者：{}", plan.who);
    let _ = writeln!(out, "行为类别：{}", plan.kind);
    let _ = writeln!(out, "行动：{}", plan.action);
    if !plan.others.is_empty() {
        let _ = writeln!(out, "在场他人：{}", plan.others.join("、"));
    }
    if let Some(env) = ctx.env.as_ref() {
        if let Some(loc) = env.location.as_deref()
            && !loc.is_empty()
        {
            let _ = writeln!(out, "地点：{loc}");
        }
        if let Some(weather) = env.weather_text.as_deref()
            && !weather.is_empty()
        {
            let _ = writeln!(out, "天况：{weather}");
        }
        if let Some(light) = env.ambient_light {
            let _ = writeln!(out, "天光：{light:.2}");
        }
        if let Some(dose) = env.exposure_dose
            && dose > 0.0
        {
            let _ = writeln!(out, "暴露剂量：{dose:.2}");
        }
        if env.debts_count > 0 {
            let _ = writeln!(out, "未清债务：{} 条", env.debts_count);
        }
        if !env.needs.is_empty() {
            let parts: Vec<String> = env
                .needs
                .iter()
                .map(|(k, v)| format!("{k}={v:.2}"))
                .collect();
            let _ = writeln!(out, "驱力：{}", parts.join("、"));
        }
        if !env.rules.is_empty() {
            let _ = writeln!(out, "世界规则：{}", env.rules.join("；"));
        }
    }
    match step {
        Step::Classify => {
            let _ = write!(out, "请判定本次行动是否达成，并按 schema 给回包。");
        }
        Step::Cause => {
            let _ = write!(out, "请给出本次行动的单句成因，并按 schema 给回包。");
        }
        Step::Consequences => {
            let _ = write!(out, "请给出本次行动的后果条目，并按 schema 给回包。");
        }
        Step::Agency => {
            let _ = write!(
                out,
                "请对在场他人逐人回答是否有主动责任，并按 schema 给回包。"
            );
        }
    }
    out
}

/// 步 → 出站请求。
fn build_request(step: Step, ctx: &Ctx<'_>, plan: &Plan) -> Request {
    Request {
        model: MODEL.to_string(),
        kind: llm_kind(step),
        system: system_of(step),
        user: user_of(step, ctx, plan),
        schema_json: Some(schema_of(step).to_string()),
        temperature: WORLD_MECH_JUDGE_TEMPERATURE,
        timeout: None,
    }
}

/// `classify` 步的回包键面（七键闭合；规格 §3.5 的 `Classify` 类型面逐字）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Grade {
    /// 判定类型（落盘词面「成」/「败」）。
    result: Kind,
    /// 理由。
    why: String,
    /// 防御。
    defense: String,
    /// 驱力增量。
    drive_delta: BTreeMap<Need, f64>,
    /// 超我违规。
    superego_violation: bool,
    /// 置信度。
    confidence: f64,
    /// 证据。
    evidence: Vec<String>,
}

/// `cause` 步的回包键面（一键闭合）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Origin {
    /// 单句成因。
    cause: String,
}

/// `consequences` 步的回包键面（一键闭合）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Effect {
    /// 后果条目。
    items: Vec<String>,
}

/// `agency` 步的回包键面（一键闭合）。
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    /// 逐人回答。
    answers: BTreeMap<String, String>,
}

/// 解析 `classify` 回包；不合形即 `None`（票面失败，不抛错）。
fn parse_classify(text: &str, drive_delta_limit: f64) -> Option<Classify> {
    let reply: Grade = serde_json::from_str(text).ok()?;
    // 判「败」必追问 why（参照实现 `worldsim/judge.py:123`）。
    if reply.result == Kind::Defeat && reply.why.trim().is_empty() {
        return None;
    }
    if !reply.confidence.is_finite() || !(0.0..=1.0).contains(&reply.confidence) {
        return None;
    }
    let check_limit = drive_delta_limit.is_finite() && drive_delta_limit > 0.0;
    for value in reply.drive_delta.values() {
        if !value.is_finite() {
            return None;
        }
        if check_limit && value.abs() > drive_delta_limit {
            return None;
        }
    }
    Some(Classify {
        result: reply.result,
        why: reply.why,
        defense: reply.defense,
        drive_delta: reply.drive_delta,
        superego_violation: reply.superego_violation,
        confidence: reply.confidence,
        evidence: reply.evidence,
    })
}

/// 解析 `cause` 回包；不合形即 `None`（单句：禁换行、禁分号）。
fn parse_cause(text: &str) -> Option<String> {
    let reply: Origin = serde_json::from_str(text).ok()?;
    let cause = reply.cause;
    if cause.trim().is_empty() || cause.contains('\n') || cause.contains(';') {
        return None;
    }
    Some(cause)
}

/// 解析 `consequences` 回包；不合形即 `None`（至少三条、条条非空）。
fn parse_consequences(text: &str) -> Option<Vec<String>> {
    let reply: Effect = serde_json::from_str(text).ok()?;
    if reply.items.len() < 3 || reply.items.iter().any(|item| item.trim().is_empty()) {
        return None;
    }
    Some(reply.items)
}

/// 解析 `agency` 回包；不合形即 `None`（逐人闭集：答问覆盖在场他人去重集合，答案只取 Yes / No）。
fn parse_agency(text: &str, plan: &Plan) -> Option<BTreeMap<String, String>> {
    let reply: Answer = serde_json::from_str(text).ok()?;
    let expected: std::collections::BTreeSet<&str> =
        plan.others.iter().map(String::as_str).collect();
    let mut answers = BTreeMap::new();
    for (who, answer) in &reply.answers {
        if !expected.contains(who.as_str()) {
            return None;
        }
        if !AGENCY_WORDS.contains(&answer.as_str()) {
            return None;
        }
        answers.insert(who.clone(), answer.clone());
    }
    if answers.len() != expected.len() {
        return None;
    }
    Some(answers)
}

/// 拼装判定文本（因 / 果 / 能）。
fn assemble_text(
    cause: &str,
    consequences: &[String],
    agency: &BTreeMap<String, String>,
) -> String {
    let mut out = String::with_capacity(128);
    let _ = write!(out, "因：{cause}");
    let _ = write!(out, "；果：{}", consequences.join("、"));
    let _ = write!(out, "；能：");
    for (who, answer) in agency {
        let _ = write!(out, "{who}={answer}、");
    }
    out
}

/// 配置段读取失败 → crate 级错误根（`config::Error` → `crate::mech::Error::Config`）。
///
/// **规格未给该映射**（§3.5 只说「判定链读配置失败面」是 `Error::Config`）：
/// `BadYaml` 逐字转；`BadValue` 无路径，origin 记出错的键名。
fn config_error(err: Flaw) -> Error {
    match err {
        Flaw::BadYaml { origin, line, why } => Error::Config { origin, line, why },
        Flaw::BadValue { key, why } => Error::Config {
            origin: PathBuf::from(key),
            line: 0,
            why,
        },
    }
}
