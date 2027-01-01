//! `kernel::schema::frame` 的帧 DTO 五键、十二时辰闭集与时辰换算用例。
//!
//! 全部内存构造，不触网、不触盘。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::frame::{Frame, Hour, Only};
use support::assert_matches;

/// 十二时辰的落盘名（中文）与俗名，一一对应、无缺无余。
const PAIRS: [(&str, &str); 12] = [
    ("子时", "夜半"),
    ("丑时", "鸡鸣"),
    ("寅时", "平旦"),
    ("卯时", "日出"),
    ("辰时", "食时"),
    ("巳时", "隅中"),
    ("午时", "日中"),
    ("未时", "日昳"),
    ("申时", "晡时"),
    ("酉时", "日入"),
    ("戌时", "黄昏"),
    ("亥时", "人定"),
];

/// 各时辰的起始小时（由 `(23 + 2 * i) % 24` 导出）。
const STARTS: [f64; 12] = [
    23.0, 1.0, 3.0, 5.0, 7.0, 9.0, 11.0, 13.0, 15.0, 17.0, 19.0, 21.0,
];

/// 造一帧（夹具）。
fn frame(phase: Hour) -> Frame {
    Frame {
        hour: 23.5,
        daylight: 0.05,
        phase,
        night: true,
        text: "夜半，天色暗".to_string(),
    }
}

#[test]
fn frame_top_level_keys_are_exactly_five() {
    let value = serde_json::to_value(frame(Hour::Zi)).unwrap();
    let object = value.as_object().unwrap();
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, vec!["daylight", "hour", "night", "phase", "text"]);
}

#[test]
fn frame_rejects_unknown_key() {
    let text = r#"{"hour":1.0,"daylight":0.5,"phase":"子时","night":false,"text":"x","extra":1}"#;
    assert!(serde_json::from_str::<Frame>(text).is_err());
}

#[test]
fn phase_serializes_as_enum_literal_not_free_string() {
    // 落盘串是闭集成员（中文时辰名），不是自由字符串。
    let value = serde_json::to_value(frame(Hour::Wu)).unwrap();
    assert_eq!(
        value["phase"],
        serde_json::Value::String("午时".to_string())
    );
    // 闭集外的时辰名在反序列化期即拒。
    let text = r#"{"hour":1.0,"daylight":0.5,"phase":"夜半","night":false,"text":"x"}"#;
    assert!(serde_json::from_str::<Frame>(text).is_err());
    // 闭集内的时辰名可读回。
    let text = r#"{"hour":1.0,"daylight":0.5,"phase":"子时","night":false,"text":"x"}"#;
    let parsed: Frame = serde_json::from_str(text).unwrap();
    assert_eq!(parsed.phase, Hour::Zi);
}

#[test]
fn hour_has_twelve_variants() {
    assert_eq!(Hour::ALL.len(), 12);
    assert_eq!(Hour::WIRE.len(), 12);
}

#[test]
fn twelve_hour_names_pair_with_common_names_without_gaps() {
    for (idx, hour) in Hour::ALL.iter().enumerate() {
        let (wire, common) = PAIRS[idx];
        assert_eq!(hour.as_str(), wire);
        assert_eq!(hour.common_name(), common);
    }
    // 俗名互不相同（无两项共用一个俗名）。
    let mut commons: Vec<&str> = PAIRS.iter().map(|(_, common)| *common).collect();
    commons.sort_unstable();
    commons.dedup();
    assert_eq!(commons.len(), 12);
}

#[test]
fn start_hour_matches_the_derived_sequence() {
    for (idx, hour) in Hour::ALL.iter().enumerate() {
        assert_eq!(hour.start_hour(), STARTS[idx]);
    }
    // 起始小时恒在 `[0, 24)`。
    for hour in Hour::ALL {
        let start = hour.start_hour();
        assert!((0.0..24.0).contains(&start));
    }
}

#[test]
fn common_name_matches_the_derived_sequence() {
    for (idx, hour) in Hour::ALL.iter().enumerate() {
        assert_eq!(hour.common_name(), PAIRS[idx].1);
    }
}

#[test]
fn only_is_a_read_only_container() {
    let only = Only::new(frame(Hour::Zi));
    // 只读访问：只能经 `Deref` 拿到 `&Frame`。
    assert_eq!(only.phase, Hour::Zi);
    assert_eq!(only.text, "夜半，天色暗");
    // `Only` 不是 `Frame` 的别名：类型不同，混用编译不过（此处只断言可构造）。
    let boxed: Only<u8> = Only::new(7u8);
    assert_eq!(*boxed, 7u8);
}

#[test]
fn hour_try_from_rejects_unknown_wire_name() {
    assert_matches!(Hour::try_from("子时"), Ok(Hour::Zi));
    assert_matches!(Hour::try_from("夜半"), Err(kernel::schema::error::Error(_)));
}
