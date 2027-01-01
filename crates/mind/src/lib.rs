//! `mind`：角色心智与设定大模组。
//!
//! 将原四个零散 `narrative_*` crate 归并为单一领域大模组：
//! - [`primitives`]：纯原语底座（基线统计、比例帽、时间解析、文本规范化、闭集）
//! - [`adapter`]：世界观只读适配层（material_pack → 只读 View、配置与降级转发）
//! - [`persona`]：画像与人格演化（构建判定、画像模板、荣格四层演化、心理增信）
//! - [`sim`]：心智推演与建卡基线（瞬态状态、驱力、意图、规划、世界常态基线）

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// 纯原语底座（原 `narrative_primitives`）。
pub mod primitives;

/// 只读视图适配层（原 `narrative_core`）。
pub mod adapter;

/// 画像与人格演化（原 `narrative_agent`）。
pub mod persona;

/// 心智推演与建卡基线（原 `narrative_sim`）。
pub mod sim;
