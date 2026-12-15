//! `novel::review` 的验收：三个复核函数对同一输入两次调用逐字相等、结论行是
//! 「被复核对象 + 结论 + 依据」三键、本模块不产闸结论类型、无写调用面。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]
#![expect(clippy::panic, reason = "断言失败即 panic（含 assert_matches 宏展开）")]

use std::future::Future;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Waker};

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::consts::Model;
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};
use serde_json::{Value, json};
use support::assert_matches;

use novel::review::{review_defense_major, review_link, review_relation};

/// 最小执行器：把 future 跑到就绪（不引第三方运行时；夹具端口的 future 立刻就绪）。
fn block_on<F: Future>(future: F) -> F::Output {
    // 空唤醒器取标准库 `Waker::noop()`（`RUST-FEATURES.md` 铁律 1：能用新特性就不写旧写法）。
    let mut cx = Context::from_waker(Waker::noop());
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return value,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// 假端口：固定 `Reply`（或固定硬失败），并计数调用次数与被问到的位点。
#[derive(Debug)]
struct Fake {
    /// 结构化出口的成功载荷（与 [`Self::failure`] 互斥，二者恰一支）。
    payload: Option<Value>,
    /// 结构化出口的硬失败备注（`None` = 成功支）。
    failure: Option<&'static str>,
    /// 结构化出口的调用次数。
    calls: AtomicU32,
    /// 被问到的位点序列。
    sites: Mutex<Vec<Model>>,
}

impl Fake {
    /// 新夹具：应答恒为给定的结构化载荷。
    fn ok(payload: Value) -> Self {
        Self {
            payload: Some(payload),
            failure: None,
            calls: AtomicU32::new(0),
            sites: Mutex::new(Vec::new()),
        }
    }

    /// 新夹具：结构化出口恒硬失败。
    fn loud(note: &'static str) -> Self {
        Self {
            payload: None,
            failure: Some(note),
            calls: AtomicU32::new(0),
            sites: Mutex::new(Vec::new()),
        }
    }

    /// 已发生的调用次数。
    fn calls(&self) -> u32 {
        self.calls.load(Ordering::SeqCst)
    }

    /// 被问到的位点序列。
    fn sites(&self) -> Vec<Model> {
        self.sites.lock().unwrap().clone()
    }
}

impl Port for Fake {
    /// 结构化出口：计数 + 记录位点 + 回固定应答。
    async fn chat_json(&self, req: &Request, _ctx: &Ctx<'_>) -> std::result::Result<Reply, Loud> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.sites.lock().unwrap().push(req.kind);
        if let Some(note) = self.failure {
            return Err(Loud {
                kind: Kind::LlmUnauthorized,
                note: String::from(note),
            });
        }
        match &self.payload {
            Some(payload) => Ok(Reply::ok(
                serde_json::value::to_raw_value(payload).expect("载荷可序列化"),
                String::new(),
                Usage::default(),
                1,
                1,
                Vec::new(),
            )),
            None => Ok(Reply::empty(String::new(), Usage::default(), 1)),
        }
    }

    /// 文本出口：本模块不调用（调用即说明复核走了写路径的文本面）。
    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> std::result::Result<String, Loud> {
        panic!("review 不得走 chat_text");
    }

    /// 选择出口：本模块不调用。
    async fn chat_select(
        &self,
        _req: &Request,
        _ctx: &Ctx<'_>,
    ) -> std::result::Result<Option<usize>, Loud> {
        panic!("review 不得走 chat_select");
    }
}

/// 事件对复核的固定应答：结论在闭集内。
fn link_payload() -> Value {
    json!({ "logic": "因果", "reason": "乙的发生由甲直接引起" })
}

/// 关系三元的固定应答。
fn relation_payload() -> Value {
    json!({ "verdict": true, "reason": "正文里出现了该关系的直接描写" })
}

/// 防御重大性的固定应答。
fn defense_payload() -> Value {
    json!({ "consistent": false, "reason": "画像说她不辩解，正文却在辩解" })
}

/// 结论行的三键（键名即契约）。
fn assert_row_shape(row: &Value) {
    let object = row.get("object").expect("结论行带 object");
    assert!(object.is_object(), "object 是被复核对象的对象面：{object}");
    assert!(row.get("verdict").expect("结论行带 verdict").is_string());
    assert!(row.get("basis").expect("结论行带 basis").is_string());
    assert_eq!(
        row.as_object().map(|map| map.len()),
        Some(3),
        "结论行恰三键（被复核对象 + 结论 + 依据），不多字段：{row}"
    );
}

/// 事件链复核：同输入两次调用逐字相等，且恰一次结构化调用。
#[test]
fn review_link_is_deterministic() {
    let fake = Fake::ok(link_payload());
    let features = json!({ "same_place": true, "dt_hours": 2 });
    let first = block_on(review_link("甲推门而入", "乙抬头", &features, &fake));
    let second = block_on(review_link("甲推门而入", "乙抬头", &features, &fake));
    assert_eq!(first, second, "同一输入两次调用逐字相等");
    assert_eq!(first.to_string(), second.to_string());
    assert_eq!(fake.calls(), 2, "每次调用恰一次结构化请求");
    assert_eq!(fake.sites(), vec![Model::ReviewLink; 2]);
    assert_eq!(first["verdict"], json!("因果"));
    assert_row_shape(&first);
}

/// 关系核验复核：同输入两次调用逐字相等，结论取布尔面。
#[test]
fn review_relation_is_deterministic() {
    let fake = Fake::ok(relation_payload());
    let first = block_on(review_relation("甲", "欠债于", "乙", &fake));
    let second = block_on(review_relation("甲", "欠债于", "乙", &fake));
    assert_eq!(first, second);
    assert_eq!(first["verdict"], json!("true"));
    assert_eq!(first["object"]["predicate"], json!("欠债于"));
    assert_row_shape(&first);
}

/// 防御重大性复核：同输入两次调用逐字相等，结论取 `consistent` 面。
#[test]
fn review_defense_major_is_deterministic() {
    let fake = Fake::ok(defense_payload());
    let psyche = json!({ "freud_defenses": ["合理化"] });
    let first = block_on(review_defense_major("合理化", &psyche, "她连声辩解", &fake));
    let second = block_on(review_defense_major("合理化", &psyche, "她连声辩解", &fake));
    assert_eq!(first, second);
    assert_eq!(first["verdict"], json!("inconsistent"));
    assert_row_shape(&first);
}

/// 硬失败不 panic、不冒泡：结论落 `unavailable`，原因进 `basis`（待定口径见模块文档）。
#[test]
fn hard_failure_lands_in_the_row() {
    let fake = Fake::loud("额度耗尽");
    let row = block_on(review_relation("甲", "欠债于", "乙", &fake));
    assert_matches!(row["verdict"].as_str(), Some("unavailable"));
    let basis = row["basis"].as_str().unwrap();
    assert!(basis.contains("额度耗尽"), "basis 写明原因：{basis}");
    assert_row_shape(&row);
}

/// 返回体缺结论字段 ⇒ 同样落 `unavailable`（不成形不是「通过」）。
#[test]
fn malformed_reply_lands_unavailable() {
    let fake = Fake::ok(json!({ "note": "看不清" }));
    let row = block_on(review_link("甲推门而入", "乙抬头", &json!({}), &fake));
    assert_matches!(row["verdict"].as_str(), Some("unavailable"));
    assert_row_shape(&row);
}

/// 判定闭集外的结论串（参照实现的四值闭集）不被当成结论。
#[test]
fn out_of_set_logic_lands_unavailable() {
    let fake = Fake::ok(json!({ "logic": "无关", "reason": "看不清" }));
    let row = block_on(review_link("甲", "乙", &json!({}), &fake));
    assert_eq!(row["verdict"], json!("unavailable"));
}

/// 结论行不含闸结论类型的任何字段：复核不是闸（判据 `rg -n 'Outcome' review.rs` 命中 0）。
#[test]
fn rows_are_not_gate_conclusions() {
    let fake = Fake::ok(link_payload());
    let row = block_on(review_link("甲", "乙", &json!({}), &fake));
    for gate_word in ["adopted", "gates", "TooLong", "OverRemoved", "Identical"] {
        assert!(
            row.get(gate_word).is_none(),
            "结论行不得带闸字段 {gate_word}：{row}"
        );
    }
}

/// 源码级判据：本模块不出现闸结论类型的名字、不出现文件系统写调用。
#[test]
fn source_has_no_gate_type_and_no_write_call() {
    let text = include_str!("../src/review.rs");
    assert!(
        !text.contains("Outcome"),
        "review.rs 不得出现闸结论类型 Outcome（specs/novel.md:801）"
    );
    for marker in [
        "std::fs::",
        "create_dir",
        "remove_file",
        "write_all",
        "atomic_write",
    ] {
        assert!(
            !text.contains(marker),
            "review.rs 不得出现写调用面 {marker}（specs/novel.md:798）"
        );
    }
    assert!(!text.contains("static "), "review.rs 不得有模块级 static");
}
