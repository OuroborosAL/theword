//! 任务型输出预算：`llm_client` 的第 3 号模块（零 IO、零状态、零账本、零模块级 `static`）。
//!
//! 零词表：本模块**不引入任何「任务名 → 数值」的字典式查表**——预算面只按公式与
//! 入参算（§2.6(d)）。本模块也无独立错误枚举：装箱是纯计算，最坏情形是「每条自成一箱」
//! 的 `Vec`，不 `Err`（规格 §3 `budget.rs` 错误面）。
//!
//! 闭集口径：本 crate 的闭集一律手写 `enum`（全集也手写）——`kernel_schema` 的
//! `wire_closed_set!` 宏路径不在 `LLM_CLIENT_ALLOWED_KERNEL_SCHEMA_CALLS` 六项白名单内
//! （规格 §1.8 / §11.16.3），调用它会让 `tools` 的依赖方向门禁失败。

use std::num::NonZeroUsize;

use kernel_schema::tuning::PREALLOC_CAP;

/// 预算作用域闭集标签：预算落在 §6.6 超时推导的哪一档。
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Scope {
    /// 显式档：请求自带超时（`req.request.timeout`），预算面不参与该档的推导。
    Explicit,
    /// 派生一档：由输出上限派生（§6.6 派生一：`max(600, max_new * 1.2)` 秒）。
    Derived,
    /// 缺省双段档：排队段 + 生成段（§6.6 缺省双段：`queue_budget + max_new / max(tps_floor, ema_tps * 0.5)`）。
    Default,
}

impl Scope {
    /// 变体全集（手写闭集：全集也手写，理由见模块文档的「闭集口径」）。
    pub const ALL: [Scope; 3] = [Scope::Explicit, Scope::Derived, Scope::Default];
}

/// 任务型输出预算描述：一次任务调用的预算输入。
///
/// 字段面总纲未固定（总纲只给类型名），本件按「输出预算 = 发送预算 + 预期线」这唯一
/// 约束落最小字段面：
///
/// - `send_chars`：发送预算（字符口径）；
/// - `expect_chars`：预期线（字符口径）。
///
/// 二者之和即输出预算（见 [`Quota::output_chars`]），也是 §6.6 输出上限的来源。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Quota {
    scope: Scope,
    send_chars: usize,
    expect_chars: usize,
}

impl Quota {
    /// 构造一份任务型输出预算描述。
    ///
    /// 参数 `scope` 是本预算落在 §6.6 超时推导的哪一档；`send_chars` 是发送预算，
    /// `expect_chars` 是预期线（均字符口径）。
    pub const fn new(scope: Scope, send_chars: usize, expect_chars: usize) -> Self {
        Self {
            scope,
            send_chars,
            expect_chars,
        }
    }

    /// 本预算落在 §6.6 超时推导的哪一档。
    pub const fn scope(&self) -> Scope {
        self.scope
    }

    /// 发送预算（字符）。
    pub const fn send_chars(&self) -> usize {
        self.send_chars
    }

    /// 预期线（字符）。
    pub const fn expect_chars(&self) -> usize {
        self.expect_chars
    }

    /// 输出预算 = 发送预算 + 预期线（本模块唯一约束）。
    ///
    /// 累加用饱和加：预算数值溢出时取上界，不回绕成小数。
    pub fn output_chars(&self) -> usize {
        self.send_chars.saturating_add(self.expect_chars)
    }

    /// 取本次调用用的预算票：票面即输出预算，作用域沿用本描述的档。
    ///
    /// 输出预算为零（发送预算与预期线皆零）⇒ 不出票（`None`）：没有输出预算就没有
    /// 可发的调用，票面为零的票是空票。
    pub fn ticket(&self) -> Option<Ticket> {
        // 输出预算为零 ⇒ 不出票（提前退出）：票面为零的票是空票。
        let output_chars = NonZeroUsize::new(self.output_chars())?;
        Some(Ticket {
            scope: self.scope,
            output_chars: output_chars.get(),
        })
    }
}

/// 一次调用取到的预算票：调用点手上唯一生效的输出预算。
///
/// 字段面总纲未固定，本件按「输出预算 = 发送预算 + 预期线」落最小字段面：票面 =
/// 作用域（§6.6 的档）+ 输出预算（字符）。票由 [`Quota::ticket`] 发出，本类型
/// 不另开公开构造器，保证票面与描述面同源。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ticket {
    scope: Scope,
    output_chars: usize,
}

impl Ticket {
    /// 本票落在 §6.6 超时推导的哪一档。
    pub const fn scope(&self) -> Scope {
        self.scope
    }

    /// 本票的输出预算（字符）——即发出本票时 [`Quota::output_chars`] 的值。
    pub const fn output_chars(&self) -> usize {
        self.output_chars
    }
}

/// 按调用方字符尺装箱：连续装箱保序；单条超预算自成一批（**不丢弃**）。
///
/// 语义与参照实现 `decon/budget.py:261–276` 一致：
///
/// - 零计价条按 `max(1, n)` 计（`decon/budget.py:268`）；
/// - 判超与累加同一口径：`used + cost > budget_chars` 才封箱；
/// - 空批不算满 ⇒ 首条总是入批，即便它自己超预算（此时它自成一批）；
/// - 空输入 ⇒ 空批次序列。
///
/// 实现本体在本模块；`decon::psyche::psyche` 只再导出（`06-decon五相链.md:202`：
/// 「`chunk_by_chars` 只是再导出（实现本体在 `llm_client::budget`）」）。
pub fn chunk_by_chars<T, F>(items: &[T], charof: F, budget_chars: usize) -> Vec<Vec<T>>
where
    F: Fn(&T) -> usize,
    T: Clone,
{
    let mut boxes: Vec<Vec<T>> = Vec::with_capacity(items.len().min(PREALLOC_CAP));
    // 当前批：`None` = 还没起批（⇒ 首条总是入批，即便它自己超预算）。
    let mut cur: Option<Vec<T>> = None;
    let mut used: usize = 0;

    for item in items {
        // 零计价条按 max(1, n) 计（decon/budget.py:268）。
        let cost = charof(item).max(1);
        // 判超与累加同一口径；累加用饱和加（溢出饱和 ⇒ 必然判超 ⇒ 该条自成一批）。
        if let Some(batch) = cur.as_mut()
            && used.saturating_add(cost) > budget_chars
        {
            boxes.push(std::mem::take(batch));
            used = 0;
        }
        cur.get_or_insert_with(Vec::new).push(item.clone());
        used = used.saturating_add(cost);
    }
    if let Some(batch) = cur
        && !batch.is_empty()
    {
        boxes.push(batch);
    }
    boxes
}
