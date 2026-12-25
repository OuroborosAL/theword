//! 出境闸：缺字段一律在返回前被拒；41 个 `Model` 各喂一次缺字段载荷。

use kernel::schema::chat_json::{Error, Fields, assert_atoms};
use kernel::schema::consts::{Domain, Model};
use support::assert_matches;

#[test]
fn missing_fields_are_rejected() {
    let present = ["s", "p"];
    let missing = ["o"];
    let fields = Fields {
        present: &present,
        missing: &missing,
    };
    assert_matches!(
        assert_atoms(&fields, Model::JudgeClassify, Domain::Decon),
        Err(Error::FailedWithoutNotes)
    );
}

#[test]
fn complete_fields_pass_the_gate() {
    let present = ["s", "p", "o"];
    let missing: [&str; 0] = [];
    let fields = Fields {
        present: &present,
        missing: &missing,
    };
    assert!(assert_atoms(&fields, Model::JudgeClassify, Domain::Storygen).is_ok());
}

#[test]
fn all_forty_one_llm_kinds_are_rejected_when_a_field_is_missing() {
    assert_eq!(Model::ALL.len(), 41);

    let present = ["s"];
    let missing = ["p"];
    let fields = Fields {
        present: &present,
        missing: &missing,
    };

    for kind in Model::ALL {
        assert_matches!(
            assert_atoms(&fields, *kind, Domain::Decon),
            Err(Error::FailedWithoutNotes)
        );
        assert_matches!(
            assert_atoms(&fields, *kind, Domain::Storygen),
            Err(Error::FailedWithoutNotes)
        );
    }
}

#[test]
fn all_forty_one_llm_kinds_pass_when_no_field_is_missing() {
    // 41 个位点各走一次完整载荷：闸只拒「缺字段」，不按位点误伤完整载荷。
    assert_eq!(Model::ALL.len(), 41);

    let present = ["s", "p", "o"];
    let missing: [&str; 0] = [];
    let fields = Fields {
        present: &present,
        missing: &missing,
    };

    for kind in Model::ALL {
        assert!(assert_atoms(&fields, *kind, Domain::Decon).is_ok());
        assert!(assert_atoms(&fields, *kind, Domain::Storygen).is_ok());
    }
}
