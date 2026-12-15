//! 会话状态机测试：确定性 id / 同点竞争裁决 / 说话比例帽。

#![expect(clippy::expect_used, reason = "测试")]

use narrative_primitives::caps;
use narrative_sim::dialogue::{Ledger, Session};
// 定义点在 `kernel_schema::tuning`（单源名 `PCT` / `LO` / `HI`，值 `30` / `55` / `233`）；
// 本文件只 `use`，不就地定义。
use kernel_schema::tuning::{HI, LO, PCT};

/// 按比例帽公式算出 `turn` 条累计发言允许保留的条数。
fn cap_for(turn: u32) -> usize {
    let kept = caps::proportional(i64::from(turn), PCT, Some(LO), Some(HI));
    usize::try_from(kept).expect("比例帽恒为非负")
}

#[test]
fn session_id_is_derived_from_content() {
    let mut first = Ledger::default();
    let mut second = Ledger::default();
    let left = first.open("甲", "换盐");
    let right = second.open("甲", "换盐");
    assert_eq!(left, right, "两次相同输入必须得同一 id");
    assert!(!left.is_empty());
    // 幂等：同一台账再开一次不新建会话，返回同一 id。
    let again = first.open("甲", "换盐");
    assert_eq!(again, left);
    // 内容不同 ⇒ id 不同（话题或发起者任一变化都改变 id）。
    let other_topic = first.open("甲", "谈婚");
    let other_speaker = first.open("乙", "换盐");
    assert_ne!(other_topic, left);
    assert_ne!(other_speaker, left);
    // 12 键状态：字段数与 §8.6 的「12 键」一致（穷尽解构，缺一个字段即编译失败）。
    let session = first.get(&left).expect("刚开的会话必可取得");
    let Session {
        id: _,
        speaker: _,
        topic: _,
        round: _,
        turn: _,
        tension: _,
        heard: _,
        said: _,
        commitments: _,
        objections: _,
        ratio_used: _,
        closed: _,
    } = session;
    assert_eq!(session.turn, 0);
    assert_eq!(session.tension, 0.0);
    assert!(!session.closed);
    assert!(session.said.is_empty());
}

#[test]
fn missing_session_is_none_not_a_default_table() {
    let mut ledger = Ledger::default();
    assert!(ledger.get("不存在").is_none());
    // 对缺会话的写入面以空值表达，不 panic、不建默认表。
    assert_eq!(ledger.speak("不存在", "一句话"), 0.0);
    assert!(ledger.contend("不存在", "候选").is_none());
    ledger.close("不存在");
    assert!(ledger.get("不存在").is_none());
}

#[test]
fn contention_is_deterministic() {
    // 两场会话同一话题：张力高者胜（乙先说了两句 ⇒ 张力更高）。
    let run = || {
        let mut ledger = Ledger::default();
        let talker = ledger.open("乙", "换盐");
        let other = ledger.open("甲", "换盐");
        ledger.speak(&talker, "盐价涨了");
        ledger.speak(&talker, "你听说了吗");
        let winner = ledger.contend(&talker, "我有盐");
        let loser = ledger.contend(&other, "我要盐");
        (winner, loser)
    };
    let first = run();
    let second = run();
    assert_eq!(first, second, "同输入两次裁决必须逐字相同");
    assert_eq!(first.0.as_deref(), Some("我有盐"), "张力高者应胜出");
    assert!(first.1.is_none(), "张力低者必须落败");
}

#[test]
fn contention_ties_break_by_derived_id_not_by_insertion_order() {
    // 张力完全相等（都是 0）⇒ 按 id 字典序决胜，与登记顺序无关。
    let mut forward = Ledger::default();
    let beta = forward.open("乙", "同一话题");
    let alpha = forward.open("甲", "同一话题");
    let forward_pair = (
        forward.contend(&beta, "乙的候选"),
        forward.contend(&alpha, "甲的候选"),
    );

    let mut backward = Ledger::default();
    let alpha_first = backward.open("甲", "同一话题");
    let beta_second = backward.open("乙", "同一话题");
    let backward_pair = (
        backward.contend(&beta_second, "乙的候选"),
        backward.contend(&alpha_first, "甲的候选"),
    );
    assert_eq!(
        forward_pair, backward_pair,
        "登记顺序不同的两次裁决必须同解（确定性）"
    );
    assert_eq!(alpha_first, alpha, "id 只由内容派生");
    assert_eq!(beta_second, beta);
}

#[test]
fn closed_session_takes_no_more_lines() {
    let mut ledger = Ledger::default();
    let id = ledger.open("甲", "善后");
    ledger.speak(&id, "先这样");
    let used = ledger.get(&id).expect("会话存在").ratio_used;
    ledger.close(&id);
    assert!(ledger.get(&id).expect("会话仍在台账里").closed);
    let after = ledger.speak(&id, "还有一句");
    assert_eq!(after, used, "收束后的会话不再入账");
    assert!(ledger.contend(&id, "再来一句").is_none());
}

#[test]
fn speaking_ratio_never_exceeds_the_cap() {
    let mut ledger = Ledger::default();
    let id = ledger.open("甲", "长谈");
    for index in 0..300_u32 {
        let line = format!("第{index}句");
        let ratio = ledger.speak(&id, &line);
        let session = ledger.get(&id).expect("会话存在");
        let cap = cap_for(session.turn);
        assert!(
            session.said.len() <= cap,
            "说过的句子数 {} 超过比例帽 {cap}（turn={}）",
            session.said.len(),
            session.turn
        );
        assert!(
            session.said.len() <= usize::try_from(HI).expect("常量合法"),
            "说过的句子数超过上限 {HI}"
        );
        assert!(
            (0.0..=1.0).contains(&ratio),
            "已用比例必须在 0..=1 内，实际 {ratio}"
        );
    }
    let session = ledger.get(&id).expect("会话存在");
    // 300 条累计发言 ⇒ 帽子是 30% = 90 条；`turn` 是基数，不随裁剪减少。
    assert_eq!(session.turn, 300);
    assert_eq!(session.said.len(), cap_for(300));
    assert_eq!(session.said.len(), 90);
    // 最近说过的那句一定还在（裁掉的是最旧的前缀）。
    assert_eq!(session.said.last().map(String::as_str), Some("第299句"));
    assert_ne!(session.said.first().map(String::as_str), Some("第0句"));
    // 空行不入账。
    let before = session.turn;
    ledger.speak(&id, "   ");
    assert_eq!(ledger.get(&id).expect("会话存在").turn, before);
}
