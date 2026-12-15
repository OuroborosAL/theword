//! 会话状态机：`Session`（12 键状态）+ `Ledger`（会话台账）。
//!
//! 三条纪律：
//!
//! - **id 确定性派生**：`open` 的 id 由 `(speaker, topic)` 内容经
//!   `narrative_primitives::textnorm::stable_id` 派生，两次相同输入恒得同一 id；不取随机
//!   uuid，也不把 id 计数器落成模块级状态。
//! - **比例帽单源**：`speak` 的保留条数**只**调
//!   `narrative_primitives::caps::proportional`（`pct = 30` 在调用点显式给出，下限 55 /
//!   上限 233 与参照实现 `storygen/sim/dialogue.py:25-27` 同值），本模块不写第二份公式。
//! - **缺失以空值表达**：缺会话 ⇒ `None` / `0.0`，不返回默认表、不 `panic!`（§8.4）。

use kernel_schema::tuning::{HI, LO, PCT, TENSION_STEP};
use narrative_primitives::caps;
use narrative_primitives::textnorm::stable_id;

/// 会话状态：12 键状态收为 `struct` 字段（§8.6）。
///
/// 12 键即 12 个字段，键名由本规格取定；字段集合仅限总纲直接涉及的量（说话比例、同点
/// 竞争裁决、内容派生 id）。
#[derive(Clone, Debug, PartialEq)]
pub struct Session {
    /// 确定性派生的会话 id（不用随机 uuid）。
    pub id: String,
    /// 发起者。
    pub speaker: String,
    /// 会话话题（同点竞争按话题分组）。
    pub topic: String,
    /// 回合序号（每说一句 +1）。
    pub round: i64,
    /// 累计发言条数（**不随比例帽裁剪减少**，是比例帽的基数）。
    pub turn: u32,
    /// 会话张力（`0.0..=1.0`；每说一句抬升，见 [`Ledger::speak`] 的待定口径）。
    pub tension: f32,
    /// 他方说过的句子（听入面）。
    pub heard: Vec<String>,
    /// 已说清单（受比例帽裁剪，只留最近 `cap` 条）。
    pub said: Vec<String>,
    /// 承诺清单。
    pub commitments: Vec<String>,
    /// 同点竞争里的候选发言清单（裁决面，见 [`Ledger::contend`]）。
    pub objections: Vec<String>,
    /// 已用说话比例（`said.len() / turn`，落在 `0.0..=1.0`）。
    pub ratio_used: f32,
    /// 是否已收束。
    pub closed: bool,
}

/// 会话台账（§5 登记行名：`Ledger`）。
///
/// 只有 `sessions` 一个私有字段：按 id 线性查找（会话数是一个场景内的量级，不建第二份
/// 索引，避免两处真源）。
#[derive(Debug, Default)]
pub struct Ledger {
    sessions: Vec<Session>,
}

impl Ledger {
    /// 开一场会话：id 由内容确定性派生（两次相同输入得同一 id）。
    ///
    /// 同一 `(speaker, topic)` 重复调用不新建第二条会话，直接返回既有 id（幂等）。
    pub fn open(&mut self, speaker: &str, topic: &str) -> String {
        let id = stable_id(&["dialogue", speaker, topic]);
        if self.position(&id).is_some() {
            return id;
        }
        self.sessions.push(Session {
            id: id.clone(),
            speaker: speaker.to_string(),
            topic: topic.to_string(),
            round: 0,
            turn: 0,
            tension: 0.0,
            heard: Vec::new(),
            said: Vec::new(),
            commitments: Vec::new(),
            objections: Vec::new(),
            ratio_used: 0.0,
            closed: false,
        });
        id
    }

    /// 同点竞争裁决（确定性）。
    ///
    /// 同一话题下同一拍只留一个会话开口：候选发言先登记进该会话的 `objections`，再由
    /// **非收束**的同话题会话里张力最高者胜出（张力相等时取 id 字典序小者，id 由内容派生
    /// 故该次序跨运行稳定）。胜者侧再取其候选清单里字典序最小的一条作为定稿。
    ///
    /// 返回值：本会话胜出时为定稿发言，否则 `None`（缺失会话 / 空候选 / 已收束 / 落败）。
    pub fn contend(&mut self, id: &str, candidate: &str) -> Option<String> {
        let text = candidate.trim();
        if text.is_empty() {
            return None;
        }
        let pos = self.position(id)?;
        let topic = self.sessions[pos].topic.clone();
        if self.sessions[pos].closed {
            return None;
        }
        if !self.sessions[pos]
            .objections
            .iter()
            .any(|held| held == text)
        {
            self.sessions[pos].objections.push(text.to_string());
        }
        let winner = self.winner_of(&topic)?;
        if winner != id {
            return None;
        }
        self.sessions[pos].objections.iter().min().cloned()
    }

    /// 记录一句话并更新说话比例（比例帽走 `narrative_primitives::caps::proportional`）。
    ///
    /// 空行不入账（返回当前比例，不改任何状态）；已收束的会话不再入账。每入账一句：
    /// `turn` +1、`round` +1、`tension` 抬升 [`TENSION_STEP`]（上限 1.0）、`said` 按比例帽
    /// 只留最近 `cap` 条，`ratio_used` 重算为 `said.len() / turn`。
    ///
    /// 缺会话 ⇒ `0.0`（不返回默认表）。
    pub fn speak(&mut self, id: &str, line: &str) -> f32 {
        let Some(pos) = self.position(id) else {
            return 0.0;
        };
        let session = &mut self.sessions[pos];
        if session.closed {
            return session.ratio_used;
        }
        let text = line.trim();
        if !text.is_empty() {
            session.said.push(text.to_string());
            session.turn = session.turn.saturating_add(1);
            session.round = session.round.saturating_add(1);
            session.tension = (session.tension + TENSION_STEP).clamp(0.0, 1.0);
        }
        let total = i64::from(session.turn);
        let cap = caps::proportional(total, PCT, Some(LO), Some(HI));
        let Ok(keep) = usize::try_from(cap) else {
            return session.ratio_used;
        };
        if session.said.len() > keep {
            // 只留最近 `keep` 条：先左旋转让要留的尾段排到前面，再截断。
            let excess = session.said.len() - keep;
            session.said.rotate_left(excess);
            session.said.truncate(keep);
        }
        session.ratio_used = if total > 0 {
            // 比例先在 `f64` 上算（`u32 → f64` 无损），出口再按 [`narrow`] 收窄到 `f32`：
            // `u32` 没有 `From<u32> for f32`，故不走 `f32::from`。精度只在本字段出口丢一次。
            let kept = f64::from(u32::try_from(session.said.len()).unwrap_or(u32::MAX));
            let counted = f64::from(session.turn);
            narrow(kept / counted)
        } else {
            0.0
        };
        session.ratio_used
    }

    /// 收束会话：置 `closed`；缺会话时无动作（不报错，§3 错误面）。
    pub fn close(&mut self, id: &str) {
        if let Some(pos) = self.position(id) {
            self.sessions[pos].closed = true;
        }
    }

    /// 取会话；缺会话返回 `None`（不返回默认表）。
    pub fn get(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|session| session.id == id)
    }

    /// id → 下标（唯一一处查找式）。
    fn position(&self, id: &str) -> Option<usize> {
        self.sessions.iter().position(|session| session.id == id)
    }

    /// 同话题竞争组里的胜出者 id：非收束会话中张力最高者，张力相等取 id 字典序最小者。
    fn winner_of(&self, topic: &str) -> Option<&str> {
        self.sessions
            .iter()
            .filter(|session| !session.closed && session.topic == topic)
            .min_by(|left, right| {
                right
                    .tension
                    .total_cmp(&left.tension)
                    .then_with(|| left.id.cmp(&right.id))
            })
            .map(|session| session.id.as_str())
    }
}

/// `f64` → `f32` 的收窄（说话比例出口唯一处）。
fn narrow(value: f64) -> f32 {
    value as f32
}
