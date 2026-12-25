//! 世界域降级账本用例：六个世界域 kind 各落一笔 + 降级三出口各一笔 + 账尾有界。
//!
//! 被测账本是 L1 `kernel::schema::port::Ledger` 本体（owned 结构体由调用方持有），经
//! `world::mech::degrade::Ledger` 的再导出取用——两者是**同一个类型**（本文件有一条用例
//! 钉住这一点）。全程纯内存：不联网、不写盘。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Exit, Kind, LEDGER_TAIL_CAP, Ledger, Loud, Note, Ns, Sink};
use support::assert_matches;
use world::mech::Error;
use world::mech::degrade::Ledger as WorldLedger;

/// 测试夹具用的小明细上限（夹具另起具名常量，不借 `LEDGER_TAIL_CAP`）。
const SMALL_CAP: usize = 4;

/// 推理端口上下文（`Note` 的载荷面；本域不发推理请求，ctx 只是账上标签位）。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// 账本里某命名空间 + 某 kind 的计数。
fn count(ledger: &Ledger, ns: &'static str, kind: Kind) -> u64 {
    let key = (ns, kind);
    ledger.counts().get(&key).copied().unwrap_or(0)
}

/// 落一笔降级后的账本读数：该 kind 在 `degrade` 命名空间的计数与明细条数。
fn after_degrade(kind: Kind, note: &str) -> (u64, usize) {
    let mut ledger = Ledger::new();
    Sink::degrade(&mut ledger, kind, ctx(), note);
    let hits = count(&ledger, Ns::Degrade.as_str(), kind);
    (hits, ledger.tail().count())
}

// —— 世界域六值：每个 kind 一条用例 ——
//
// 落盘串字面取 L1 `kernel::schema::port::Kind` 闭集表（`01-契约与错误面.md:265` 的世界域
// 六值；串名单源在 L1）。参照实现 `worldsim/*.py` 的 kind 名是「件.标签」形
// （`judge.vote_failed` 等），Rust 侧归一为下划线形的闭集串名，故此处断言的是 L1 单源的
// 字面。

#[test]
fn world_kind_llm_cache_corrupt_line_lands_once() {
    let (hits, rows) = after_degrade(Kind::LlmCacheCorruptLine, "缓存坏行");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(Kind::LlmCacheCorruptLine.as_str(), "llm_cache_corrupt_line");
}

#[test]
fn world_kind_atomic_write_tmp_left_lands_once() {
    let (hits, rows) = after_degrade(Kind::AtomicWriteTmpLeft, "残 tmp");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(Kind::AtomicWriteTmpLeft.as_str(), "atomic_write_tmp_left");
}

#[test]
fn world_kind_judge_vote_failed_lands_once() {
    let (hits, rows) = after_degrade(Kind::JudgeVoteFailed, "票数不足");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(Kind::JudgeVoteFailed.as_str(), "judge_vote_failed");
}

#[test]
fn world_kind_worldview_af_reject_lands_once() {
    let (hits, rows) = after_degrade(Kind::WorldviewAfReject, "af_world 拒收");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(Kind::WorldviewAfReject.as_str(), "worldview_af_reject");
}

#[test]
fn world_kind_worldview_af_world_producer_missing_lands_once() {
    let (hits, rows) = after_degrade(Kind::WorldviewAfWorldProducerMissing, "af_world 生产面缺");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(
        Kind::WorldviewAfWorldProducerMissing.as_str(),
        "worldview_af_world_producer_missing"
    );
}

#[test]
fn world_kind_store_corrupt_row_lands_once() {
    let (hits, rows) = after_degrade(Kind::StoreCorruptRow, "流件坏行");
    assert_eq!(hits, 1);
    assert_eq!(rows, 1);
    assert_eq!(Kind::StoreCorruptRow.as_str(), "store_corrupt_row");
}

/// 编译期闭集判据：`Kind` 加变体时本处编译报错（`match` 必须穷尽）。
///
/// 分域表逐字取 `01-契约与错误面.md:265` 起的世界 / 解构 / 传输 / 叙事 / 画面五组。
fn domain(kind: Kind) -> &'static str {
    match kind {
        Kind::LlmCacheCorruptLine
        | Kind::AtomicWriteTmpLeft
        | Kind::JudgeVoteFailed
        | Kind::WorldviewAfReject
        | Kind::WorldviewAfWorldProducerMissing
        | Kind::StoreCorruptRow => "world",
        Kind::JsonCallError
        | Kind::SchemaCapHit
        | Kind::CapHitNeedsRescan
        | Kind::JsonProducedEstimated
        | Kind::JsonRetryDoubled => "decon",
        Kind::LlmTimeout | Kind::LlmUnauthorized | Kind::LlmUnknownModel => "transport",
        Kind::NarratorBudgetDropped
        | Kind::DirectorNoEvents
        | Kind::NarratorChannelAbsent
        | Kind::MaterialPackPsycheUnavailable
        | Kind::MaterialPackTailTruncated
        | Kind::AdapterBadJson
        | Kind::AdapterMissingKey
        | Kind::AdapterUnknownKey
        | Kind::AdapterKindOutOfSet
        | Kind::CycleTicketReused
        | Kind::CycleOutputRestamped => "narrative",
        Kind::FrameMissing | Kind::FrameDigestMismatch => "frame",
    }
}

#[test]
fn kind_closed_set_has_twenty_seven_variants_in_five_domains() {
    assert_eq!(Kind::ALL.len(), 27);

    let mut per_domain: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
    for kind in Kind::ALL {
        *per_domain.entry(domain(*kind)).or_insert(0) += 1;
    }
    assert_eq!(per_domain.get("world").copied().unwrap(), 6);
    assert_eq!(per_domain.get("decon").copied().unwrap(), 5);
    assert_eq!(per_domain.get("transport").copied().unwrap(), 3);
    assert_eq!(per_domain.get("narrative").copied().unwrap(), 11);
    assert_eq!(per_domain.get("frame").copied().unwrap(), 2);
}

// —— 降级三出口：Exit::{Drop, Degrade, Fail} 各一条落账用例 ——

#[test]
fn exit_drop_lands_in_drop_namespace() {
    let mut ledger = Ledger::new();
    let note = Note {
        kind: Kind::JudgeVoteFailed,
        ctx: ctx(),
        note: "票数不足",
    };
    // 丢弃态：不产出条目，只落账（drop 命名空间）。
    let outcome = Exit::Drop(note).apply(&mut ledger);
    assert_matches!(outcome, Ok(()));
    assert_eq!(count(&ledger, Ns::Drop.as_str(), Kind::JudgeVoteFailed), 1);
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::JudgeVoteFailed),
        0
    );
    assert_eq!(ledger.tail().count(), 1);
}

#[test]
fn exit_degrade_lands_in_degrade_namespace() {
    let mut ledger = Ledger::new();
    let note = Note {
        kind: Kind::JudgeVoteFailed,
        ctx: ctx(),
        note: "票数不足",
    };
    // 降级态：产出降级后的正常值，只落账（degrade 命名空间）。
    let outcome = Exit::Degrade(note).apply(&mut ledger);
    assert_matches!(outcome, Ok(()));
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::JudgeVoteFailed),
        1
    );
    assert_eq!(count(&ledger, Ns::Drop.as_str(), Kind::JudgeVoteFailed), 0);
    assert_eq!(ledger.tail().count(), 1);
}

#[test]
fn exit_fail_lands_and_returns_loud() {
    let mut ledger = Ledger::new();
    let note = Note {
        kind: Kind::JudgeVoteFailed,
        ctx: ctx(),
        note: "票数不足",
    };
    // 硬失败态：先记账，再以 `Err(Loud)` 收尾（不 panic）。
    let outcome = Exit::Fail(note).apply(&mut ledger);
    assert_matches!(
        outcome,
        Err(Loud {
            kind: Kind::JudgeVoteFailed,
            ..
        })
    );
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::JudgeVoteFailed),
        1
    );
    assert_eq!(ledger.tail().count(), 1);
}

/// 硬失败出口：返回错误值，不 panic（`01-契约与错误面.md:289`）。
#[test]
fn sink_fail_returns_loud_without_panic() {
    let mut ledger = Ledger::new();
    let loud: Loud = Sink::fail(&mut ledger, Kind::JudgeVoteFailed, ctx(), "票数不足");
    assert_eq!(loud.kind, Kind::JudgeVoteFailed);
    assert_eq!(loud.note, "票数不足");
    // 先账后炸：硬失败也先记一笔。
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::JudgeVoteFailed),
        1
    );
    assert_eq!(ledger.tail().count(), 1);
}

/// 账尾有界：明细是有界队列，超出上限后只保留最新的若干条。
#[test]
fn ledger_tail_is_bounded_by_cap() {
    let mut ledger = Ledger::with_cap(SMALL_CAP);
    for i in 0..(SMALL_CAP + 3) {
        Sink::degrade(
            &mut ledger,
            Kind::StoreCorruptRow,
            ctx(),
            &format!("坏行 {i}"),
        );
    }
    // 尾部条数不增：恰好停在上限。
    assert_eq!(ledger.tail().count(), SMALL_CAP);
    // 计数照记（明细有界不吞计数）。
    let recorded = u64::try_from(SMALL_CAP + 3).expect("夹具上限可转 u64");
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::StoreCorruptRow),
        recorded
    );
    // 只保留最新的若干条（最早的被挤出）。
    let notes: Vec<String> = ledger.tail().map(|entry| entry.note.clone()).collect();
    assert_eq!(notes.first().map(String::as_str), Some("坏行 3"));
    assert_eq!(notes.last().map(String::as_str), Some("坏行 6"));
}

/// 缺省账本的上限是 `LEDGER_TAIL_CAP`：超过上限后尾部条数不增。
#[test]
fn default_ledger_tail_stops_at_ledger_tail_cap() {
    let mut ledger = Ledger::new();
    for _ in 0..(LEDGER_TAIL_CAP + 1) {
        Sink::degrade(&mut ledger, Kind::StoreCorruptRow, ctx(), "坏行");
    }
    assert_eq!(ledger.tail().count(), LEDGER_TAIL_CAP);
    let recorded = u64::try_from(LEDGER_TAIL_CAP + 1).expect("上限可转 u64");
    assert_eq!(
        count(&ledger, Ns::Degrade.as_str(), Kind::StoreCorruptRow),
        recorded
    );
}

/// `world::mech::degrade::Ledger` 是 L1 账本的**同一个类型**（再导出，不是第二份实现）。
#[test]
fn degrade_reexport_is_the_l1_ledger_type() {
    fn same_type<T>(_: &T, _: &T) {}

    let local = WorldLedger::new();
    let upstream = Ledger::new();
    same_type(&local, &upstream);
}

/// crate 级错误根实现 `kernel::schema::port::Error`（`01-契约与错误面.md:154` 的
/// `world_mech` 行；trait 定义在 L1，本 crate 只实现）。
///
/// 编译期判据：漏了 `impl` 编译不过。
#[test]
fn crate_level_error_root_is_project_error() {
    fn assert_project_error<E: kernel::schema::port::Error>() {}

    assert_project_error::<Error>();
}
