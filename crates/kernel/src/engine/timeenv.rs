//! 借用式权威查询面：只读组合读数，不持钟所有权。
//!
//! 契约（逐条可断言）：
//! - [`Authority`] 只持 `&Clock`，**不持钟所有权**；本模块**无任何 `&mut self` 方法**。
//! - **不转发 `hour()` / `turn()`**：这两个读数在 [`Clock`](crate::engine::clock::Clock) 上
//!   已有唯一读面，再转一份就出现两处时钟读面（04-世界推演.md:353）。
//! - 三个只读方法分别落在 `daylight::phase_of` / `daylight::daylight_at` / `daylight::frame`
//!   （组合读数与装配点同源）。

use crate::schema::frame::{Frame, Hour};

use crate::engine::clock::Clock;
use crate::engine::daylight;

/// 借用式权威查询面：不持钟所有权，无任何 `&mut self` 方法。
#[derive(Clone, Copy, Debug)]
pub struct Authority<'a> {
    clock: &'a Clock,
}

impl<'a> Authority<'a> {
    /// 绑定一份钟的借用。
    pub fn new(clock: &'a Clock) -> Self {
        Self { clock }
    }

    /// 当前时辰（十二时辰闭集取 L1 的 [`Hour`]，本 crate 不另立第二份表）。
    pub fn phase(&self) -> Option<Hour> {
        self.clock.hour().map(daylight::phase_of)
    }

    /// 当前天光强度（`0..1`）。
    pub fn daylight(&self) -> Option<f64> {
        self.clock.hour().map(daylight::daylight_at)
    }

    /// 五键帧快照（`hour` / `daylight` / `phase` / `night` / `text`）。
    pub fn frame(&self) -> Option<Frame> {
        self.clock.hour().map(daylight::frame)
    }
}
