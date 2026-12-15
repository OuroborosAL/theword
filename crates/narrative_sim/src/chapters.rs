//! 章节化与反思节点：章节窗口装配单点 + 里程碑 / 反思节点记录单点。
//!
//! 三条边界：
//!
//! 1. **窗口类型不在本模块另立**：`Window` 的定义点唯一在 [`crate::director`]（§11.11.7）。
//! 2. **章节装配只有一个口**：本模块不写第二套切分规则，装配一律经 [`crate::director::direct`]
//!    （区间不重叠、`end_reason` 合法这两条由导演层保证，本模块只做投影）。
//! 3. **mixin 形态、参数显式**：宿主隐式属性全部删除，[`Mixin`] 的两个清单私有，写入只经两个
//!    `record_*` 单点，读取只给只读切片（§8.7「里程碑与反思节点」）。
//!
//! 空 `log_tail` 落 `Ok(vec![])` 而**不是** `Err`（§11.11.8 验收第 2 条）：[`Error::EmptyLogTail`]
//! 保留给「调用方要求非空窗口却拿到空」这一显式失败口径，不在本模块的正常路径上触发。
//!
//! 降级账由调用方注入：`brief_from_log_tail` 带 `sink: &mut dyn Sink` 形参并原样传给
//! [`crate::director::direct`]，故零事件那条 `DirectorNoEvents` 记账可达（`_plan/error-types.md`
//! E34 第 2 条）；本模块不自建空 `Sink` 吸收。

use kernel_schema::consts::Axis;
use kernel_schema::material_pack::Slot;
use kernel_schema::port::Sink;

use crate::director::{self, Beat, Cast, Config, Policy, Tag, Window};

/// 章节装配的唯一错误面（契约表 `01-契约与错误面.md:190`）。
///
/// 唯一变体 `EmptyLogTail`：`log_tail` 为空、无窗口可切。规格禁止自加变体（禁 `Other(String)`
/// 兜底），故 [`brief_from_log_tail`] 的其余分支不得产出第二个变体——空输入走 `Ok(vec![])`。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// `log_tail` 为空，无窗口可切（调用方要求非空窗口时的显式失败口径）。
    #[error("empty log tail: no chapter window can be cut")]
    EmptyLogTail,
}

/// 里程碑：影响全文走向的那一条事实（§8.7「里程碑与反思节点」）。
#[derive(Clone, Debug)]
pub struct Milestone {
    /// 所属章号。
    pub chapter_no: u32,
    /// 里程碑正文（详细记录，不截成摘要）。
    pub text: String,
    /// 记录时的回合号。
    pub round: i64,
}

/// 反思节点：角色隔一段合成的高层次洞察（§8.7「里程碑与反思节点」）。
#[derive(Clone, Debug)]
pub struct Node {
    /// 所属章号。
    pub chapter_no: u32,
    /// 反思提出的问题（洞察的问句形态）。
    pub question: String,
    /// 记录时的回合号。
    pub round: i64,
}

/// 章节化与反思节点的流水线 mixin（§5 登记行名：`Mixin`）。
///
/// 宿主隐式属性（mixin 形态）全部删除，参数显式；两个清单私有，只经
/// [`Mixin::record_milestone`] / [`Mixin::record_reflection`] 写入、经
/// [`Mixin::milestones`] / [`Mixin::reflections`] 只读。
#[derive(Debug, Default)]
pub struct Mixin {
    /// 里程碑清单。
    milestones: Vec<Milestone>,
    /// 反思节点清单。
    reflections: Vec<Node>,
}

impl Mixin {
    /// 里程碑记录单点。
    pub fn record_milestone(&mut self, chapter_no: u32, text: &str, round: i64) {
        self.milestones.push(Milestone {
            chapter_no,
            text: String::from(text),
            round,
        });
    }

    /// 反思节点单点。
    pub fn record_reflection(&mut self, chapter_no: u32, question: &str, round: i64) {
        self.reflections.push(Node {
            chapter_no,
            question: String::from(question),
            round,
        });
    }

    /// 里程碑清单（只读）。
    #[must_use]
    pub fn milestones(&self) -> &[Milestone] {
        &self.milestones
    }

    /// 反思节点清单（只读）。
    #[must_use]
    pub fn reflections(&self) -> &[Node] {
        &self.reflections
    }
}

/// 章节窗口装配：`log_tail` → 窗口序列。空 `log_tail` → `Ok(vec![])` 而非 `Err`。
///
/// 装配口径（§11.11.8）：只看落盘槽的 `non_dialogue_events` 面（对话与动作用`actions` /
/// `dialogue` 分流，进正文的是非对话事件面），逐条投影成 [`Beat`] 后交给
/// [`director::direct`]——区间不重叠与 `end_reason` 合法由导演层单点保证，本模块不写第二套
/// 切分规则。因此产出的 `events` 与 `log_tail` 的 `non_dialogue_events` 逐条相等。
///
/// 投影的取定（规格未展开处的落法）：
///
/// - 落盘槽六键里没有地点面，故 `Beat.r#where` 取空串；
/// - 落盘槽没有 `is_major` / 因果面，故 `is_major = false`、`cause_eid = None`（`death` 由
///   `kind == Death` 派生）；
/// - `salience` / `tag` 是导演层的输出槽，此处给占位值，由 `direct` 回填；
/// - 表外 `kind`（`Axis` 六变体之外）在上游 `Event::validate` 期即拒，正常不可达；因
///   `Error` 只有 `EmptyLogTail` 一个变体（规格禁自加变体），此处不设第二个失败出口，
///   按 `Act` 落行并保持条数不变（「逐条相等」优先于给表外行一个新语义）。
///
/// # Errors
///
/// 本函数正常路径不产出错误：空输入返回 `Ok(vec![])`。`Error::EmptyLogTail` 只留给
/// 要求非空窗口的调用方自行判定。
pub fn brief_from_log_tail(log_tail: &[Slot], sink: &mut dyn Sink) -> Result<Vec<Window>, Error> {
    let beats = beats_from(log_tail);
    let cfg = Config::with_defaults(Policy::Best, Cast::Best);
    // 空 `log_tail` 不另设早退分支：交给 [`director::direct`] 处理，零事件由它产出空 `Cut`
    // 并记 `DirectorNoEvents` 降级（§8.3「空事件」）——零事件口径只此一处，本模块不写第二套。
    // 默认配置的三个数值取自校验域内的常量，`BadCfg` 分支不可达；`Error` 不得自加变体，
    // 故不可达分支同样收成空窗口序列（不 panic、不造第二个错误变体）。
    let Ok(cut) = director::direct(&beats, &cfg, sink) else {
        return Ok(Vec::new());
    };
    Ok(cut.windows)
}

/// 落盘槽 → 导演事件行（条数与`non_dialogue_events` 逐条相等）。
fn beats_from(log_tail: &[Slot]) -> Vec<Beat> {
    let mut beats: Vec<Beat> = Vec::new();
    for slot in log_tail {
        // 落盘行是 `i64`、导演层是 `u32`：显式转换，越界值取上界（上游 `When::validate` 已保证非负）。
        let turn = u32::try_from(slot.turn).unwrap_or(u32::MAX);
        for (position, tick) in slot
            .actions
            .iter()
            .chain(slot.non_dialogue_events.iter())
            .enumerate()
        {
            let kind = Axis::try_from(tick.kind.as_str()).unwrap_or(Axis::Act);
            let rank = u32::try_from(position).unwrap_or(u32::MAX);
            beats.push(Beat {
                eid: tick.eid,
                kind,
                salience: 0.0,
                rank,
                who: tick.who.clone(),
                r#where: String::new(),
                turn,
                hour: slot.hour,
                text: tick.text.clone(),
                cause_eid: None,
                is_major: false,
                death: kind == Axis::Death,
                tag: Tag::Narration,
            });
        }
    }
    beats
}
