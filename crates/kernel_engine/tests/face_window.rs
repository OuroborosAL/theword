//! 帧窗口面用例：五键帧 DTO、十二时辰闭集与 `time_info` 五键投影。

#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]
#![expect(
    clippy::expect_used,
    reason = "测试允许 expect；生产面由 workspace lints 拒绝"
)]

use kernel_engine::daylight::{
    daylight_at, describe, frame, night_at, phase_of, time_info, wrap_hour,
};
use kernel_engine::face::{Frame, Hour};
use support::assert_matches;

/// 帧五键的键面（升序）。
const FRAME_KEYS: [&str; 5] = ["daylight", "hour", "night", "phase", "text"];

#[test]
fn frame_carries_exactly_five_keys() {
    let value = serde_json::to_value(frame(8.0)).unwrap();
    let object = value.as_object().expect("帧必序列化为 JSON 对象");
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, FRAME_KEYS.to_vec());
}

#[test]
fn hour_closure_has_twelve_variants() {
    assert_eq!(Hour::ALL.len(), 12);
    assert_eq!(Hour::WIRE.len(), 12);
}

#[test]
fn time_info_is_the_five_key_projection_of_frame() {
    for &hour in &[0.0_f64, 6.0, 12.0, 18.0, 23.5] {
        let f = frame(hour);
        let info = time_info(hour);
        let object = info.as_object().unwrap();
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, FRAME_KEYS.to_vec());
        let projected_hour = object.get("hour").unwrap().as_f64().unwrap();
        assert!((projected_hour - f.hour).abs() < 1e-12);
        let projected_daylight = object.get("daylight").unwrap().as_f64().unwrap();
        assert!((projected_daylight - f.daylight).abs() < 1e-12);
        assert_eq!(object.get("night").unwrap().as_bool().unwrap(), f.night);
        assert_eq!(
            object.get("phase").unwrap().as_str().unwrap(),
            f.phase.as_str()
        );
        assert_eq!(object.get("text").unwrap().as_str().unwrap(), f.text);
    }
}

#[test]
fn phase_serializes_to_the_wire_literal() {
    // 落盘串是闭集成员（中文时辰名），不是自由字符串。
    let value = serde_json::to_value(frame(23.5)).unwrap();
    assert_eq!(value.get("phase").unwrap().as_str().unwrap(), "子时");
    let info = time_info(23.5);
    assert_eq!(info.get("phase").unwrap().as_str().unwrap(), "子时");
}

#[test]
fn phase_variants_come_from_the_closed_set() {
    assert_matches!(phase_of(23.5), Hour::Zi);
    assert_matches!(phase_of(0.5), Hour::Zi);
    assert_matches!(phase_of(1.5), Hour::Chou);
    assert_matches!(phase_of(8.0), Hour::Chen);
    assert_matches!(phase_of(12.0), Hour::Wu);
}

#[test]
fn frame_fields_agree_with_the_pure_functions() {
    let f: Frame = frame(8.0);
    assert!((f.hour - wrap_hour(8.0)).abs() < 1e-12);
    assert!((f.daylight - daylight_at(8.0)).abs() < 1e-12);
    assert_eq!(f.night, night_at(8.0));
    assert_eq!(f.text, describe(8.0));
    // 文案句式：时辰名(俗名), 天光 {d:.2} —— {目力提示}。
    assert!(
        f.text.starts_with("辰时(食时), 天光 "),
        "文案句式不合：{}",
        f.text
    );
}

#[test]
fn describe_text_follows_the_three_tiers() {
    // 全黑档（天光 < 0.08）：夜半。
    assert!(
        frame(0.0)
            .text
            .ends_with("屋外几乎全黑, 隔着几步就看不见人脸, 除非手中提灯")
    );
    // 昏昧档（0.08 ≤ 天光 < 0.30）：拂晓。
    assert!(frame(6.0).text.ends_with("天光昏昧, 远处只能看见轮廓"));
    // 尚可档（天光 ≥ 0.30）：正午。
    assert!(frame(12.0).text.ends_with("天光尚可, 目力所及能看清人形"));
}
