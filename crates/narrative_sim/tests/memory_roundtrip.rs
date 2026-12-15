//! 存档往返与回合轴验收（§8.4 不变量 1 / 2）：200 条回合摘要不被自己抹平、
//! `from_dict(to_dict())` 往返幂等、删条目后新增 `kid` 不撞。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]

use narrative_sim::knowledge::{Base, Item, Kid};
use narrative_sim::story_memory::{Compression, Entry, Store};

/// 一条回合摘要（正文只差回合号——回合轴若被词法抹平，这里就会塌成 1 条）。
fn summary(round: i64) -> Entry {
    Entry {
        r#type: "turn".to_string(),
        text: format!("第{round}回合 甲与乙在市集相遇"),
        atoms: vec![round.to_string()],
        tags: vec!["甲".to_string(), "乙".to_string()],
        round,
        importance: 0.4,
        pinned: false,
        provenance: "round".to_string(),
        clock: f64::from(i32::try_from(round).unwrap()),
        loc: "市集".to_string(),
        era: "今".to_string(),
        retracted: false,
        stale: false,
        stale_reason: None,
        stale_round: None,
        recorded_turn: Some(round),
        level: Compression::Raw,
    }
}

/// ① 回合轴不被自己抹平：200 条回合摘要入库存 200 条。
#[test]
fn two_hundred_round_summaries_stay_two_hundred() {
    let mut store = Store::new();
    for round in 0..200 {
        let added = store.add(summary(round));
        assert!(added, "第 {round} 回合是新增而不是被合入");
    }
    assert_eq!(store.entries().len(), 200, "回合轴不被自己抹平");
    let rounds: Vec<i64> = store.entries().iter().map(|entry| entry.round).collect();
    let mut sorted = rounds.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..200).collect::<Vec<i64>>(), "200 个回合号各一条");
}

/// ② 序列化幂等：`from_dict(to_dict())` 往返后条目与再存档逐项相等。
#[test]
fn roundtrip_is_idempotent() {
    let mut store = Store::new();
    for round in 0..8 {
        assert!(store.add(summary(round)));
    }
    let first = store.to_dict();
    let restored = Store::from_dict(&first).unwrap();
    assert_eq!(restored.entries(), store.entries(), "往返后条目逐项相等");
    let second = restored.to_dict();
    assert_eq!(second, first, "from_dict(to_dict()) 往返幂等");
    let again = Store::from_dict(&second).unwrap();
    assert_eq!(again.to_dict(), first, "二次往返仍幂等");
}

/// 缺 `entries` 键是「加载失败」而不是「空库」（§8.4 降级与缺失纪律）。
#[test]
fn missing_entries_key_is_load_failure() {
    let empty = serde_json::json!({ "version": 1 });
    assert!(Store::from_dict(&empty).is_none(), "缺值不给默认表");
}

/// ③ 删条目后新增 `kid` 不撞：`next_kid` 单调，不靠 `items.len()` 复原。
#[test]
fn kid_does_not_collide_after_remove() {
    let mut base = Base::default();
    let first = base.append(Item {
        kid: Kid(0),
        text: "甲欠乙三贯".to_string(),
        keys: vec!["甲".to_string()],
        activations: 0,
        weight: 1.0,
        removed: false,
    });
    let second = base.append(Item {
        kid: Kid(0),
        text: "乙在城南".to_string(),
        keys: vec!["乙".to_string()],
        activations: 0,
        weight: 1.0,
        removed: false,
    });
    assert_ne!(first, second, "两次分配不得同号");
    assert!(base.remove(first), "删得到条目");
    let third = base.append(Item {
        kid: Kid(0),
        text: "丙来访".to_string(),
        keys: vec!["丙".to_string()],
        activations: 0,
        weight: 1.0,
        removed: false,
    });
    assert_eq!(third, Kid(2), "删除后分配继续向前，不复用旧号");
    let live: Vec<Kid> = base.items().iter().map(|item| item.kid).collect();
    assert_eq!(live, vec![second, third], "没有静默覆盖");
    assert!(!live.contains(&first), "被删的号不回填");
}
