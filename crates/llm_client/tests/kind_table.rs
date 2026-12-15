//! 位点闭集完整性校验：`[[kinds]]` 漏配任一 `Model` 变体 ⇒ 启动期
//! `Err(Error::IncompleteKindTable { missing })`（§11.2.2 / 总纲 §12.6 的 `kind_table` 行）。

use kernel_schema::consts::Model;
use llm_client::client::check_kind_table;
use llm_client::error::Error;
use support::assert_matches;

/// 登记表齐全 ⇒ 通过。
#[test]
fn complete_kind_table_is_accepted() {
    assert!(check_kind_table(Model::ALL).is_ok());
}

/// 漏配一位点 ⇒ 报出缺项（缺项按 `Model::ALL` 的序）。
#[test]
fn missing_kind_is_reported() {
    let configured: Vec<Model> = Model::ALL
        .iter()
        .copied()
        .filter(|kind| *kind != Model::JudgeClassify)
        .collect();
    let result = check_kind_table(&configured);
    assert_matches!(
        result,
        Err(Error::IncompleteKindTable { missing }) if missing == vec![Model::JudgeClassify]
    );
}

/// 漏配多位点 ⇒ 缺项齐全报出。
#[test]
fn several_missing_kinds_are_all_reported() {
    let configured: Vec<Model> = Model::ALL
        .iter()
        .copied()
        .filter(|kind| *kind != Model::JudgeClassify && *kind != Model::CombatNarrate)
        .collect();
    let result = check_kind_table(&configured);
    assert_matches!(
        result,
        Err(Error::IncompleteKindTable { missing })
            if missing == vec![Model::JudgeClassify, Model::CombatNarrate]
    );
}

/// 空登记 ⇒ 全部位点都算漏配。
#[test]
fn empty_table_reports_every_kind() {
    let result = check_kind_table(&[]);
    assert_matches!(
        result,
        Err(Error::IncompleteKindTable { missing }) if missing.len() == Model::ALL.len()
    );
}
