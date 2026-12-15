//! `rep` 模块的判据测试：思考段剥除四态 + 复读熔断锁死。
//!
//! 纯字符串面：不触网、不触推理服务。参照实现的熔断常量（尾窗 48 字）见
//! `decon/rep.py:24-27`。

use llm_client::rep::{Guard, strip_think};
use support::assert_matches;

/// 复读单元：恰 48 字（＝参照实现 `decon/rep.py:24` 的尾窗长度 `REP_WINDOW`）。
const UNIT: &str = "abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGHIJKL";

#[test]
fn 思考段剥除_无思考标签原样返回() {
    let text = "这是一段普通回答，没有思考标签。";
    assert_eq!(strip_think(text), text);
}

#[test]
fn 思考段剥除_闭合思考段被剥除() {
    // 单段：前后文保留，闭标签被吃掉。
    assert_eq!(strip_think("前<think>内部思考</think>后"), "前后");
    // 多段：逐段剥除（参照实现的正则逐段匹配）。
    assert_eq!(strip_think("a<think>x</think>b<think>y</think>c"), "abc");
}

#[test]
fn 思考段剥除_截断思考段只留前缀() {
    // 开标签在、闭标签不在（响应被截断）⇒ 舍弃开标签起的思考段，只留前缀。
    assert_eq!(strip_think("前<think>思考被截断了"), "前");
}

#[test]
fn 思考段剥除_整串皆思考段返回空() {
    // 闭合分支：整串皆思考段 ⇒ 空串。
    assert_eq!(strip_think("<think>全是思考</think>"), "");
    // 截断分支：整串皆思考段 ⇒ 空串。
    assert_eq!(strip_think("<think>全是思考"), "");
}

#[test]
fn guard_命中复读返回尾窗且锁死() {
    assert_eq!(UNIT.chars().count(), 48);
    // 三次复读 ⇒ 尾窗在全文出现 3 次（≥ 计数预筛阈 3），且末 48 段与前一 48 段相同。
    let joined = UNIT.repeat(3);
    let mut guard = Guard::new(Some(48));
    let first = guard.check(&joined);
    assert_matches!(first.as_deref(), Some(window) if window == UNIT);
    // 第二次调用返回同一结果（锁死）：换输入也不改。
    let second = guard.check(&joined);
    assert_eq!(first, second);
    let third = guard.check("完全不同的输入");
    assert_eq!(third, first);
}

#[test]
fn guard_未到检查点不检测() {
    // 缺省首检点 1500 字：短输入不触发检测。
    let mut guard = Guard::new(None);
    assert_eq!(guard.check("短"), None);
    let mut guard = Guard::new(Some(1500));
    assert_eq!(guard.check("短"), None);
}

#[test]
fn guard_非复读串不熔断() {
    let mut guard = Guard::new(Some(1));
    assert_eq!(guard.check("这是一段不会复读的普通回答。"), None);
}
