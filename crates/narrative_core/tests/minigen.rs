//! 最小生成样例夹具：11 键闭合的事件行 + `Fake` 三出口。
//!
//! 全程零网络：`Fake` 是纯内存夹具，不发 HTTP、不读环境变量、不读文件（除本用例末尾
//! 那条「`src/` 全树扫 `mock_world`」的落盘扫描断言外）。

#![expect(clippy::expect_used, reason = "测试")]

use std::future::Future;
use std::task::{Context, Poll, Waker};

use kernel_schema::chat_json::State;
use kernel_schema::consts::{Domain, Model};
use kernel_schema::model::{Event, When};
use kernel_schema::port::{Ctx, Port, Request};
use narrative_core::minigen_example::{Fake, sample_event_row};
use support::assert_matches;

/// 最小执行器：把端口的 future 跑到就绪（不引第三方运行时；工作区依赖纪律）。
fn block_on<F: Future>(future: F) -> F::Output {
    // 空唤醒器取标准库 `Waker::noop()`（`RUST-FEATURES.md` 铁律 1：能用新特性就不写旧写法）；
    // 夹具端口的 future 不依赖唤醒（立刻就绪）。
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// 夹具请求：字段面照 `kernel_schema::port::Request` 的八字段。
fn request() -> Request {
    Request {
        model: String::from("fake-model"),
        kind: Model::NarratorChapter,
        system: String::from("system"),
        user: String::from("user"),
        schema_json: None,
        temperature: 0.0,
        max_new: 64,
        timeout: None,
    }
}

/// 夹具上下文：类别 / 域 / 运行目录三项。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// 11 键闭合：键集恰 11 项，且与 `Event` 的 11 键逐键相等。
#[test]
fn event_row_has_exactly_eleven_keys() {
    let row = sample_event_row();
    let object = row.as_object().expect("事件行是对象");
    assert_eq!(object.len(), 11);

    let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        vec![
            "cause_eid",
            "death",
            "dependencies",
            "eid",
            "is_major",
            "kind",
            "successors",
            "text",
            "when",
            "where",
            "who",
        ]
    );

    // 逐键相等：同一份取值的 `Event` 的落盘投影必须与事件行完全一致。
    let event = Event {
        eid: 1,
        kind: String::from("act"),
        who: vec![String::from("甲")],
        when: When {
            turn: 1,
            hour: Some(9.5),
            tick: 0,
            day: None,
        },
        r#where: String::from("庭"),
        text: String::from("甲在庭中陈述。"),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    };
    let expected = serde_json::to_value(&event).expect("事件行可序列化");
    assert_eq!(row, expected);
}

/// `Fake` 三出口：结构化恒 `Ok` 态且载荷是那 11 键行；文本取该行 `text`；选择恒无命中。
#[test]
fn fake_port_serves_the_event_row() {
    let row = sample_event_row();
    let fake = Fake::new(row.clone());
    let req = request();
    let ctx = ctx();

    let reply = block_on(fake.chat_json(&req, &ctx)).expect("结构化出口恒成功");
    assert_matches!(reply.state(), State::Ok);
    let raw = reply.obj().expect("Ok 态带载荷");
    let payload: serde_json::Value = serde_json::from_str(raw.get()).expect("载荷是合法 JSON");
    assert_eq!(payload, row);

    let text = block_on(fake.chat_text(&req, &ctx)).expect("文本出口恒成功");
    assert_eq!(text, String::from("甲在庭中陈述。"));

    let pick = block_on(fake.chat_select(&req, &ctx)).expect("选择出口恒成功");
    assert_matches!(pick, None);
}

/// `src/` 全树不得出现 `mock_world`：mock 世界只落在 `tests/support/mock_world.rs`。
#[test]
fn src_tree_has_no_mock_world() {
    let mut hits: Vec<String> = Vec::new();
    collect_hits(std::path::Path::new("src"), &mut hits);
    assert!(hits.is_empty(), "src/ 命中 mock_world：{hits:?}");
}

/// 递归收集 `src/` 下命中 `mock_world` 的文件路径。
fn collect_hits(dir: &std::path::Path, hits: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_hits(&path, hits);
            continue;
        }
        if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&path) else {
            continue;
        };
        if content.contains("mock_world") {
            hits.push(path.display().to_string());
        }
    }
}
