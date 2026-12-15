//! 叙事侧 LLM 门面的用例：**假端口驱动，全程零 HTTP**（不构造 `llm_client::Client`）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use kernel_schema::chat_json::{Reply, State};
use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ctx, Loud, Port, Request};
use narrative_core::llm::{
    Parts, Row, cache_key, chat_json, chat_json_audit, chat_select, chat_select_audit, chat_text,
    chat_text_audit,
};
use serde_json::json;
use support::assert_matches;

/// 假端口：按脚本返回 Reply / 文本 / 选择值，并记录受理的请求次数。
///
/// 三个出口共用一份脚本 ⇒ 同一脚本下三个出口彼此一致（真实 `Client` 的三个出口也
/// 由同一次 JSON 调用派生）。
#[derive(Debug)]
struct Fake {
    /// 已受理的请求数。
    calls: AtomicUsize,
    /// 脚本面。
    script: Mutex<Script>,
}

/// 假端口的脚本面。
#[derive(Clone, Debug)]
struct Script {
    /// 结构化出口的返回体。
    reply: Reply,
    /// 文本出口的返回体。
    text: String,
    /// 选择出口的返回体。
    select: Option<usize>,
}

impl Fake {
    /// 造一个假端口：三个出口按同一脚本作答。
    fn new(reply: Reply, text: &str, select: Option<usize>) -> Self {
        Fake {
            calls: AtomicUsize::new(0),
            script: Mutex::new(Script {
                reply,
                text: text.to_string(),
                select,
            }),
        }
    }

    /// 取脚本副本（锁在同步函数内取、在返回前释放 ⇒ 锁不跨 `await`）。
    fn script(&self) -> Script {
        let guard = match self.script.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        guard.clone()
    }

    /// 已受理的请求数。
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Port for Fake {
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.script().reply)
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.script().text)
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.script().select)
    }
}

/// 造一个成功态的 `Reply`：`attempts` / `salvaged` / `usage` 三项取可观测值。
fn reply_ok(text: &str) -> Reply {
    let value = json!({
        "state": "ok",
        "obj": { "eid": 7 },
        "attempts": 2,
        "salvaged": true,
        "text": text,
        "usage": { "prompt_tokens": 3, "completion_tokens": 4, "total_tokens": 7 },
        "notes": [],
        "produced": 4,
        "cap_hits": []
    });
    serde_json::from_value(value).unwrap()
}

/// 造一个失败态的 `Reply`（`obj` 恒 `None`，`notes` 非空）。
fn reply_failed() -> Reply {
    let value = json!({
        "state": "failed",
        "obj": null,
        "attempts": 1,
        "salvaged": false,
        "text": "",
        "usage": { "prompt_tokens": 1, "completion_tokens": 0, "total_tokens": 1 },
        "notes": [{ "parse": { "at": 3 } }],
        "produced": 0,
        "cap_hits": []
    });
    serde_json::from_value(value).unwrap()
}

/// 一条请求面。
fn request() -> Request {
    Request {
        model: String::from("fake-model"),
        kind: Model::NarratorChapter,
        system: String::from("sys"),
        user: String::from("usr"),
        schema_json: None,
        temperature: 0.2,
        max_new: 64,
        timeout: None,
    }
}

/// 一条推理上下文。
fn ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::NarratorChapter,
        domain: Domain::Storygen,
        run_dir: None,
    }
}

/// 审计行四字段与实际调用一致。
fn assert_row(row: &Row, kind: Model) {
    assert_eq!(row.kind, kind);
    assert_eq!(row.attempts, 2);
    assert!(row.salvaged);
    assert_eq!(row.usage.prompt_tokens, 3);
    assert_eq!(row.usage.completion_tokens, 4);
    assert_eq!(row.usage.total_tokens, 7);
}

#[tokio::test]
async fn three_exits_forward_to_the_injected_port() {
    let fake = Fake::new(reply_ok("柳娘在擦刀"), "柳娘在擦刀", Some(2));
    let req = request();
    let cx = ctx();

    let reply = chat_json(&fake, &req, &cx).await.unwrap();
    assert_eq!(reply.state(), State::Ok);
    assert_eq!(fake.calls(), 1);

    let text = chat_text(&fake, &req, &cx).await.unwrap();
    assert_eq!(text, "柳娘在擦刀");
    assert_eq!(fake.calls(), 2);

    let picked = chat_select(&fake, &req, &cx).await.unwrap();
    assert_eq!(picked, Some(2));
    assert_eq!(fake.calls(), 3);
}

#[tokio::test]
async fn select_without_hit_is_none_not_some_zero() {
    let fake = Fake::new(reply_ok("无命中"), "无命中", None);
    let req = request();
    let cx = ctx();

    assert_eq!(chat_select(&fake, &req, &cx).await.unwrap(), None::<usize>);

    let (picked, _row) = chat_select_audit(&fake, &req, &cx).await.unwrap();
    assert_eq!(picked, None);
}

#[tokio::test]
async fn audit_exits_produce_exactly_one_row_each() {
    let payload = "{\"choice\": 2}";
    let fake = Fake::new(reply_ok(payload), payload, Some(2));
    let req = request();
    let cx = ctx();

    let before = fake.calls();
    let (reply, row) = chat_json_audit(&fake, &req, &cx).await.unwrap();
    assert_eq!(fake.calls() - before, 1);
    assert_eq!(reply.state(), State::Ok);
    assert_row(&row, req.kind);

    let before = fake.calls();
    let (text, row) = chat_text_audit(&fake, &req, &cx).await.unwrap();
    assert_eq!(fake.calls() - before, 1);
    assert_eq!(text, payload);
    assert_row(&row, req.kind);

    let before = fake.calls();
    let (picked, row) = chat_select_audit(&fake, &req, &cx).await.unwrap();
    assert_eq!(fake.calls() - before, 1);
    assert_eq!(picked, Some(2));
    assert_row(&row, req.kind);
}

#[tokio::test]
async fn failed_reply_is_not_an_error_on_the_structured_exit() {
    let fake = Fake::new(reply_failed(), "", None);
    let req = request();
    let cx = ctx();

    let (reply, _row) = chat_json_audit(&fake, &req, &cx).await.unwrap();
    assert_eq!(reply.state(), State::Failed);

    let err = chat_text_audit(&fake, &req, &cx).await.unwrap_err();
    assert_matches!(err, Loud { .. });

    let err = chat_select_audit(&fake, &req, &cx).await.unwrap_err();
    assert_matches!(err, Loud { .. });
}

#[test]
fn cache_key_is_stable_and_sensitive_to_every_placeholder() {
    let parts = Parts {
        model: String::from("m"),
        kind: String::from("k"),
        system: String::from("s"),
        user: String::from("u"),
        schema_json: String::from("{}"),
        temperature: 0.7,
        max_new: 128,
    };
    let key = cache_key(&parts);
    // 同输入两次逐字节相等。
    assert_eq!(key, cache_key(&parts));

    let mut changed = parts.clone();
    changed.model = String::from("m2");
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.kind = String::from("k2");
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.system = String::from("s2");
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.user = String::from("u2");
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.schema_json = String::from("{\"t\":\"object\"}");
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.temperature = 0.8;
    assert_ne!(key, cache_key(&changed));

    let mut changed = parts.clone();
    changed.max_new = 129;
    assert_ne!(key, cache_key(&changed));
}
