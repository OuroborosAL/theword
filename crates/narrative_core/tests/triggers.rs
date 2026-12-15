//! 触发机制（`narrative_core::triggers`）的测试入口。
//!
//! 全程零 HTTP：结构化出口由测试内的脚本化假端口（`kernel_schema::port::Port` 的自建实现）驱动。
#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::{BTreeMap, VecDeque};
use std::sync::Mutex;

use kernel_schema::Model;
use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::port::{Ctx, Loud, Port, Request as PortRequest};
use narrative_core::triggers::{
    Code, Error, Origin, Request, Row, Scope, Spec, load, parse, shape,
};
use serde_json::json;
use support::assert_matches;

/// 脚本化假端口：按脚本逐次返回结果体，并记录收到的请求。
#[derive(Debug)]
struct Scripted {
    /// 收到的请求（逐次记录）。
    requests: Mutex<Vec<PortRequest>>,
    /// 脚本（逐次弹出）。
    replies: Mutex<VecDeque<Reply>>,
}

impl Scripted {
    /// 新假端口：脚本按调用顺序弹出。
    fn new(replies: Vec<Reply>) -> Self {
        Self {
            requests: Mutex::new(Vec::new()),
            replies: Mutex::new(VecDeque::from(replies)),
        }
    }

    /// 已收到的请求。
    fn requests(&self) -> Vec<PortRequest> {
        self.requests.lock().unwrap().clone()
    }
}

impl Port for Scripted {
    /// 结构化出口：记录请求后按脚本返回；脚本用尽 ⇒ 返回空行集的 `Ok` 态。
    async fn chat_json(&self, req: &PortRequest, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        self.requests.lock().unwrap().push(req.clone());
        let next = {
            let mut replies = self.replies.lock().unwrap();
            replies.pop_front()
        };
        match next {
            Some(reply) => Ok(reply),
            None => Ok(ok_reply(json!({ "triggers": [] }))),
        }
    }

    /// 文本出口：本件不使用。
    async fn chat_text(&self, _req: &PortRequest, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(String::new())
    }

    /// 选择出口：无命中。
    async fn chat_select(&self, _req: &PortRequest, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// `Ok` 态结果体。
fn ok_reply(value: serde_json::Value) -> Reply {
    let obj = serde_json::value::to_raw_value(&value).unwrap();
    Reply::ok(obj, String::new(), Usage::default(), 1, 1, Vec::new())
}

/// 一条规则行（线上面）。
fn row(condition: &str, shift_to: &str, duration: Origin, ttl: Option<f64>) -> Row {
    Row {
        condition: String::from(condition),
        shift_to: String::from(shift_to),
        duration,
        ttl,
    }
}

/// 两张清单（目标状态名 + 事实键）。
fn scope<'a>(states: &'a [String], keys: &'a [String]) -> Scope<'a> {
    Scope { states, keys }
}

/// 零规则文本 ⇒ 零 LLM 调用（调用计数 == 0）且返回空行集。
#[tokio::test]
async fn zero_rules_means_zero_calls_and_empty_rows() {
    let port = Scripted::new(vec![]);
    let states = vec![String::from("平静")];
    let keys = vec![String::from("恐惧")];
    let req = Request {
        rules: &[],
        states: &states,
        fact_keys: &keys,
    };

    let rows = shape(&port, &req).await.unwrap();
    assert!(rows.is_empty());
    assert!(port.requests().is_empty());
}

/// 形制化：恰一次结构化调用、位点与 schema 随请求下发、行数等于入参规则条数。
#[tokio::test]
async fn shape_calls_once_and_returns_one_row_per_rule() {
    let port = Scripted::new(vec![ok_reply(json!({
        "triggers": [
            { "condition": "恐惧", "shift_to": "惊惧", "duration": "timed", "ttl_seconds": 30 },
            { "condition": "信任", "shift_to": "亲近", "duration": "session" }
        ]
    }))]);
    let rules = vec![String::from("恐惧升高"), String::from("信任建立")];
    let states = vec![String::from("惊惧"), String::from("亲近")];
    let keys = vec![String::from("恐惧"), String::from("信任")];
    let req = Request {
        rules: &rules,
        states: &states,
        fact_keys: &keys,
    };

    let rows = shape(&port, &req).await.unwrap();
    assert_eq!(rows.len(), rules.len());
    assert_eq!(rows[0].shift_to, "惊惧");
    assert_eq!(rows[0].duration, Origin::Timed);
    assert_eq!(rows[0].ttl, Some(30.0));
    assert_eq!(rows[1].duration, Origin::Session);
    assert_eq!(rows[1].ttl, None);

    let requests = port.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].kind, Model::TriggerShape);
    let schema = requests[0].schema_json.clone().unwrap_or_default();
    assert!(schema.contains("\"condition\""));
    assert!(schema.contains("\"shift_to\""));
    assert!(schema.contains("\"duration\""));
    assert!(schema.contains("\"ttl_seconds\""));
    // 提示词只存注册表一处（形制化位点的系统提示词取自注册表）。
    let prompt = narrative_core::tasks::sys_prompt(Model::TriggerShape).unwrap_or_default();
    assert!(!prompt.is_empty());
    assert!(requests[0].system.contains(&prompt));
}

/// 形制化的载荷不合法 ⇒ 硬失败，不落兜底行。
#[tokio::test]
async fn shape_rejects_a_malformed_payload() {
    let port = Scripted::new(vec![ok_reply(
        json!({ "triggers": [ { "shift_to": "惊惧" } ] }),
    )]);
    let rules = vec![String::from("恐惧升高")];
    let states = vec![String::from("惊惧")];
    let keys = vec![String::from("恐惧")];
    let req = Request {
        rules: &rules,
        states: &states,
        fact_keys: &keys,
    };

    let result = shape(&port, &req).await;
    assert_matches!(result, Err(Error::Loud(_)));
}

/// RPP-1 各写法：裸键真值 / 等值比较 / 取反 / 合取 / 析取（含括号）；缺键为假。
#[test]
fn rpp1_forms_each_hit_and_a_missing_key_is_false() {
    let mut facts: BTreeMap<String, String> = BTreeMap::new();
    facts.insert(String::from("恐惧"), String::from("高"));
    facts.insert(String::from("信任"), String::from("有"));
    facts.insert(String::from("空值"), String::new());

    assert!(parse("恐惧").unwrap().eval(&facts));
    assert!(!parse("空值").unwrap().eval(&facts));
    assert!(!parse("缺席").unwrap().eval(&facts));
    assert!(parse("恐惧 == \"高\"").unwrap().eval(&facts));
    assert!(!parse("恐惧 == \"低\"").unwrap().eval(&facts));
    assert!(!parse("!恐惧").unwrap().eval(&facts));
    assert!(parse("恐惧 && 信任").unwrap().eval(&facts));
    assert!(parse("缺席 || 信任").unwrap().eval(&facts));
    assert!(parse("(缺席 || 恐惧) && 信任").unwrap().eval(&facts));
    assert!(!parse("(缺席 || 空值) && 信任").unwrap().eval(&facts));
}

/// 装载期零求值：`load` 不读事实面（传空事实面也装载成功）。
#[test]
fn load_does_not_read_the_fact_surface() {
    let states = vec![String::from("平静"), String::from("惊惧")];
    let keys = vec![String::from("恐惧")];
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, Some(30.0))];
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (String::from("惊惧"), Spec::default()),
    ];

    let triggers = load(None, &specs, &rows, &scope(&states, &keys)).unwrap();
    assert_eq!(triggers.base.as_str(), "平静");
    assert_eq!(triggers.triggers.len(), 1);
    assert_eq!(triggers.active.as_str(), "平静");
}

/// 四类非法各落一个码字面。
#[test]
fn four_illegal_shapes_each_land_their_own_code() {
    let states = vec![String::from("平静"), String::from("惊惧")];
    let keys = vec![String::from("恐惧")];

    // 覆盖层含 `state` 键 ⇒ 自指。
    let mut overlay: BTreeMap<String, String> = BTreeMap::new();
    overlay.insert(String::from("state"), String::from("惊惧"));
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (
            String::from("惊惧"),
            Spec {
                overlay: overlay.clone(),
            },
        ),
    ];
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, Some(30.0))];
    let result = load(None, &specs, &rows, &scope(&states, &keys));
    assert_matches!(result, Err(Error::Contract { code, .. }) if code == Code::TriggerSelfRef);

    // 目标状态名不在状态表 ⇒ 未知迁移目标。
    let specs = vec![(String::from("平静"), Spec::default())];
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, Some(30.0))];
    let result = load(None, &specs, &rows, &scope(&states, &keys));
    assert_matches!(result, Err(Error::Contract { code, .. }) if code == Code::TriggerShiftUnknown);

    // 限时态缺限时秒数。
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (String::from("惊惧"), Spec::default()),
    ];
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, None)];
    let result = load(None, &specs, &rows, &scope(&states, &keys));
    assert_matches!(result, Err(Error::Contract { code, .. }) if code == Code::TriggerTtlMissing);

    // 基准态不在状态表。
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, Some(30.0))];
    let result = load(Some("不在表内"), &specs, &rows, &scope(&states, &keys));
    assert_matches!(result, Err(Error::Contract { code, .. }) if code == Code::TriggerBaseUnknown);
}

/// 状态名长度闸：41 字 ⇒ 装载期 `Err`，码为 `trigger_state_too_long`；40 字放行。
#[test]
fn a_state_name_over_forty_chars_is_rejected_at_load() {
    let over = "状".repeat(41);
    let within = "态".repeat(40);
    let keys = vec![String::from("恐惧")];
    let rows = vec![row("恐惧", "平静", Origin::Session, None)];

    // 41 字：装载期拒（状态名须在闭包域内，才轮到长度闸判它）。
    let states = vec![String::from("平静"), over.clone()];
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (over.clone(), Spec::default()),
    ];
    let result = load(None, &specs, &rows, &scope(&states, &keys));
    assert_matches!(result, Err(Error::Contract { code, .. }) if code == Code::TriggerStateTooLong);
    assert_eq!(Code::TriggerStateTooLong.as_str(), "trigger_state_too_long");

    // 40 字：放行（闸是「≤ 40 字」，不是「< 40 字」）。
    let states = vec![String::from("平静"), within.clone()];
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (within.clone(), Spec::default()),
    ];
    let loaded = load(None, &specs, &rows, &scope(&states, &keys));
    assert!(loaded.is_ok());
}

/// 求值：先回弹后首中唯跳（每次求值至多一跳）；`message` 只保当次、`timed` 超时失效、
/// `session` 不回弹。
#[test]
fn cycle_reverts_first_then_jumps_at_most_once() {
    let states = vec![
        String::from("平静"),
        String::from("惊惧"),
        String::from("亲近"),
    ];
    let keys = vec![String::from("恐惧"), String::from("信任")];
    let mut overlay: BTreeMap<String, String> = BTreeMap::new();
    overlay.insert(String::from("恐惧"), String::from("高"));
    let mut overlay2: BTreeMap<String, String> = BTreeMap::new();
    overlay2.insert(String::from("信任"), String::from("有"));
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (
            String::from("惊惧"),
            Spec {
                overlay: overlay.clone(),
            },
        ),
        (
            String::from("亲近"),
            Spec {
                overlay: overlay2.clone(),
            },
        ),
    ];
    let rows = vec![
        row("恐惧", "惊惧", Origin::Message, None),
        row("信任", "亲近", Origin::Session, None),
    ];
    let mut triggers = load(None, &specs, &rows, &scope(&states, &keys)).unwrap();

    let mut facts: BTreeMap<String, String> = BTreeMap::new();
    facts.insert(String::from("恐惧"), String::from("高"));
    facts.insert(String::from("信任"), String::from("有"));

    // 第一轮：两条都命中，但至多一跳（取首中）。
    assert_eq!(triggers.cycle(&facts, 0.0).as_str(), "惊惧");
    // 第二轮：`message` 档只保当次 ⇒ 回弹到基准态，再首中唯跳（恐惧不再成立 ⇒ 跳到 `session` 档）。
    let mut facts2: BTreeMap<String, String> = BTreeMap::new();
    facts2.insert(String::from("信任"), String::from("有"));
    assert_eq!(triggers.cycle(&facts2, 1.0).as_str(), "亲近");
    // 第三轮：`session` 档不回弹 ⇒ 仍是 `亲近`。
    assert_eq!(triggers.cycle(&facts2, 2.0).as_str(), "亲近");

    // 命中态的覆盖层覆写事实面；覆盖层禁含 `state` 键（装载期已拒）。
    let applied = triggers.apply(&facts2);
    assert_eq!(applied.get("信任").map(String::as_str), Some("有"));
    assert!(!applied.contains_key("state"));
}

/// `timed` 档超时限时即回弹。
#[test]
fn timed_state_expires_after_its_ttl() {
    let states = vec![String::from("平静"), String::from("惊惧")];
    let keys = vec![String::from("恐惧")];
    let specs = vec![
        (String::from("平静"), Spec::default()),
        (String::from("惊惧"), Spec::default()),
    ];
    let rows = vec![row("恐惧", "惊惧", Origin::Timed, Some(30.0))];
    let mut triggers = load(None, &specs, &rows, &scope(&states, &keys)).unwrap();

    let mut facts: BTreeMap<String, String> = BTreeMap::new();
    facts.insert(String::from("恐惧"), String::from("高"));

    assert_eq!(triggers.cycle(&facts, 0.0).as_str(), "惊惧");
    // 限时未到：仍是惊惧。
    assert_eq!(triggers.cycle(&facts, 10.0).as_str(), "惊惧");
    // 限时已到：回弹到基准态（本轮条件不再成立 ⇒ 保持基准态）。
    let empty: BTreeMap<String, String> = BTreeMap::new();
    assert_eq!(triggers.cycle(&empty, 100.0).as_str(), "平静");
}
