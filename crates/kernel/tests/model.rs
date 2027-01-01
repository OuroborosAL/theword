//! 七个流件行 / 快照值类型的 fail-closed 判据测试。
//!
//! 全部用 `serde_json::from_str` 喂字面量构造，内存内断言：不触网、不触盘。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use kernel::schema::error::Error;
use kernel::schema::model::{Atom, Checkpoint, Digest, Edge, Entry, Event, Snapshot, When};
use std::collections::BTreeMap;
use support::assert_matches;

const DIGEST: &str = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

// --- `When`：三键 -----------------------------------------------------------

const WHEN_OK: &str = r#"{"turn":1,"hour":8.5,"tick":3}"#;

#[test]
fn when_valid_ok() {
    let when: When = serde_json::from_str(WHEN_OK).unwrap();
    assert!(when.validate().is_ok());
}

#[test]
fn when_missing_unknown_wrong_type_rejected() {
    assert!(serde_json::from_str::<When>(r#"{"turn":1,"hour":8.5}"#).is_err());
    assert!(serde_json::from_str::<When>(r#"{"turn":1,"hour":8.5,"tick":3,"x":1}"#).is_err());
    assert!(serde_json::from_str::<When>(r#"{"turn":"1","hour":8.5,"tick":3}"#).is_err());
    assert!(serde_json::from_str::<When>(r#"{"turn":1,"hour":"8.5","tick":3}"#).is_err());
    assert!(serde_json::from_str::<When>(r#"{"turn":1,"hour":8.5,"tick":"3"}"#).is_err());
}

#[test]
fn when_out_of_range_rejected() {
    let mut when: When = serde_json::from_str(WHEN_OK).unwrap();
    when.turn = -1;
    assert_matches!(when.validate(), Err(Error(_)));
    when.turn = 1;
    when.tick = -1;
    assert_matches!(when.validate(), Err(Error(_)));
    when.tick = 3;
    when.hour = Some(24.5);
    assert_matches!(when.validate(), Err(Error(_)));
    when.hour = Some(-0.5);
    assert_matches!(when.validate(), Err(Error(_)));
}

// --- `Atom`：九键 -----------------------------------------------------------

const ATOM_OK: &str = r#"{"aid":7,"type":"fact","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[3],"tags":["冷"]}"#;

#[test]
fn atom_valid_ok() {
    let atom: Atom = serde_json::from_str(ATOM_OK).unwrap();
    assert!(atom.validate().is_ok());
    assert_eq!(atom.aid, 7);
    assert_eq!(atom.kind, "fact");
}

#[test]
fn atom_missing_unknown_wrong_type_rejected() {
    assert!(serde_json::from_str::<Atom>(r#"{"aid":7,"type":"fact","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[3]}"#).is_err());
    assert!(serde_json::from_str::<Atom>(r#"{"aid":7,"type":"fact","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[3],"tags":[],"x":1}"#).is_err());
    assert!(serde_json::from_str::<Atom>(r#"{"aid":"7","type":"fact","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[3],"tags":[]}"#).is_err());
    // 嵌套时间词的类型不符同样在反序列化期被拒。
    assert!(serde_json::from_str::<Atom>(r#"{"aid":7,"type":"fact","who":"甲","when":{"turn":1,"hour":"8.5","tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[],"tags":[]}"#).is_err());
    // `tags` 必须是字符串序列。
    assert!(serde_json::from_str::<Atom>(r#"{"aid":7,"type":"fact","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","content":"甲持刀","prev":null,"evidence":[],"tags":"冷"}"#).is_err());
}

#[test]
fn atom_type_out_of_set_rejected() {
    let mut atom: Atom = serde_json::from_str(ATOM_OK).unwrap();
    atom.kind = "plot".to_string();
    assert_matches!(atom.validate(), Err(Error(_)));
}

#[test]
fn atom_when_out_of_range_rejected() {
    let mut atom: Atom = serde_json::from_str(ATOM_OK).unwrap();
    atom.when.hour = Some(30.0);
    assert_matches!(atom.validate(), Err(Error(_)));
}

// --- `Edge`：四键 -----------------------------------------------------------

const EDGE_OK: &str = r#"{"src":1,"dst":2,"rel":"causes","conf":0.5}"#;

#[test]
fn edge_valid_ok() {
    let edge: Edge = serde_json::from_str(EDGE_OK).unwrap();
    assert!(edge.validate().is_ok());
}

#[test]
fn edge_missing_unknown_wrong_type_rejected() {
    assert!(serde_json::from_str::<Edge>(r#"{"src":1,"dst":2,"rel":"causes"}"#).is_err());
    assert!(
        serde_json::from_str::<Edge>(r#"{"src":1,"dst":2,"rel":"causes","conf":0.5,"x":1}"#)
            .is_err()
    );
    assert!(
        serde_json::from_str::<Edge>(r#"{"src":"1","dst":2,"rel":"causes","conf":0.5}"#).is_err()
    );
    // `rel` 是字符串面（闭集外的字面由 `validate` 报 `Err`，形状不符在反序列化期即拒）。
    assert!(serde_json::from_str::<Edge>(r#"{"src":1,"dst":2,"rel":7,"conf":0.5}"#).is_err());
}

#[test]
fn edge_src_eq_dst_rejected() {
    let mut edge: Edge = serde_json::from_str(EDGE_OK).unwrap();
    edge.dst = edge.src;
    assert_matches!(edge.validate(), Err(Error(_)));
}

#[test]
fn edge_conf_out_of_range_rejected() {
    let mut edge: Edge = serde_json::from_str(EDGE_OK).unwrap();
    edge.conf = 1.5;
    assert_matches!(edge.validate(), Err(Error(_)));
    edge.conf = -0.1;
    assert_matches!(edge.validate(), Err(Error(_)));
}

#[test]
fn edge_rel_out_of_set_rejected() {
    let mut edge: Edge = serde_json::from_str(EDGE_OK).unwrap();
    edge.rel = "plot".to_string();
    assert_matches!(edge.validate(), Err(Error(_)));
}

// --- `Event`：十一键 --------------------------------------------------------

const EVENT_OK: &str = r#"{"eid":11,"kind":"act","who":["甲"],"when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":[],"dependencies":[],"is_major":true,"death":false}"#;

#[test]
fn event_valid_ok() {
    let event: Event = serde_json::from_str(EVENT_OK).unwrap();
    assert!(event.validate().is_ok());
    assert_eq!(event.eid, 11);
    assert_eq!(event.who, ["甲".to_string()]);
}

#[test]
fn event_missing_unknown_wrong_type_rejected() {
    // 缺失 death 即未知，合法；只有类型错误与未知键才拒收。
    assert!(serde_json::from_str::<Event>(r#"{"eid":11,"kind":"act","who":["甲"],"when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":[],"dependencies":[],"is_major":true}"#).is_ok());
    assert!(serde_json::from_str::<Event>(r#"{"eid":11,"kind":"act","who":["甲"],"when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":[],"dependencies":[],"is_major":true,"death":false,"x":1}"#).is_err());
    assert!(serde_json::from_str::<Event>(r#"{"eid":"11","kind":"act","who":["甲"],"when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":[],"dependencies":[],"is_major":true,"death":false}"#).is_err());
    // `who` 必须是字符串序列，`successors` 必须是整数序列。
    assert!(serde_json::from_str::<Event>(r#"{"eid":11,"kind":"act","who":"甲","when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":[],"dependencies":[],"is_major":true,"death":false}"#).is_err());
    assert!(serde_json::from_str::<Event>(r#"{"eid":11,"kind":"act","who":["甲"],"when":{"turn":1,"hour":8.5,"tick":3},"where":"北门","text":"甲攻北门","cause_eid":null,"successors":["12"],"dependencies":[],"is_major":true,"death":false}"#).is_err());
}

#[test]
fn event_kind_out_of_set_rejected() {
    let mut event: Event = serde_json::from_str(EVENT_OK).unwrap();
    event.kind = "plot".to_string();
    assert_matches!(event.validate(), Err(Error(_)));
}

#[test]
fn event_who_and_text_must_be_non_empty() {
    let mut event: Event = serde_json::from_str(EVENT_OK).unwrap();
    event.who = vec![];
    assert_matches!(event.validate(), Err(Error(_)));
    event.who = vec!["甲".to_string()];
    event.text = String::new();
    assert_matches!(event.validate(), Err(Error(_)));
}

#[test]
fn event_successors_must_be_empty() {
    let mut event: Event = serde_json::from_str(EVENT_OK).unwrap();
    event.successors = vec![12];
    assert_matches!(event.validate(), Err(Error(_)));
}

#[test]
fn event_death_must_follow_kind() {
    let mut event: Event = serde_json::from_str(EVENT_OK).unwrap();
    // `act` 的推论是 `death == false`。
    event.death = Some(true);
    assert_matches!(event.validate(), Err(Error(_)));
    // `death` / `remove` 的推论是 `death == true`。
    event.kind = "death".to_string();
    event.death = Some(false);
    assert_matches!(event.validate(), Err(Error(_)));
    event.death = Some(true);
    assert!(event.validate().is_ok());
    event.kind = "remove".to_string();
    assert!(event.validate().is_ok());
}

// --- `Entry`：四键 ----------------------------------------------------------

const ENTRY_OK: &str = r#"{"value":3,"etype":"scalar","rev":1,"last_aid":null}"#;

#[test]
fn entry_valid_ok() {
    let entry: Entry = serde_json::from_str(ENTRY_OK).unwrap();
    assert!(entry.validate().is_ok());
}

#[test]
fn entry_missing_unknown_wrong_type_rejected() {
    // 缺 `rev`（非 `Option` 键）：反序列化期即拒。
    assert!(serde_json::from_str::<Entry>(r#"{"value":3,"etype":"scalar"}"#).is_err());
    assert!(
        serde_json::from_str::<Entry>(
            r#"{"value":3,"etype":"scalar","rev":1,"last_aid":null,"x":1}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<Entry>(r#"{"value":3,"etype":"scalar","rev":"1","last_aid":null}"#)
            .is_err()
    );
    // `etype` 是字符串面：形状不符在反序列化期即拒（闭集外的字面由 `validate` 报 `Err`）。
    assert!(
        serde_json::from_str::<Entry>(r#"{"value":3,"etype":7,"rev":1,"last_aid":null}"#).is_err()
    );
}

#[test]
fn entry_etype_out_of_set_rejected() {
    let mut entry: Entry = serde_json::from_str(ENTRY_OK).unwrap();
    entry.etype = "plot".to_string();
    assert_matches!(entry.validate(), Err(Error(_)));
}

#[test]
fn entry_shape_must_follow_etype() {
    let mut entry: Entry = serde_json::from_str(ENTRY_OK).unwrap();
    entry.etype = "list".to_string();
    assert_matches!(entry.validate(), Err(Error(_)));
    entry.etype = "bool".to_string();
    assert_matches!(entry.validate(), Err(Error(_)));
    entry.etype = "map".to_string();
    assert_matches!(entry.validate(), Err(Error(_)));
    entry.etype = "scalar".to_string();
    entry.value = serde_json::json!([]);
    assert_matches!(entry.validate(), Err(Error(_)));
    entry.value = serde_json::json!("文本");
    assert!(entry.validate().is_ok());
}

// --- `Snapshot`：五键 -------------------------------------------------------

const SNAPSHOT_OK: &str = r#"{"version":1,"turn":1,"hour":8.5,"tick":3,"entries":{}}"#;

#[test]
fn snapshot_valid_ok() {
    let snapshot: Snapshot = serde_json::from_str(SNAPSHOT_OK).unwrap();
    assert!(snapshot.validate().is_ok());
}

#[test]
fn snapshot_missing_unknown_wrong_type_rejected() {
    assert!(
        serde_json::from_str::<Snapshot>(r#"{"version":1,"turn":1,"hour":8.5,"tick":3}"#).is_err()
    );
    assert!(
        serde_json::from_str::<Snapshot>(
            r#"{"version":1,"turn":1,"hour":8.5,"tick":3,"entries":{},"x":1}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<Snapshot>(
            r#"{"version":"1","turn":1,"hour":8.5,"tick":3,"entries":{}}"#
        )
        .is_err()
    );
}

#[test]
fn snapshot_entries_must_be_object() {
    // `entries` 是条目表（对象面）：数组面反序列化期即拒。
    assert!(
        serde_json::from_str::<Snapshot>(
            r#"{"version":1,"turn":1,"hour":8.5,"tick":3,"entries":[]}"#
        )
        .is_err()
    );
}

#[test]
fn snapshot_turn_and_tick_out_of_range_rejected() {
    let mut snapshot: Snapshot = serde_json::from_str(SNAPSHOT_OK).unwrap();
    snapshot.turn = -1;
    assert_matches!(snapshot.validate(), Err(Error(_)));
    snapshot.turn = 1;
    snapshot.tick = -1;
    assert_matches!(snapshot.validate(), Err(Error(_)));
    snapshot.tick = 3;
    snapshot.hour = Some(24.5);
    assert_matches!(snapshot.validate(), Err(Error(_)));
}

#[test]
fn snapshot_version_must_match_schema_version() {
    let mut snapshot: Snapshot = serde_json::from_str(SNAPSHOT_OK).unwrap();
    snapshot.version = 2;
    assert_matches!(snapshot.validate(), Err(Error(_)));
}

#[test]
fn snapshot_hour_out_of_range_rejected() {
    let mut snapshot: Snapshot = serde_json::from_str(SNAPSHOT_OK).unwrap();
    snapshot.hour = Some(25.0);
    assert_matches!(snapshot.validate(), Err(Error(_)));
}

// --- `Checkpoint`：八键 -----------------------------------------------------

const CHECKPOINT_OK: &str = r#"{"version":1,"producer":"kernel_store","generation":1,"round_no":2,"created_wall":"2026-10-25T00:00:00Z","partitions":{"rng":{}},"head_fingerprint":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad","prev_fingerprint":"sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"}"#;

#[test]
fn checkpoint_valid_ok() {
    let checkpoint: Checkpoint = serde_json::from_str(CHECKPOINT_OK).unwrap();
    assert!(checkpoint.validate().is_ok());
}

#[test]
fn checkpoint_missing_unknown_wrong_type_rejected() {
    let missing = format!(
        r#"{{"version":1,"producer":"kernel_store","generation":1,"round_no":2,"created_wall":"x","partitions":{{"rng":{{}}}},"head_fingerprint":"{DIGEST}"}}"#
    );
    assert!(serde_json::from_str::<Checkpoint>(&missing).is_err());
    let unknown = format!(
        r#"{{"version":1,"producer":"kernel_store","generation":1,"round_no":2,"created_wall":"x","partitions":{{"rng":{{}}}},"head_fingerprint":"{DIGEST}","prev_fingerprint":"{DIGEST}","x":1}}"#
    );
    assert!(serde_json::from_str::<Checkpoint>(&unknown).is_err());
    let wrong_type = format!(
        r#"{{"version":"1","producer":"kernel_store","generation":1,"round_no":2,"created_wall":"x","partitions":{{"rng":{{}}}},"head_fingerprint":"{DIGEST}","prev_fingerprint":"{DIGEST}"}}"#
    );
    assert!(serde_json::from_str::<Checkpoint>(&wrong_type).is_err());
}

#[test]
fn checkpoint_version_must_match_schema_version() {
    let mut checkpoint: Checkpoint = serde_json::from_str(CHECKPOINT_OK).unwrap();
    checkpoint.version = 7;
    assert_matches!(checkpoint.validate(), Err(Error(_)));
}

#[test]
fn checkpoint_partition_keys_must_be_in_closed_set() {
    let mut checkpoint: Checkpoint = serde_json::from_str(CHECKPOINT_OK).unwrap();
    checkpoint
        .partitions
        .insert("plot".to_string(), serde_json::json!({}));
    assert_matches!(checkpoint.validate(), Err(Error(_)));
}

#[test]
fn checkpoint_digest_fields_must_be_valid_digests() {
    // 指纹字段的落盘面是 `"sha256:"` + 64 位 hex；不合者反序列化期即拒。
    let bad = r#"{"version":1,"producer":"kernel_store","generation":1,"round_no":2,"created_wall":"x","partitions":{"rng":{}},"head_fingerprint":"sha256:00","prev_fingerprint":"sha256:00"}"#;
    assert!(serde_json::from_str::<Checkpoint>(bad).is_err());
    let good = format!(
        r#"{{"version":1,"producer":"kernel_store","generation":1,"round_no":2,"created_wall":"x","partitions":{{"rng":{{}}}},"head_fingerprint":"{DIGEST}","prev_fingerprint":"{DIGEST}"}}"#
    );
    let checkpoint: Checkpoint = serde_json::from_str(&good).unwrap();
    assert!(checkpoint.validate().is_ok());
    assert_eq!(checkpoint.head_fingerprint.to_hex().len(), 64);
}

#[test]
fn checkpoint_two_fingerprints_carry_the_chain() {
    // 双指纹成链：`prev_fingerprint` 接上一档的 `head_fingerprint`。这是跨对象关系，
    // 判据落在生产方（`kernel::store::checkpoint::save`）与其 `tests/checkpoint_chain.rs`；
    // 本件保证两枚指纹逐字节过序列化往返、不被改写（成链比对由生产方做）。
    let first = Checkpoint {
        version: 1,
        producer: "kernel_store".to_string(),
        generation: 1,
        round_no: 1,
        created_wall: "2026-10-25T00:00:00Z".to_string(),
        partitions: BTreeMap::new(),
        head_fingerprint: Digest::of_text("head-1"),
        prev_fingerprint: Digest::of_text("prev-0"),
    };
    let second = Checkpoint {
        generation: 2,
        round_no: 2,
        head_fingerprint: Digest::of_text("head-2"),
        prev_fingerprint: first.head_fingerprint,
        ..first.clone()
    };
    assert!(first.validate().is_ok());
    assert!(second.validate().is_ok());
    let json = serde_json::to_string(&second).unwrap();
    let back: Checkpoint = serde_json::from_str(&json).unwrap();
    assert_eq!(back.prev_fingerprint, first.head_fingerprint);
    assert_ne!(back.prev_fingerprint, back.head_fingerprint);
}

#[test]
fn checkpoint_partitions_may_be_empty() {
    // 空分区表是合法面（首档尚无分区内容）。
    let mut checkpoint: Checkpoint = serde_json::from_str(CHECKPOINT_OK).unwrap();
    checkpoint.partitions.clear();
    assert!(checkpoint.validate().is_ok());
}
