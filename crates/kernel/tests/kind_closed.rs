//! 闭集判据测试：基数、指纹字段面、位集代数、serde 线形与读侧往返。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::model::{
    Body, Causal, Face, Fact, Foreshadow, Intent, Item, Kind, Line, Mask, Occurrence, Place,
    Presence, Scene, Speech, Status, When,
};

#[test]
fn closed_set_cardinality() {
    assert_eq!(Kind::ALL.len(), 13);
    // 位集容量由闭集长度推导，不手写字面。
    assert_eq!(Mask::KIND_COUNT, Kind::ALL.len());
    assert_eq!(Mask::FULL.count(), 13);
}

#[test]
fn fp_fields_table_matches_thirteen_rows() {
    fn fields(kind: Kind) -> Option<&'static [&'static str]> {
        kind.fp_fields()
    }
    assert_eq!(fields(Kind::Scene), None);
    assert_eq!(fields(Kind::Event), Some(&["s", "p", "o"][..]));
    assert_eq!(fields(Kind::Pres), None);
    assert_eq!(fields(Kind::Fact), Some(&["s", "p", "o"][..]));
    assert_eq!(fields(Kind::State), None);
    assert_eq!(fields(Kind::Speech), None);
    assert_eq!(fields(Kind::Intent), Some(&["who", "p", "content"][..]));
    assert_eq!(fields(Kind::Causal), Some(&["cause", "p", "effect"][..]));
    assert_eq!(fields(Kind::Foreshadow), Some(&["p", "content"][..]));
    assert_eq!(fields(Kind::Face), Some(&["s"][..]));
    assert_eq!(fields(Kind::Line), Some(&["span"][..]));
    assert_eq!(fields(Kind::Place), Some(&["span"][..]));
    assert_eq!(fields(Kind::Item), Some(&["span"][..]));
}

#[test]
fn wire_form_matches_thirteen_tuple() {
    let expected = [
        "\"scene\"",
        "\"event\"",
        "\"pres\"",
        "\"fact\"",
        "\"state\"",
        "\"speech\"",
        "\"intent\"",
        "\"causal\"",
        "\"foreshadow\"",
        "\"face\"",
        "\"line\"",
        "\"place\"",
        "\"item\"",
    ];
    assert_eq!(expected.len(), Kind::ALL.len());
    for (kind, wire) in Kind::ALL.iter().zip(expected) {
        assert_eq!(serde_json::to_string(kind).unwrap(), wire);
    }
}

#[test]
fn wire_round_trip_via_try_from() {
    for kind in Kind::ALL {
        let parsed = Kind::try_from(kind.as_str()).unwrap();
        assert_eq!(parsed, *kind);
        assert_eq!(parsed.as_str(), kind.as_str());
    }
    assert!(Kind::try_from("plot").is_err());
}

#[test]
fn mask_algebra() {
    let m: Mask = [Kind::Scene, Kind::Event].into_iter().collect();
    assert_eq!(m.count(), 2);
    assert!(m.contains(Kind::Scene));
    assert!(!m.contains(Kind::Face));
    assert!(m.with(Kind::Face).contains(Kind::Face));
    assert_eq!(m.with(Kind::Face).count(), 3);
    assert_eq!(Mask::FULL.count(), u32::try_from(Mask::KIND_COUNT).unwrap());
}

#[test]
fn body_serde_round_trip() {
    let src = r#"{"kind":"speech","body":{"spk":"张三","spk_conf":0.9,"spk_method":"cue"}}"#;
    let body: Body = serde_json::from_str(src).unwrap();
    assert_eq!(body.kind(), Kind::Speech);
    let out = serde_json::to_string(&body).unwrap();
    assert_eq!(out, src);
}

#[test]
fn body_kind_matches_variant() {
    let body: Body = serde_json::from_str(r#"{"kind":"line","body":{"who_hint":"张三"}}"#).unwrap();
    assert_eq!(body.kind(), Kind::Line);
}

#[test]
fn unknown_kind_rejected() {
    let bad = r#"{"kind":"plot","body":{}}"#;
    assert!(serde_json::from_str::<Body>(bad).is_err());
}

#[test]
fn body_unknown_field_rejected() {
    let bad = r#"{"kind":"scene","body":{"extra":1}}"#;
    assert!(serde_json::from_str::<Body>(bad).is_err());
}

#[test]
fn body_payload_keys_are_closed() {
    // 十三载荷逐类带 `deny_unknown_fields`：多一个键即反序列化期被拒。
    let bad = r#"{"kind":"speech","body":{"spk":"张三","spk_conf":0.9,"spk_method":"cue","x":1}}"#;
    assert!(serde_json::from_str::<Body>(bad).is_err());
}

#[test]
fn body_variants_cover_thirteen_kinds() {
    // 十三载荷与十三类一一对应：`Body::kind()` 逐行对拍，且互不重复。
    let when = When {
        turn: 1,
        hour: Some(8.5),
        tick: 3,
        day: None,
    };
    let bodies = [
        (Body::Scene(Scene::default()), Kind::Scene),
        (
            Body::Event(Occurrence {
                eid: 1,
                kind: "act".to_string(),
                who: "甲".to_string(),
                when,
                at: "北门".to_string(),
                text: "甲攻北门".to_string(),
                cause_eid: None,
                successors: Vec::new(),
                dependencies: Vec::new(),
                is_major: Some(false),
                death: Some(false),
            }),
            Kind::Event,
        ),
        (Body::Pres(Presence::default()), Kind::Pres),
        (
            Body::Fact(Fact {
                s: "甲".to_string(),
                p: "持刀".to_string(),
                o: "乙".to_string(),
            }),
            Kind::Fact,
        ),
        (Body::State(Status::default()), Kind::State),
        (
            Body::Speech(Speech {
                spk: "甲".to_string(),
                spk_conf: 0.9,
                spk_method: "cue".to_string(),
            }),
            Kind::Speech,
        ),
        (
            Body::Intent(Intent {
                who: "甲".to_string(),
                p: "夺".to_string(),
                content: "刀".to_string(),
            }),
            Kind::Intent,
        ),
        (
            Body::Causal(Causal {
                cause: 1,
                p: "因".to_string(),
                effect: 2,
            }),
            Kind::Causal,
        ),
        (
            Body::Foreshadow(Foreshadow {
                p: "伏".to_string(),
                content: "刀".to_string(),
            }),
            Kind::Foreshadow,
        ),
        (
            Body::Face(Face {
                s: "甲".to_string(),
            }),
            Kind::Face,
        ),
        (
            Body::Line(Line {
                who_hint: Some("甲".to_string()),
            }),
            Kind::Line,
        ),
        (Body::Place(Place::default()), Kind::Place),
        (Body::Item(Item::default()), Kind::Item),
    ];
    assert_eq!(bodies.len(), Kind::ALL.len());
    let mut seen: Vec<Kind> = Vec::with_capacity(bodies.len());
    for (body, kind) in bodies {
        assert_eq!(body.kind(), kind);
        seen.push(kind);
    }
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), Kind::ALL.len());
}

#[test]
fn kind_count_is_derived_not_handwritten() {
    // 计数不手写字面：位集容量与闭集长度同源。
    assert_eq!(Mask::KIND_COUNT, Kind::ALL.len());
    assert_eq!(
        usize::try_from(Mask::FULL.count()).unwrap(),
        Kind::ALL.len()
    );
    // 位集容量不超 `u16` 位宽（十三类远小于 65536）。
    assert!(Mask::KIND_COUNT <= usize::try_from(u16::BITS).unwrap());
}
