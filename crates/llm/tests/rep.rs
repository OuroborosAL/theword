//! `rep` 模块的判据测试：思考段剥除四态 + 复读熔断锁死。
//!
//! 纯字符串面：不触网、不触推理服务。参照实现的熔断常量（尾窗 48 字）见
//! `decon/rep.py:24-27`。

use llm::rep::{Guard, strip_think};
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

#[test]
fn guard_cjk_48_char_cycle_and_utf8_boundaries() {
    // Exactly 48 CJK characters (144 UTF-8 bytes) repeated 3 times.
    let cjk_unit: String = "天地玄黄宇宙洪荒日月盈昃辰宿列张寒来暑往秋收冬藏闰余成岁律吕调阳云腾致雨露结为霜金生丽水玉出昆冈".chars().take(48).collect();
    assert_eq!(cjk_unit.chars().count(), 48);
    assert_eq!(cjk_unit.len(), 144);
    let joined = cjk_unit.repeat(3);
    let mut guard = Guard::new(Some(48));
    let tripped = guard.check(&joined);
    assert_matches!(tripped.as_deref(), Some(w) if w == cjk_unit);

    // Mixed ASCII + CJK 48-char cycle.
    let mixed: String = "ab天cd地ef玄gh黄ij宇kl宙mn洪op荒qr日st月uv盈wx昃yz辰01宿23列45张"
        .chars()
        .take(48)
        .collect();
    assert_eq!(mixed.chars().count(), 48);
    let mut mixed_guard = Guard::new(Some(48));
    assert_matches!(mixed_guard.check(&mixed.repeat(3)).as_deref(), Some(w) if w == mixed);

    // 47-char non-repeating CJK tail with extra prefix should not trip.
    let short_tail = "甲乙丙丁戊己庚辛壬癸子丑寅卯辰巳午未申酉戌亥一二三四五六七八九十零壹贰叁肆伍陆柒捌玖拾佰仟万亿";
    assert_eq!(short_tail.chars().count(), 47);
    let mut non_trip = Guard::new(Some(48));
    assert_eq!(non_trip.check(&format!("前缀{short_tail}尾")), None);
}

#[test]
fn strip_think_before_json_preserves_clean_payload() {
    let raw = "<think>考虑 {\"fake\": 999} 后决定输出</think>\n{\"choice\": 2}";
    assert_eq!(strip_think(raw), "{\"choice\": 2}");
}

#[test]
fn strip_think_skips_already_valid_json_with_think_tags_in_strings() {
    let raw = "{\"why\":\"saw <think>secret</think> tracks\"}";
    assert_eq!(strip_think(raw), raw);
}
