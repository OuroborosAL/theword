//! 小说验收汇总面（§11.12.6）的验收用例：五键顶层闭集、多一键即反序列化失败、
//! 闸结论一律以 `Outcome` 表达、`Name` 六变体穷尽、以及「不设 `acceptance(...)` 转发函数」。
//!
//! 零文件零网络：汇总是纯构造（不跑闸、不调 LLM、不读文件），本文件只用结构体字面量
//! 直接构造 `Report`——即规格要求的调用形态（`novel.md:1108`）。
#![expect(
    clippy::unwrap_used,
    reason = "测试允许 unwrap；生产面由 workspace lints 拒绝"
)]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use novel::acceptance::{Name, Report};
use novel::chapter_gate::{Outcome, Veto, Why};
use novel::constory;
use novel::prose_signals::Signals;
use novel::reconcile;
use serde_json::{Map, Value, json};
use support::assert_matches;

// ---------------------------------------------------------------------------
// 造数：五字段的结构体字面量（没有构造函数，也不该有）
// ---------------------------------------------------------------------------

/// 空的五维一致性报告（五维分布键恒在，值全 0）。
fn constory_report() -> constory::Report {
    let mut by_category = std::collections::BTreeMap::new();
    for category in constory::Grade::ALL {
        let _ = by_category.insert(*category, 0);
    }
    constory::Report {
        categories: constory::Grade::ALL.to_vec(),
        errors: Vec::new(),
        n_errors: 0,
        ced: 0.0,
        by_category,
    }
}

/// 空的对账报告（无候选句、无事件）。
fn reconcile_report() -> reconcile::Report {
    reconcile::Report {
        coverage: 0.0,
        hallucination_ratio: 0.0,
        score: 0.0,
        anchors: Vec::new(),
        missing: Vec::new(),
        n_candidates: 0,
        n_exempt: 0,
    }
}

/// 六条闸结论，一条一种状态（覆盖 `Outcome` 的四态）。
fn gates() -> Vec<(Name, Outcome)> {
    vec![
        (Name::Capacity, Outcome::Passed),
        (
            Name::SixDim,
            Outcome::Rejected(Veto::SixDim {
                dim: narrative_primitives::textsets::Dim::Location,
                detail: "地点不在已知集合内".to_string(),
            }),
        ),
        (
            Name::Reconcile,
            Outcome::NeedsDecision(Veto::Reconcile {
                detail: "覆盖率临界".to_string(),
            }),
        ),
        (
            Name::Constory,
            Outcome::Rejected(Veto::Constory {
                category: constory::Grade::Timeline,
                detail: "时序冲突".to_string(),
            }),
        ),
        (
            Name::Prose,
            Outcome::Rejected(Veto::Prose {
                detail: "AI 味越界".to_string(),
            }),
        ),
        (Name::Style, Outcome::NotExecuted(Why::MissingInput)),
    ]
}

/// 一份完整汇总体：五个字段全 pub，直接字面量构造。
fn report() -> Report {
    Report {
        gates: gates(),
        constory: constory_report(),
        reconcile: reconcile_report(),
        prose: Signals::default(),
        drift: Vec::new(),
    }
}

// ---------------------------------------------------------------------------
// 用例
// ---------------------------------------------------------------------------

/// `Name` 六变体穷尽：每一项各一条闸结论，且落盘串六个互不相同。
#[test]
fn name_has_exactly_six_variants() {
    let names = gates()
        .into_iter()
        .map(|(name, _)| name)
        .collect::<Vec<_>>();
    for expected in [
        Name::Capacity,
        Name::SixDim,
        Name::Reconcile,
        Name::Constory,
        Name::Prose,
        Name::Style,
    ] {
        assert!(
            names.contains(&expected),
            "六个闸名须各出现一条：缺少 {expected:?}"
        );
    }
    assert_eq!(Name::ALL.len(), 6, "闸名闭集恰六项");

    let mut wire: Vec<&str> = Name::ALL.iter().map(|name| name.as_str()).collect();
    wire.sort_unstable();
    wire.dedup();
    assert_eq!(wire.len(), 6, "六个落盘串互不相同");

    // 穷尽 match：新增变体时这里会编译失败。
    for name in Name::ALL {
        let text = match name {
            Name::Capacity => "capacity",
            Name::SixDim => "six_dim",
            Name::Reconcile => "reconcile",
            Name::Constory => "constory",
            Name::Prose => "prose",
            Name::Style => "style",
        };
        assert_eq!(name.as_str(), text);
    }
}

/// 顶层键集恰为 `gates` / `constory` / `reconcile` / `prose` / `drift` 五键。
#[test]
fn top_level_keys_are_closed() {
    let text = serde_json::to_string(&report()).unwrap();
    let value: Value = serde_json::from_str(&text).unwrap();
    let object = value.as_object().unwrap();
    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec!["constory", "drift", "gates", "prose", "reconcile"],
        "汇总体的顶层键集恰五键"
    );
}

/// `deny_unknown_fields`：多一个键在反序列化期即失败（不多不少地拒收）。
#[test]
fn extra_key_fails_deserialization() {
    let value: Value = serde_json::from_str(&serde_json::to_string(&report()).unwrap()).unwrap();
    let Value::Object(object) = value else {
        panic!("汇总体的序列化形态是对象");
    };
    let mut with_extra: Map<String, Value> = object;
    let _ = with_extra.insert("chapter".to_string(), json!("ch1"));

    assert!(
        serde_json::from_value::<Report>(Value::Object(with_extra)).is_err(),
        "多一个键（章节不在汇总体里，`novel.md:1113`）必须反序列化失败"
    );

    // 对照：不许多键的那份可往返。
    let round: Report = serde_json::from_str(&serde_json::to_string(&report()).unwrap()).unwrap();
    assert_eq!(round.gates.len(), 6);
}

/// 闸结论一律以 `Outcome` 表达：四态各可判别，且不另立第二套结论类型。
#[test]
fn gate_verdicts_are_outcome() {
    let report = report();
    let mut states = Vec::new();
    for (name, outcome) in &report.gates {
        let tag = match outcome {
            Outcome::Passed => "passed",
            Outcome::Rejected(_) => "rejected",
            Outcome::NeedsDecision(_) => "needs_decision",
            Outcome::NotExecuted(_) => "not_executed",
        };
        states.push((*name, tag));
    }
    assert_eq!(states.len(), 6);
    assert!(states.contains(&(Name::Capacity, "passed")));
    assert!(states.contains(&(Name::SixDim, "rejected")));
    assert!(states.contains(&(Name::Reconcile, "needs_decision")));
    assert!(states.contains(&(Name::Style, "not_executed")));

    // 载荷可判别：`NotExecuted` 的载荷是闭集 `Why`，不是自由文本。
    let last = report.gates.last().map(|(_, outcome)| outcome.clone());
    assert_matches!(last, Some(Outcome::NotExecuted(Why::MissingInput)));

    // 五键里的闸结论随 `Report` 一起可序列化回原值（含 `Veto::SixDim` 的 `Dim` 过桥）：
    // 值级相等——`dim` 与 `detail` 两字段逐项相等（不是只看变体名）。
    let text = serde_json::to_string(&report).unwrap();
    let back: Report = serde_json::from_str(&text).unwrap();
    let Some((_, Outcome::Rejected(Veto::SixDim { dim, detail }))) = back.gates.get(1) else {
        panic!("六维门的否决结论须逐项还原");
    };
    assert_eq!(
        *dim,
        narrative_primitives::textsets::Dim::Location,
        "过桥还原的 dim 值须相等"
    );
    assert_eq!(
        detail.as_str(),
        "地点不在已知集合内",
        "过桥还原的 detail 值须相等"
    );
}

/// `dim_wire` 的错误面：落盘串表外即在反序列化期失败（不静默回退到某个维度）。
#[test]
fn unknown_dim_string_fails_deserialization() {
    // 把六维门的 dim 落盘串改成表外串 ⇒ 读回时即拒。
    let mut value: Value =
        serde_json::from_str(&serde_json::to_string(&report()).unwrap()).unwrap();
    let Some(gate) = value
        .get_mut("gates")
        .and_then(Value::as_array_mut)
        .and_then(|gates| gates.get_mut(1))
    else {
        panic!("汇总体须含六维门那条闸结论");
    };
    let Some(dim) = gate
        .get_mut(1)
        .and_then(|outcome| outcome.get_mut("Rejected"))
        .and_then(|veto| veto.get_mut("SixDim"))
        .and_then(|six| six.get_mut("dim"))
    else {
        panic!("六维门的否决结论须含 dim 字段");
    };
    *dim = json!("not_a_dim");

    let Err(error) = serde_json::from_value::<Report>(value) else {
        panic!("表外 dim 串必须在反序列化期失败");
    };
    assert!(
        error.to_string().contains("unknown dim"),
        "失败原因须指出未知 dim 串，实际：{error}"
    );
}

/// 汇总体是纯构造：本模块没有 `acceptance(...)` 转发函数。
///
/// 判据的运行时半边：`Report` 只能由字段字面量产生（本文件每处造数都是字面量）；
/// 判据的静态半边是 `rg -n 'pub fn acceptance' rewrite/crates/novel/src/` 命中 0，
/// 由集成阶段执行（本测试进程内无 grep）。
#[test]
fn report_is_built_by_literal_only() {
    let built = Report {
        gates: Vec::new(),
        constory: constory_report(),
        reconcile: reconcile_report(),
        prose: Signals::default(),
        drift: Vec::new(),
    };
    assert!(built.gates.is_empty());
    assert_eq!(built.constory.n_errors, 0);
    assert_eq!(built.reconcile.n_candidates, 0);
    assert!(built.prose.burstiness_cv.is_none(), "不可判是 None");
    assert!(built.drift.is_empty());
}
