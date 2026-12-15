//! 剧情模板树测试：`validate_transition` 的确定性、`validate_chain` 的合法 / 违例两面、
//! `suggest_next` 无候选返回 `None`，以及错误面单一（每个模块内至多一个 `pub enum Error`，
//! 且本模块零个）。
#![expect(clippy::unwrap_used, reason = "测试")]

use novel::plot_chain::{
    accumulation_of, connector_brief, find_template, junction_assertions, psycho_requirements,
    suggest_next, validate_chain, validate_transition,
};
use serde_json::json;

/// 四段模板：平→谜面→危机→真相→平 的可用链路。
fn templates() -> Vec<serde_json::Value> {
    vec![
        json!({"signature": "启程", "shape": "上升", "entry_state": "平",
               "exit_state": "谜面", "tension_exit": 2, "n": 3}),
        json!({"signature": "对峙", "shape": "下降", "entry_state": "谜面",
               "exit_state": "危机", "tension_exit": 4, "n": 9}),
        json!({"signature": "揭示", "shape": "转折", "entry_state": "真相",
               "exit_state": "平", "tension_exit": 3, "n": 5}),
        json!({"signature": "余波", "shape": "收束", "entry_state": "平",
               "exit_state": "平", "tension_exit": 1, "n": 2}),
    ]
}

/// `validate_transition` 是纯函数：同一对 (prev, nxt) 两次调用返回值逐字相等。
#[test]
fn validate_transition_is_deterministic() {
    let tpls = templates();
    for prev in &tpls {
        for nxt in &tpls {
            let first = validate_transition(prev, nxt);
            assert_eq!(first, validate_transition(prev, nxt));
        }
    }
    // 至少有一条合法对与一条违例对，证明上面的循环覆盖到两种结论。
    assert!(validate_transition(&tpls[0], &tpls[1]).is_empty());
    assert!(!validate_transition(&tpls[0], &tpls[3]).is_empty());
}

/// `validate_chain` 对合法链返回「无违例」。
#[test]
fn validate_chain_accepts_legal_chain() {
    let tpls = templates();
    let keys = vec![
        String::from("启程"),
        String::from("对峙"),
        String::from("揭示"),
        String::from("余波"),
    ];
    let report = validate_chain(&keys, Some(tpls.as_slice()));
    assert_eq!(report["valid"], json!(true), "报告: {report}");
    assert_eq!(report["violations"], json!([]));
    assert_eq!(report["chain"].as_array().map(Vec::len), Some(4));
    assert_eq!(report["junctions"].as_array().map(Vec::len), Some(3));
    assert_eq!(
        report["chain"][1]["signature"],
        json!("对峙"),
        "链行按模板序逐段列出"
    );
}

/// `validate_chain` 对含枢纽违例的链返回违例列表且违例非空。
///
/// 违例两面：同签名重复且不可插入；危机后接危机而无收束。
#[test]
fn validate_chain_reports_junction_violations() {
    let tpls = templates();
    let repeated = vec![String::from("揭示"), String::from("揭示")];
    let report = validate_chain(&repeated, Some(tpls.as_slice()));
    assert_eq!(report["valid"], json!(false));
    let violations = report["violations"].as_array().unwrap();
    assert!(!violations.is_empty());
    assert!(
        violations.iter().any(|item| item
            .as_str()
            .is_some_and(|text| text.contains("同签名重复"))),
        "报告: {report}"
    );

    let mut doubled = templates();
    doubled.push(
        json!({"signature": "再爆", "entry_state": "危机", "exit_state": "危机",
                        "tension_exit": 4, "n": 1}),
    );
    let peak_pair = vec![String::from("对峙"), String::from("再爆")];
    let report = validate_chain(&peak_pair, Some(doubled.as_slice()));
    assert_eq!(report["valid"], json!(false));
    assert!(
        report["violations"]
            .as_array()
            .is_some_and(|items| items.iter().any(|item| item
                .as_str()
                .is_some_and(|text| text.contains("张力连续爆")))),
        "报告: {report}"
    );
}

/// `suggest_next` 在无候选时返回 `None` 而非 panic；有候选时给支撑数最高者。
#[test]
fn suggest_next_without_candidates_is_none() {
    let tpls = templates();
    assert_eq!(suggest_next("不存在的签名", Some(tpls.as_slice())), None);
    let isolated = vec![json!({"signature": "独段", "entry_state": "平", "exit_state": "平"})];
    assert_eq!(suggest_next("独段", Some(isolated.as_slice())), None);
    assert_eq!(
        suggest_next("启程", Some(tpls.as_slice())).as_deref(),
        Some("对峙")
    );
}

/// `find_template` 按签名或形状命中，未命中返回 `None`。
#[test]
fn find_template_by_signature_or_shape() {
    let tpls = templates();
    assert_eq!(
        find_template("下降", Some(tpls.as_slice())).unwrap()["signature"],
        json!("对峙")
    );
    assert!(find_template("无此段", Some(tpls.as_slice())).is_none());
}

/// 蓄积 / 心理需求 / 枢纽断言的值面：张力档单一映射、危机段要求低层防御、桥接处带简报。
#[test]
fn psycho_faces_are_derived_from_template_fields() {
    let tpls = templates();
    assert!((accumulation_of(&tpls[1]) - 1.0).abs() < f64::EPSILON);
    let need = psycho_requirements(&tpls[1]);
    assert_eq!(need["discharge"], json!(true));
    assert_eq!(need["defense_max"], json!(2.0));
    assert_eq!(need["accumulation_min"], json!(1.0));

    let junctions = junction_assertions(&[tpls[1].clone(), tpls[2].clone()]);
    assert_eq!(junctions.len(), 1);
    assert_eq!(junctions[0]["at"], json!(1));
    assert_eq!(junctions[0]["bridge"], json!(true));
    assert_eq!(junctions[0]["carry_in"]["exit_state"], json!("危机"));

    let brief = connector_brief(&tpls[1], &tpls[2]);
    assert_eq!(brief["from"]["tension"], json!(4));
    assert_eq!(brief["to"]["state"], json!("真相"));
    assert_eq!(brief["constraints"].as_array().map(Vec::len), Some(3));
}

/// 错误面单一：每个模块文件内至多一个 `pub enum Error`，且 `plot_chain.rs` 自身零个。
///
/// 判据来源：`novel.md:254` 的 `rg 'pub enum Error'` 与契约表（`01-契约与错误面.md:193-199`）
/// 的六个模块级错误枚举相互冲突，`_plan/group-3-notes.txt` 第 13 条按契约表裁决为「同一模块内
/// 不得出现第二个同名 pub 类型」，故此处按「每文件至多一处 + `plot_chain.rs` 零处」判定。
/// 本用例扫描 `src/` 目录的文本（不联网、不写盘）。
#[test]
fn single_public_error_enum_per_module() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut hits: Vec<(String, usize)> = Vec::new();
    let entries = std::fs::read_dir(&src).unwrap();
    for entry in entries {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        let count = text.matches("pub enum Error").count();
        if count > 0 {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default()
                .to_owned();
            hits.push((name, count));
        }
    }
    for (name, count) in &hits {
        assert_eq!(*count, 1, "{name} 内出现了 {count} 处 `pub enum Error`");
        assert_ne!(
            name.as_str(),
            "plot_chain.rs",
            "plot_chain 不得另立错误枚举"
        );
    }
    assert!(
        hits.iter().any(|(name, _)| name == "template_runtime.rs"),
        "`template_runtime.rs` 必须是错误面的定义处之一，实际命中: {hits:?}"
    );
}
