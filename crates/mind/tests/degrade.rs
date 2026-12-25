//! `degrade` 的两条出口用例（纯内存账本、零 HTTP、零 reqwest）。
//!
//! 账本用测试内的记录型 `Sink`（不引 `world_mech`、不引 `kernel::schema::port::Ledger` 之外
//! 的实现细节）：`degrade` 与 `fail` 各记一行，`fail` 返回 `Loud { kind, note }`。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::PathBuf;

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use mind::adapter::degrade::{degrade_with, strict};
use support::assert_matches;

/// 一行账本明细：三键在测试侧保持一致的可比较形态。
#[derive(Debug, PartialEq, Eq)]
struct Line {
    /// 命名空间（`degrade` / `fail`）。
    ns: &'static str,
    /// 降级 kind。
    kind: Kind,
    /// 上下文三元组（运行目录转成 owned，便于比较）。
    ctx: (Model, Domain, Option<PathBuf>),
    /// 备注文本。
    note: String,
}

/// 记录型账本：唯一职责是把每次落账的三键原样存下来。
#[derive(Debug, Default)]
struct Fake {
    lines: Vec<Line>,
}

impl Fake {
    /// 把三键装成一行（`degrade` 与 `fail` 共用同一条装配路径，保证两侧可逐字比较）。
    fn push(&mut self, ns: &'static str, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.lines.push(Line {
            ns,
            kind,
            ctx: (
                ctx.kind,
                ctx.domain,
                ctx.run_dir.map(|dir| dir.to_path_buf()),
            ),
            note: note.to_string(),
        });
    }
}

impl Sink for Fake {
    fn degrade(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.push("degrade", kind, ctx, note);
    }

    fn drop_item(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) {
        self.push("drop", kind, ctx, note);
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {}

    fn fail(&mut self, kind: Kind, ctx: Ctx<'_>, note: &str) -> Loud {
        self.push("fail", kind, ctx, note);
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 一次调用的固定三键（ctx 带运行目录，覆盖 ctx 三元组的最大形态）。
fn ctx(run_dir: &std::path::Path) -> Ctx<'_> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: Some(run_dir),
    }
}

#[test]
fn 非严格出口返回_ok_且三键逐字落账() {
    let mut sink = Fake::default();
    let dir = PathBuf::from("runs/one");
    let note = "导演无事件：按空窗成文";

    let out = degrade_with(&mut sink, Kind::DirectorNoEvents, ctx(&dir), note);

    assert_matches!(out, Ok(()));
    assert_eq!(sink.lines.len(), 1);
    let line = &sink.lines[0];
    assert_eq!(line.ns, "degrade");
    assert_eq!(line.kind, Kind::DirectorNoEvents);
    assert_eq!(
        line.ctx,
        (Model::NarratorChapter, Domain::Storygen, Some(dir.clone()))
    );
    assert_eq!(line.note, note);
}

#[test]
fn 严格出口返回_err_loud_且三键逐字落账() {
    let mut sink = Fake::default();
    let dir = PathBuf::from("runs/two");
    let note = "素材包坏行：行 7";

    let out = strict(&mut sink, Kind::AdapterBadJson, ctx(&dir), note);

    // 严格出口的最终形态是 `Err(Loud)`，不是 `panic!`。
    let err = out.unwrap_err();
    assert_eq!(err.kind, Kind::AdapterBadJson);
    assert_eq!(err.note, note);
    assert_eq!(err.to_string(), "adapter_bad_json: 素材包坏行：行 7");

    assert_eq!(sink.lines.len(), 1);
    let line = &sink.lines[0];
    assert_eq!(line.ns, "fail");
    assert_eq!(line.kind, Kind::AdapterBadJson);
    assert_eq!(
        line.ctx,
        (Model::NarratorChapter, Domain::Storygen, Some(dir))
    );
    assert_eq!(line.note, note);
}

#[test]
fn 两条出口写进明细的三键逐字相同() {
    let dir = PathBuf::from("runs/three");
    let note = "同一上下文";

    let mut lax = Fake::default();
    let mut tight = Fake::default();
    degrade_with(&mut lax, Kind::NarratorBudgetDropped, ctx(&dir), note).unwrap();
    let _ = strict(&mut tight, Kind::NarratorBudgetDropped, ctx(&dir), note);

    assert_eq!(lax.lines.len(), 1);
    assert_eq!(tight.lines.len(), 1);
    // 命名空间不同（degrade / fail），三键相同。
    assert_eq!(lax.lines[0].kind, tight.lines[0].kind);
    assert_eq!(lax.lines[0].ctx, tight.lines[0].ctx);
    assert_eq!(lax.lines[0].note, tight.lines[0].note);
}

#[test]
fn 一次调用只写注入的那一本账() {
    let dir = PathBuf::from("runs/four");
    let mut used = Fake::default();
    let idle = Fake::default();

    degrade_with(
        &mut used,
        Kind::CycleTicketReused,
        ctx(&dir),
        "一张票只用一次",
    )
    .unwrap();
    let _ = strict(
        &mut used,
        Kind::CycleOutputRestamped,
        ctx(&dir),
        "输出已重盖章",
    );

    assert_eq!(used.lines.len(), 2);
    assert!(idle.lines.is_empty(), "未注入的账本不该被写到");
}
