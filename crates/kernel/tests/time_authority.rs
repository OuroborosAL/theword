//! 权威钟与借用式权威查询面的行为断言。
//!
//! 零网络、零 IO、无 Fake：权威钟是纯确定性计算，夹具全部是内联字面量。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]
#![expect(
    clippy::expect_used,
    reason = "测试允许 expect；生产面由 workspace lints 拒绝"
)]

use kernel::engine::clock::{CLOCK_KEYS, Clock, Error, HOURS_PER_ROUND};
use kernel::engine::daylight;
use kernel::engine::timeenv::Authority;
use kernel::schema::frame::Hour;
use support::assert_matches;

/// 造一只钟（夹具）：小时与回合号必须合法。
fn clock(hour: f64, turn: i64) -> Clock {
    Clock::new(Some(hour), turn).expect("夹具的小时与回合号必须合法")
}

/// 十二时辰的落盘名（中文），一一对应、无缺无余。
const HOUR_WIRES: [&str; 12] = [
    "子时", "丑时", "寅时", "卯时", "辰时", "巳时", "午时", "未时", "申时", "酉时", "戌时", "亥时",
];

#[test]
fn clock_keys_are_exactly_hour_and_turn() {
    assert_eq!(CLOCK_KEYS, ["hour", "turn"]);
    assert_eq!(HOURS_PER_ROUND, 3.0);
}

#[test]
fn advance_rejects_non_finite_and_negative_hours() {
    let mut c = clock(8.0, 3);
    assert_matches!(c.advance(Some(-5.0)), Err(Error::NotFinite { hours }) if hours == -5.0);
    assert_matches!(c.advance(Some(f64::NAN)), Err(Error::NotFinite { .. }));
    assert_matches!(c.advance(Some(f64::INFINITY)), Err(Error::NotFinite { .. }));
    // 失败的推进不落状态。
    assert_eq!(c.hour(), Some(8.0));
    assert_eq!(c.turn(), 3);
}

#[test]
fn advance_moves_hour_only() {
    let mut c = clock(22.0, 4);
    let frame = c.advance(Some(3.0)).unwrap();
    // 22 + 3 = 25 → 归一回 1。
    assert_eq!(c.hour(), Some(1.0));
    // turn 不由 advance 推进。
    assert_eq!(c.turn(), 4);
    // 返回的帧与装配点同源。
    assert_eq!(frame.as_ref().unwrap().hour, 1.0);
    assert_eq!(frame.as_ref().unwrap().phase, daylight::phase_of(1.0));
}

#[test]
fn advance_none_is_one_beat() {
    let mut c = clock(8.0, 0);
    c.advance(None).unwrap();
    assert_eq!(c.hour(), Some(8.0 + HOURS_PER_ROUND));
    assert_eq!(c.turn(), 0);
}

#[test]
fn advance_to_rejects_backwards_jump() {
    let mut c = clock(8.0, 0);
    // 前向距离 13 > MAX_FORWARD_HOURS（12）。
    assert_matches!(
        c.advance_to(21.0),
        Err(Error::Backwards { from, to }) if from == 8.0 && to == 21.0
    );
    // 失败的跳时不落状态。
    assert_eq!(c.hour(), Some(8.0));
    assert_eq!(c.turn(), 0);
}

#[test]
fn advance_to_moves_hour_only() {
    let mut c = clock(8.0, 2);
    let frame = c.advance_to(19.0).unwrap();
    assert_eq!(c.hour(), Some(19.0));
    // turn 不由 advance_to 推进。
    assert_eq!(c.turn(), 2);
    assert_eq!(frame.as_ref().unwrap().hour, 19.0);
}

#[test]
fn commit_turn_increments_turn_only() {
    let mut c = clock(12.5, 7);
    let next = c.commit_turn().unwrap();
    assert_eq!(next, 8);
    assert_eq!(c.turn(), 8);
    // commit_turn 不动小时。
    assert_eq!(c.hour(), Some(12.5));
}

#[test]
fn apply_dict_restores_turn_and_hour() {
    let mut c = clock(1.0, 0);
    c.apply_dict(&serde_json::json!({ "hour": 12.5, "turn": 9 }))
        .unwrap();
    assert_eq!(c.turn(), 9);
    assert_eq!(c.hour(), Some(12.5));
}

#[test]
fn apply_dict_rejects_broken_key_faces() {
    let mut c = clock(1.0, 0);
    // 缺键。
    assert_matches!(
        c.apply_dict(&serde_json::json!({ "hour": 1.0 })),
        Err(Error::BadInitial { field: "turn" })
    );
    // 多键：field 返回静态哨兵 "<unknown>"（避免不可信键名泄漏内存）。
    assert_matches!(
        c.apply_dict(&serde_json::json!({ "hour": 1.0, "turn": 0, "extra": 1 })),
        Err(Error::BadInitial { field }) if field == "<unknown>"
    );
    // 非对象：field 取 "hour"。
    assert_matches!(
        c.apply_dict(&serde_json::json!([1, 2])),
        Err(Error::BadInitial { field: "hour" })
    );
    // 小时越界。
    assert_matches!(
        c.apply_dict(&serde_json::json!({ "hour": 24.0, "turn": 0 })),
        Err(Error::BadInitial { field: "hour" })
    );
    // 回合号为负。
    assert_matches!(
        c.apply_dict(&serde_json::json!({ "hour": 1.0, "turn": -1 })),
        Err(Error::BadInitial { field: "turn" })
    );
    // 全部拒绝路径都不落状态。
    assert_eq!(c.hour(), Some(1.0));
    assert_eq!(c.turn(), 0);
}

#[test]
fn authority_frame_matches_daylight_assembly() {
    let c = clock(18.5, 3);
    let authority = Authority::new(&c);
    let frame = authority.frame();
    let expected = daylight::frame(c.hour().unwrap());
    // 五键逐字段相等（帧 DTO 无 PartialEq，故逐字段比）。
    assert_eq!(
        frame.as_ref().unwrap().hour.to_bits(),
        expected.hour.to_bits()
    );
    assert_eq!(
        frame.as_ref().unwrap().daylight.to_bits(),
        expected.daylight.to_bits()
    );
    assert_eq!(frame.as_ref().unwrap().phase, expected.phase);
    assert_eq!(frame.as_ref().unwrap().night, expected.night);
    assert_eq!(frame.as_ref().unwrap().text, expected.text);
    // 帧的键面恰为五键。
    let value = serde_json::to_value(&frame).unwrap();
    let object = value.as_object().unwrap();
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["daylight", "hour", "night", "phase", "text"]);
}

#[test]
fn authority_phase_and_daylight_match_module_functions() {
    for hour in [0.0, 1.5, 6.0, 12.0, 18.0, 23.5] {
        let c = clock(hour, 0);
        let authority = Authority::new(&c);
        assert_eq!(authority.phase(), Some(daylight::phase_of(hour)));
        assert_eq!(
            authority.daylight().unwrap().to_bits(),
            daylight::daylight_at(hour).to_bits()
        );
    }
}

#[test]
fn hour_closed_set_has_twelve_variants() {
    assert_eq!(Hour::ALL.len(), 12);
    assert_eq!(Hour::WIRE.len(), 12);
    for (idx, hour) in Hour::ALL.iter().enumerate() {
        assert_eq!(hour.as_str(), HOUR_WIRES[idx]);
    }
}

// ---------- 日序（2026-12-15 扩键） ----------

#[test]
fn clock_starts_at_day_zero() {
    assert_eq!(clock(8.0, 0).day(), 0);
}

#[test]
fn advance_rolls_day_at_midnight() {
    let mut c = clock(23.0, 0);
    // 23 + 3 = 26 → 次日 2 点，日序进一
    c.advance(Some(3.0)).expect("夹具的推进必须合法");
    assert_eq!(c.day(), 1);
    assert_eq!(c.hour(), Some(2.0));
}

#[test]
fn advance_within_day_keeps_day() {
    let mut c = clock(8.0, 0);
    c.advance(Some(3.0)).expect("夹具的推进必须合法");
    assert_eq!(c.day(), 0);
}

#[test]
fn advance_multi_day_step_counts_crossings() {
    let mut c = clock(10.0, 0);
    // 10 + 50 = 60 → 跨两次午夜（24、48），余 12
    c.advance(Some(50.0)).expect("夹具的推进必须合法");
    assert_eq!(c.day(), 2);
    assert_eq!(c.hour(), Some(12.0));
}

#[test]
fn advance_none_hour_never_rolls_day() {
    // 未知小时先落到 DEFAULT_HOUR（8.0），再加 3h → 11.0，当日未跨午夜。
    let mut c = Clock::new(None, 0).expect("夹具的构造必须合法");
    c.advance(Some(3.0)).expect("夹具的推进必须合法");
    assert_eq!(c.hour(), Some(daylight::DEFAULT_HOUR + 3.0));
    assert_eq!(c.day(), 0);
}

#[test]
fn advance_starts_unknown_hour_and_can_roll_day() {
    let mut c = Clock::new(None, 0).expect("夹具的构造必须合法");
    let frame = c.advance(None).expect("未知小时的首拍必须能起步");
    let started = daylight::DEFAULT_HOUR + HOURS_PER_ROUND;
    assert_eq!(c.hour(), Some(started));
    assert_eq!(c.day(), 0);
    assert_eq!(c.turn(), 0);
    assert_eq!(frame.as_ref().unwrap().hour, started);

    // 11 + 16 = 27 → 次日 3 点，日序进一。
    c.advance(Some(16.0)).expect("已知小时的推进必须合法");
    assert_eq!(c.day(), 1);
    assert_eq!(c.hour(), Some(3.0));
}

#[test]
fn advance_unknown_hour_still_rejects_non_finite_and_negative() {
    let mut c = Clock::new(None, 0).expect("夹具的构造必须合法");
    assert_matches!(c.advance(Some(-5.0)), Err(Error::NotFinite { hours }) if hours == -5.0);
    assert_matches!(c.advance(Some(f64::NAN)), Err(Error::NotFinite { .. }));
    assert_matches!(c.advance(Some(f64::INFINITY)), Err(Error::NotFinite { .. }));
    // 失败的推进不落状态：未知小时仍未知。
    assert_eq!(c.hour(), None);
    assert_eq!(c.day(), 0);
    assert_eq!(c.turn(), 0);
}

#[test]
fn apply_dict_keeps_checkpoint_hour_across_advance() {
    let mut c = Clock::new(None, 0).expect("夹具的构造必须合法");
    c.apply_dict(&serde_json::json!({ "hour": 12.5, "turn": 9, "day": 2 }))
        .expect("档内已知小时必须可恢复");
    assert_eq!(c.hour(), Some(12.5));
    c.advance(None).expect("恢复后的推进必须合法");
    // 恢复面已有 Some(hour)，不得改写为 DEFAULT_HOUR。
    assert_eq!(c.hour(), Some(12.5 + HOURS_PER_ROUND));
    assert_eq!(c.day(), 2);
    assert_eq!(c.turn(), 9);
}

#[test]
fn advance_to_forward_past_midnight_rolls_day() {
    let mut c = clock(23.0, 0);
    // 23 → 1 前向 2h 跨午夜（上限 12h 内）
    c.advance_to(1.0).expect("夹具的前向跳时必须合法");
    assert_eq!(c.day(), 1);
}

#[test]
fn advance_to_forward_same_day_keeps_day() {
    let mut c = clock(8.0, 0);
    c.advance_to(11.0).expect("夹具的前向跳时必须合法");
    assert_eq!(c.day(), 0);
}

#[test]
fn advance_to_same_hour_does_not_roll_day() {
    let mut c = clock(8.0, 0);
    c.advance_to(8.0).expect("同时刻前进量为零必须合法");
    assert_eq!(c.day(), 0);
}

#[test]
fn apply_dict_reads_optional_day() {
    let mut c = clock(8.0, 0);
    c.apply_dict(&serde_json::json!({"hour": 8.0, "turn": 5, "day": 3}))
        .expect("夹具的档位必须合法");
    assert_eq!(c.day(), 3);
}

#[test]
fn apply_dict_absent_day_defaults_zero() {
    let mut c = clock(8.0, 9);
    c.apply_dict(&serde_json::json!({"hour": 8.0, "turn": 5}))
        .expect("旧档无 day 键必须可读");
    assert_eq!(c.day(), 0);
}

#[test]
fn apply_dict_rejects_invalid_day() {
    let mut c = clock(8.0, 0);
    assert_matches!(
        c.apply_dict(&serde_json::json!({"hour": 8.0, "turn": 5, "day": -1})),
        Err(Error::BadInitial { field: "day" })
    );
    assert_matches!(
        c.apply_dict(&serde_json::json!({"hour": 8.0, "turn": 5, "day": 1.5})),
        Err(Error::BadInitial { field: "day" })
    );
}
