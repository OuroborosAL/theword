//! 判定 / 推理端口的类型面判据。
//!
//! 本文件不发网络：fake 端口只用于编译期类型判据。

use std::any::TypeId;
use std::future::Future;
use std::time::Duration;

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ask, Ctx, Kind, Loud, Pending, Port, Query, Reply, Request};

/// 假推理端口：三出口都返回内存里的 `Err`，不触网。
struct Fake;

impl Port for Fake {
    async fn chat_json(
        &self,
        _req: &Request,
        _ctx: &Ctx<'_>,
    ) -> Result<kernel_schema::chat_json::Reply, Loud> {
        Err(fake_loud())
    }

    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Err(fake_loud())
    }

    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Err(fake_loud())
    }
}

impl Ask for Fake {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: "fake".to_string(),
            })
        })
    }
}

/// 假端口的统一失败值。
fn fake_loud() -> Loud {
    Loud {
        kind: Kind::LlmTimeout,
        note: "fake: 不触网".to_string(),
    }
}

/// 编译期判据：`Port::chat_json` 的返回 future 的 `Output` 必须恰是
/// `Result<kernel_schema::chat_json::Reply, kernel_schema::port::Loud>`。
///
/// 若 `port` 里把返回型写成裸 `Reply`（指向本模块的判定返回面），本函数编译不过。
fn assert_chat_json_output<F>(_fut: F)
where
    F: Future<Output = Result<kernel_schema::chat_json::Reply, Loud>>,
{
}

/// 编译期判据：`Ask::ask` 的返回 future 的 `Output` 必须恰是本模块的
/// `Result<kernel_schema::port::Reply, kernel_schema::port::Loud>`（与 `chat_json` 的
/// 九字段 `Reply` 不得混用）。
fn assert_ask_output<F>(_fut: F)
where
    F: Future<Output = Result<Reply, Loud>>,
{
}

/// 样例请求面（八字段）。
fn sample_request() -> Request {
    Request {
        model: "m".to_string(),
        kind: Model::JudgeClassify,
        system: "s".to_string(),
        user: "u".to_string(),
        schema_json: Some("{}".to_string()),
        temperature: 0.2,
        max_new: 64,
        timeout: Some(Duration::from_secs(5)),
    }
}

/// 样例上下文（三项）。
fn sample_ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::JudgeClassify,
        domain: Domain::Decon,
        run_dir: None,
    }
}

#[test]
fn request_has_exactly_eight_fields() {
    let req = sample_request();
    // 穷尽解构：字段面多一项或少一项都编译不过（`host` / `allow_hosts` / `path`
    // 若存在，本行即编译失败）。
    let Request {
        model,
        kind,
        system,
        user,
        schema_json,
        temperature,
        max_new,
        timeout,
    } = req;
    assert_eq!(model, "m");
    assert_eq!(kind, Model::JudgeClassify);
    assert_eq!(system, "s");
    assert_eq!(user, "u");
    // `schema_json` 的类型是 `Option<String>`。
    let schema: Option<String> = schema_json;
    assert_eq!(schema.as_deref(), Some("{}"));
    assert_eq!(temperature, 0.2);
    assert_eq!(max_new, 64);
    assert_eq!(timeout, Some(Duration::from_secs(5)));
}

#[test]
fn ctx_has_exactly_three_fields() {
    let ctx = sample_ctx();
    // 穷尽解构：三项恰为类别 / 域 / 运行目录。
    let Ctx {
        kind,
        domain,
        run_dir,
    } = ctx;
    assert_eq!(kind, Model::JudgeClassify);
    assert_eq!(domain, Domain::Decon);
    assert!(run_dir.is_none());
}

#[test]
fn port_chat_json_output_type_is_chat_json_reply() {
    let fake = Fake;
    let req = sample_request();
    let ctx = sample_ctx();
    // 编译期判据：返回型的路径是 `crate::chat_json::Reply`。
    assert_chat_json_output(fake.chat_json(&req, &ctx));
}

#[test]
fn ask_output_type_is_port_reply() {
    let fake = Fake;
    let req = sample_request();
    // 编译期判据：判定端口的返回型是本模块的 `Reply`（判定返回面）。
    assert_ask_output(fake.ask(&req));
}

#[test]
fn query_is_the_judgement_payload_face() {
    // 判定载荷面（规格里第二个 `Request`，按台账改名 `Query`）与 LLM 请求面是两个类型。
    let query = Query {
        payload: "这个动机成立吗？".to_string(),
    };
    assert_eq!(query.payload, "这个动机成立吗？");
}

/// 编译期 + 运行期判据：crate 根的短名 `Reply` **只**登记 `chat_json::Reply` 一处，
/// `port::Reply`（判定返回面）走全路径 `kernel_schema::port::Reply` 达——两处同名者
/// 不是同一个类型（台账 `AskReply` → `Reply` 与 `chat_json::Reply` 的同名消歧）。
///
/// 编译期判据：把 `chat_json::Reply` 的值交给 crate 根短名 `Reply`——若根短名改指
/// `port::Reply`，这一行编译不过。
///
/// 运行期判据走 `TypeId` 比对：把「同名者只登记一次」这条纪律钉成可执行断言。
#[test]
fn crate_root_short_reply_is_the_chat_json_one() {
    let module = kernel_schema::chat_json::Reply::empty(
        String::new(),
        kernel_schema::chat_json::Usage::default(),
        0,
    );
    // 编译期判据：crate 根短名 `Reply` = `chat_json::Reply`（九字段闭集）。
    let _root: kernel_schema::Reply = module.clone();

    // 运行期判据：根短名落在 `chat_json` 这一侧。
    assert_eq!(
        TypeId::of::<kernel_schema::Reply>(),
        TypeId::of::<kernel_schema::chat_json::Reply>(),
    );
    // 运行期判据：`port::Reply` 是另一个类型——判定返回面与九字段闭集不混用。
    assert_ne!(
        TypeId::of::<kernel_schema::port::Reply>(),
        TypeId::of::<kernel_schema::chat_json::Reply>(),
    );
}
