//! 位点归属分区表的完备性判据：各片互不相交、并集恰为 `Model::ALL`。
//!
//! 这张表是「一位点一套提示词与回包契约」的**全局不变式**的载体：
//! 同一位点只有一个归属 ⇒ 不可能两个 crate 同时为同一位点写互斥契约。
//! **新增 `Model` 变体必须同时归类**，否则本文件判红（跨 crate 版「漏登记即失败」）。

use std::collections::BTreeSet;

use kernel::schema::consts::{
    Model, OWNED_BY_AGENT, OWNED_BY_APP, OWNED_BY_CORE, OWNED_BY_NONE, OWNED_BY_NOVEL,
    OWNED_BY_SIM, OWNED_BY_WORLD_MECH,
};

/// 分区表全集。
const ALL_SLICES: [(&str, &[Model]); 7] = [
    ("OWNED_BY_CORE", OWNED_BY_CORE),
    ("OWNED_BY_AGENT", OWNED_BY_AGENT),
    ("OWNED_BY_SIM", OWNED_BY_SIM),
    ("OWNED_BY_NOVEL", OWNED_BY_NOVEL),
    ("OWNED_BY_WORLD_MECH", OWNED_BY_WORLD_MECH),
    ("OWNED_BY_APP", OWNED_BY_APP),
    ("OWNED_BY_NONE", OWNED_BY_NONE),
];

#[test]
fn model_closed_set_has_forty_two_variants() {
    assert_eq!(Model::ALL.len(), 42);
    // 位点表与闭集同源展开：逐行 `as_str()` 相等。
    for (kind, wire) in Model::ALL.iter().zip(Model::WIRE) {
        assert_eq!(kind.as_str(), *wire);
    }
}

#[test]
fn slices_are_pairwise_disjoint() {
    for (i, (name_a, slice_a)) in ALL_SLICES.iter().enumerate() {
        for (name_b, slice_b) in ALL_SLICES.iter().skip(i + 1) {
            let set_a: BTreeSet<Model> = slice_a.iter().copied().collect();
            let set_b: BTreeSet<Model> = slice_b.iter().copied().collect();
            let overlap: Vec<Model> = set_a.intersection(&set_b).copied().collect();
            assert!(
                overlap.is_empty(),
                "{name_a} 与 {name_b} 交了位点：{overlap:?}"
            );
        }
    }
}

#[test]
fn slices_cover_model_all_exactly() {
    let mut union: BTreeSet<Model> = BTreeSet::new();
    for (_, slice) in ALL_SLICES {
        for kind in slice {
            assert!(union.insert(*kind), "位点重复归类：{kind:?}");
        }
    }
    let all: BTreeSet<Model> = Model::ALL.iter().copied().collect();
    assert_eq!(union, all, "位点归属分区表的并集与 `Model::ALL` 不等");
}

#[test]
fn every_variant_has_exactly_one_owner() {
    // 上两条合起来给出「每个位点恰属一片」；本条把归属逐位点摊平，便于失败时定位到具体片。
    let mut owners: Vec<(Model, &'static str)> = Vec::new();
    for (name, slice) in ALL_SLICES {
        for kind in slice {
            owners.push((*kind, name));
        }
    }
    assert_eq!(owners.len(), Model::ALL.len());
    let mut seen: BTreeSet<Model> = BTreeSet::new();
    for (kind, name) in owners {
        assert!(seen.insert(kind), "{kind:?} 被归类两次（其一在 {name}）");
    }
}

#[test]
fn new_variants_are_registered() {
    // 新增位点各恰属一片（回归护栏：新增位点忘了归类 ⇒ 这里判红）。
    assert!(OWNED_BY_CORE.contains(&Model::TriggerShape));
    assert!(OWNED_BY_CORE.contains(&Model::QuoteSpeaker));
    // 第三轮拆位点：同一任务串曾挂两个位点，现已各归其片。
    assert!(OWNED_BY_CORE.contains(&Model::PolishChunk));
    assert!(OWNED_BY_SIM.contains(&Model::BaselineDerive));
    assert!(OWNED_BY_AGENT.contains(&Model::PersonaPatch));
    assert!(OWNED_BY_NOVEL.contains(&Model::ReviewLink));
    assert!(OWNED_BY_NOVEL.contains(&Model::ReviewRelation));
    assert!(OWNED_BY_NOVEL.contains(&Model::ReviewDefense));
    // 无 LLM 调用方的两个位点归 NONE。
    assert!(OWNED_BY_NONE.contains(&Model::KnowledgeCompress));
    assert!(OWNED_BY_NONE.contains(&Model::LacanPrimaryImage));
    assert!(OWNED_BY_APP.contains(&Model::PlannerPropose));
}
