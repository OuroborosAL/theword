#![expect(clippy::unwrap_used, reason = "测试")]

//! 形状面：`SmallVec` 与 `Vec` 的落盘字节逐字节相等。
//!
//! 全程内存构造：不读盘、不触网。

use kernel::schema::material_pack::Tick;
use serde::Serialize;
use smallvec::SmallVec;
use support::assert_matches;

/// 槽形状的行面（`Vec` 版与 `SmallVec` 版各一份，字段面相同）。
#[derive(Serialize)]
struct Slotish {
    /// 动作面。
    actions: Vec<Tick>,
}

/// 槽形状的行面（`SmallVec` 版）。
#[derive(Serialize)]
struct Small {
    /// 动作面。
    actions: SmallVec<[Tick; 2]>,
}

/// 同一份字符串数据，`Vec` 与 `SmallVec` 的落盘字节逐字节相等。
#[test]
fn 字符串序列的两种容器落盘字节相等() {
    let items = vec![String::from("甲"), String::from("乙"), String::from("丙")];
    let small: SmallVec<[String; 4]> = SmallVec::from_vec(items.clone());
    let left = serde_json::to_string(&small).unwrap();
    let right = serde_json::to_string(&items).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());
    assert_eq!(left, r#"["甲","乙","丙"]"#);
    assert_matches!(
        serde_json::from_str::<serde_json::Value>(&left).unwrap().as_array(),
        Some(array) if array.len() == 3
    );
}

/// 素材包行面（`Tick`）在两种容器下的落盘字节逐字节相等。
#[test]
fn 行面序列的两种容器落盘字节相等() {
    let items = vec![
        Tick {
            who: String::from("甲"),
            kind: String::from("act"),
            text: String::from("第1句"),
            eid: 1,
        },
        Tick {
            who: String::from("甲"),
            kind: String::from("speech"),
            text: String::from("第2句"),
            eid: 2,
        },
    ];
    let small: SmallVec<[Tick; 2]> = SmallVec::from_vec(items.clone());
    let left = serde_json::to_string(&small).unwrap();
    let right = serde_json::to_string(&items).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());
}

/// 结构体字段：换成 `SmallVec` 也不改落盘字节。
#[test]
fn 结构体字段换容器不改落盘字节() {
    let items = vec![
        Tick {
            who: String::from("甲"),
            kind: String::from("act"),
            text: String::from("第1句"),
            eid: 1,
        },
        Tick {
            who: String::from("甲"),
            kind: String::from("ledger"),
            text: String::from("第2句"),
            eid: 2,
        },
    ];
    let wide = Slotish {
        actions: items.clone(),
    };
    let narrow = Small {
        actions: SmallVec::from_vec(items.clone()),
    };
    let left = serde_json::to_string(&wide).unwrap();
    let right = serde_json::to_string(&narrow).unwrap();
    assert_eq!(left.as_bytes(), right.as_bytes());
    assert_eq!(
        left,
        r#"{"actions":[{"who":"甲","kind":"act","text":"第1句","eid":1},{"who":"甲","kind":"ledger","text":"第2句","eid":2}]}"#
    );
}
