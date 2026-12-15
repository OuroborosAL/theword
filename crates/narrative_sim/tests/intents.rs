//! 意图层的验收用例。
//!
//! 本片无网络面：`intents` 是纯台账计算，全部用例只用本地字面输入。

use narrative_sim::intents::{
    Book, Item, Status, Strategy, Violation, decide, is_terminal, repair_state,
};
use support::assert_matches;

/// 造一条指定状态的条目（字段是 `pub`，构造即结构体字面量）。
fn item(text: &str, status: Status, priority: f32, agent: &str) -> Item {
    Item {
        text: String::from(text),
        status,
        priority,
        agent: String::from(agent),
    }
}

/// 转移矩阵：`(当前, 目标, 是否合法)`。表与 `Item::transition` 的穷尽 `match` 同式，
/// 4 × 4 = 16 行逐条覆盖——这就是「四变体的转移穷尽」的可断言形态。
const MATRIX: &[(Status, Status, bool)] = &[
    (Status::Open, Status::Open, true),
    (Status::Open, Status::Doing, true),
    (Status::Open, Status::Done, true),
    (Status::Open, Status::Dropped, true),
    (Status::Doing, Status::Open, false),
    (Status::Doing, Status::Doing, true),
    (Status::Doing, Status::Done, true),
    (Status::Doing, Status::Dropped, true),
    (Status::Done, Status::Open, false),
    (Status::Done, Status::Doing, false),
    (Status::Done, Status::Done, true),
    (Status::Done, Status::Dropped, false),
    (Status::Dropped, Status::Open, false),
    (Status::Dropped, Status::Doing, false),
    (Status::Dropped, Status::Done, false),
    (Status::Dropped, Status::Dropped, true),
];

/// 台账的只读投影：`Full` 只读、不改台账，故可作为「前后不变」的比对快照。
fn snapshot(book: &Book) -> Vec<(String, Status, f32, String)> {
    let mut rows: Vec<(String, Status, f32, String)> = ["甲", "乙"]
        .iter()
        .flat_map(|agent| decide(book, Strategy::Full, agent))
        .map(|row| (row.text, row.status, row.priority, row.agent))
        .collect();
    rows.sort_by(|left, right| left.0.cmp(&right.0));
    rows
}

/// ① 四变体的转移穷尽：16 种组合逐条比对，非法转移**不改状态**且 `Err` 载荷是
/// `Violation`（带当前态与目标态）。
#[test]
fn status_transitions_are_exhaustive() {
    assert_eq!(MATRIX.len(), Status::ALL.len() * Status::ALL.len());

    for (from, to, legal) in MATRIX {
        let mut target = item("守夜", *from, 0.5, "甲");
        let outcome = target.transition(*to);
        if *legal {
            assert!(outcome.is_ok(), "{from:?} → {to:?} 应合法");
            assert_eq!(target.status, *to, "合法转移应落到位");
        } else {
            // `Err` 的载荷是模块内值类型：带当前态与目标态（规格 :1012-1013）。
            assert_matches!(
                outcome,
                Err(Violation { from: was_from, to: was_to })
                    if was_from == *from && was_to == *to
            );
            assert_eq!(target.status, *from, "非法转移不得改状态");
        }
    }
}

/// ② `decide` 在 `ReadOnly` 下不产生写动作：返回空表，且台账逐条不变。
#[test]
fn read_only_decide_yields_nothing() {
    let mut book = Book::default();
    book.add(item("把灯熄了", Status::Open, 0.9, "甲"));
    book.add(item("给乙送伞", Status::Doing, 0.4, "甲"));
    book.add(item("去码头", Status::Open, 0.7, "乙"));

    let before = snapshot(&book);

    let picked = decide(&book, Strategy::ReadOnly, "甲");
    assert!(picked.is_empty(), "ReadOnly 不产生写动作");
    assert_eq!(snapshot(&book), before, "台账不得被改写");
}

/// `Full` 下按「`Doing` 先于 `Open`、同状态内优先级降序」返回该角色的非终态条目。
#[test]
fn full_decide_orders_by_status_then_priority() {
    let mut book = Book::default();
    book.add(item("把灯熄了", Status::Open, 0.9, "甲"));
    book.add(item("给乙送伞", Status::Doing, 0.4, "甲"));
    book.add(item("写回信", Status::Open, 0.7, "甲"));
    book.add(item("已办完的事", Status::Done, 1.0, "甲"));
    book.add(item("去码头", Status::Open, 1.0, "乙"));

    let picked = decide(&book, Strategy::Full, "甲");
    let texts: Vec<&str> = picked.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, vec!["给乙送伞", "把灯熄了", "写回信"]);

    assert!(decide(&Book::default(), Strategy::Full, "甲").is_empty());
    assert!(decide(&book, Strategy::Full, "丙").is_empty());
}

/// ③ `is_terminal` 与终态一致：`Done` / `Dropped` 为真，`Open` / `Doing` 为假；
/// 台账级的 `Book::is_terminal` 与条目级同判据。
#[test]
fn is_terminal_matches_terminal_states() {
    for status in Status::ALL.iter().copied() {
        let expected = matches!(status, Status::Done | Status::Dropped);
        assert_eq!(is_terminal(&item("守夜", status, 0.5, "甲")), expected);
    }

    let mut book = Book::default();
    book.add(item("守夜", Status::Open, 0.5, "甲"));
    // 未在册的正文 ⇒ `false`（不是「空真」）。
    assert!(!book.is_terminal("不存在的待办"));
    assert!(!book.is_terminal("守夜"));

    book.archive("守夜");
    assert!(book.is_terminal("守夜"), "经归档口后即为终态");
    // 归档不删除条目：再次归档无动作，终态保持不变。
    book.archive("守夜");
    assert!(book.is_terminal("守夜"));
    // 未在册的正文归档不 panic、不产生效果。
    book.archive("不存在的待办");
    assert!(!book.is_terminal("不存在的待办"));
}

/// 归档键面闭合：重名的非终态条目由 `repair_state` 收敛为一条，`archive` 是唯一的
/// 「置终态」口；`repair_state` 同时把越界与 `NaN` 优先级钳回并返回修复条数。
#[test]
fn book_key_surface_is_closed() {
    let mut book = Book::default();
    book.add(item("守夜", Status::Open, 3.5, "甲"));
    book.add(item("守夜", Status::Open, f32::NAN, "甲"));
    book.add(item("去码头", Status::Open, 0.2, "甲"));

    // 新增口只追加：重名两条都还在册、都非终态（键面判为「未归档」）。
    assert!(!book.is_terminal("守夜"));
    assert_eq!(snapshot(&book).len(), 3);

    // 两条越界优先级各钳一次 + 一条重名归档 = 3。
    assert_eq!(repair_state(&mut book), 3);
    // 收敛后「守夜」恰剩一条非终态（首条保留），键面有确定答案。
    let kept: Vec<(String, Status, f32, String)> = snapshot(&book)
        .into_iter()
        .filter(|row| row.0 == "守夜")
        .collect();
    assert_eq!(kept.len(), 1, "重名收敛为首条一条非终态");
    assert!((0.0..=1.0).contains(&kept[0].2), "钳制后优先级回到区间内");
    assert!(!book.is_terminal("守夜"), "仍有非终态条目");

    // 归档口置终态后键面判为已归档，且归档不删条目。
    book.archive("守夜");
    assert!(book.is_terminal("守夜"));
    assert!(!book.is_terminal("去码头"));

    // 决策面：`Full` 只回非终态条目（「去码头」），优先级在区间内。
    let picked = decide(&book, Strategy::Full, "甲");
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].text, "去码头");
    assert!((0.0..=1.0).contains(&picked[0].priority));

    // 幂等：已修复的台账再修一次，修复数为 0。
    assert_eq!(repair_state(&mut book), 0);
}
