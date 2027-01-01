//! `Exit` 三态与账本出口的映射判据。

use kernel::schema::consts::{Domain, Model};
use kernel::schema::port::{Ctx, Exit, Kind, Loud, Note, Sink};
use support::assert_matches;

/// 记账出口的记录器：只记被调了哪个方法，不做真记账。
struct Recorder {
    calls: Vec<&'static str>,
}

impl Sink for Recorder {
    fn degrade(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.calls.push("degrade");
    }

    fn drop_item(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {
        self.calls.push("drop_item");
    }

    fn tick(&mut self, _kind: Kind, _n: u64) {
        self.calls.push("tick");
    }

    fn fail(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) -> Loud {
        self.calls.push("fail");
        Loud {
            kind: Kind::LlmTimeout,
            note: "硬失败".to_string(),
        }
    }
}

/// 三变体共用的载荷。
fn note() -> Note<'static> {
    Note {
        kind: Kind::LlmTimeout,
        ctx: Ctx {
            kind: Model::JudgeClassify,
            domain: Domain::Decon,
            run_dir: None,
        },
        note: "超时",
    }
}

#[test]
fn exit_drop_maps_to_drop_item() {
    let mut sink = Recorder { calls: Vec::new() };
    let out = Exit::Drop(note()).apply(&mut sink);
    assert!(out.is_ok());
    assert_eq!(sink.calls, vec!["drop_item"]);
}

#[test]
fn exit_degrade_maps_to_degrade() {
    let mut sink = Recorder { calls: Vec::new() };
    let out = Exit::Degrade(note()).apply(&mut sink);
    assert!(out.is_ok());
    assert_eq!(sink.calls, vec!["degrade"]);
}

#[test]
fn exit_fail_maps_to_fail_and_ends_as_err() {
    let mut sink = Recorder { calls: Vec::new() };
    let out = Exit::Fail(note()).apply(&mut sink);
    assert_eq!(sink.calls, vec!["fail"]);
    // 硬失败的最终形态是 `Err`，不是 `panic!`。
    assert_matches!(
        out,
        Err(Loud {
            kind: Kind::LlmTimeout,
            ..
        })
    );
}
