//! `novel::worldlayers` 的验收：`validate_job` 三变体各一用例、五段式的兜底条数、分层视图确定性。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;

use kernel_schema::chat_json::{Reply, Usage};
use kernel_schema::port::{Ctx, Kind, Loud, Port, Request};
use serde_json::{Value, json};
use support::assert_matches;

use novel::dossier::{Card, Entry};
use novel::worldlayers::{
    Bucket, Error, Layer, Task, build_layers, five_stage_update, layered_context, validate_job,
};

/// 固定载荷的假推理端口：三出口都只回同一份 patch 信封，不发网络请求。
#[derive(Clone, Debug)]
struct Fake {
    /// 结构化出口的载荷（patch 信封）。
    patch: Value,
}

impl Port for Fake {
    /// 结构化出口：恒 `Ok` 态，载荷是构造时给的信封。
    async fn chat_json(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Reply, Loud> {
        // 载荷不可序列化 ⇒ 硬失败（不 `unwrap`）：`Value` 恒可序列化，此分支实际不可达。
        let Ok(obj) = serde_json::value::to_raw_value(&self.patch) else {
            return Err(Loud {
                kind: Kind::JsonCallError,
                note: String::from("测试夹具：载荷不可序列化"),
            });
        };
        Ok(Reply::ok(
            obj,
            self.patch.to_string(),
            Usage::default(),
            1,
            1,
            Vec::new(),
        ))
    }

    /// 文本出口：信封的 JSON 文本。
    async fn chat_text(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<String, Loud> {
        Ok(self.patch.to_string())
    }

    /// 选择出口：恒 `Ok(None)`（无命中）。
    async fn chat_select(&self, _req: &Request, _ctx: &Ctx<'_>) -> Result<Option<usize>, Loud> {
        Ok(None)
    }
}

/// 夹具卡：实体桶 甲 / 乙，地点桶一处，关系桶一条。
fn card() -> Card {
    let mut card = Card::new();
    for (key, value) in [
        ("甲", json!({ "loc": "旧码头仓库" })),
        ("乙", json!({ "loc": "码头栈桥" })),
    ] {
        let _ = card
            .entities
            .insert(String::from(key), Entry { value, misses: 0 });
    }
    let _ = card.places.insert(
        String::from("旧码头仓库"),
        Entry {
            value: json!({ "known": true }),
            misses: 0,
        },
    );
    let _ = card.relations.insert(
        String::from("甲→乙"),
        Entry {
            value: json!({ "pred": "ally" }),
            misses: 0,
        },
    );
    card
}

/// 本章正文：甲、乙、旧码头仓库在正文里都出现过；「丁」没有。
const TEXT: &str = "甲在旧码头仓库遇见乙，两人对账。";

/// 一条改动。
fn task(bucket: Bucket, key: &str, value: Value) -> Task {
    Task {
        bucket,
        key: String::from(key),
        value,
    }
}

#[test]
fn validate_job_rejects_bad_bucket() {
    // 关系形态的键落进实体桶 ⇒ 该桶装不下这条改动。
    let job = task(Bucket::Entities, "甲→丙", json!({ "pred": "rival" }));
    assert_matches!(
        validate_job(&job, &card(), TEXT),
        Err(Error::BadBucket {
            bucket: Bucket::Entities
        })
    );
    // 关系桶的键缺 `→` ⇒ 同样是桶装不下。
    let job = task(Bucket::Relations, "丙", json!({ "pred": "rival" }));
    assert_matches!(
        validate_job(&job, &card(), TEXT),
        Err(Error::BadBucket {
            bucket: Bucket::Relations
        })
    );
}

#[test]
fn validate_job_rejects_missing_entry() {
    let job = task(Bucket::Entities, "丁", Value::Null);
    assert_matches!(
        validate_job(&job, &card(), TEXT),
        Err(Error::MissingEntry { key }) if key == "丁"
    );
}

#[test]
fn validate_job_rejects_ungrounded_entity() {
    // 新实体「丁」在正文里没有出处 ⇒ 发明。
    let job = task(Bucket::Entities, "丁", json!({ "loc": "荒地" }));
    assert_matches!(
        validate_job(&job, &card(), TEXT),
        Err(Error::NoSourceInText { key }) if key == "丁"
    );
    // 新关系端点不在正文 ⇒ 同样是发明。
    let job = task(Bucket::Relations, "甲→戊", json!({ "pred": "rival" }));
    assert_matches!(
        validate_job(&job, &card(), TEXT),
        Err(Error::NoSourceInText { key }) if key == "甲→戊"
    );
    // 更新已存在的条目恒合法；正文里有出处的新实体也合法。
    let job = task(Bucket::Entities, "甲", json!({ "loc": "账房" }));
    assert_matches!(validate_job(&job, &card(), TEXT), Ok(()));
    let job = task(Bucket::Places, "旧码头仓库", json!({ "known": true }));
    assert_matches!(validate_job(&job, &card(), TEXT), Ok(()));
}

#[test]
fn build_layers_is_deterministic() {
    let card = card();
    let first = build_layers(&card);
    let second = build_layers(&card);
    assert_eq!(first, second);
    let expected: BTreeMap<Layer, Vec<String>> = BTreeMap::from([
        (
            Layer::Characters,
            vec![String::from("乙"), String::from("甲")],
        ),
        (Layer::Geography, vec![String::from("旧码头仓库")]),
        (Layer::Relations, vec![String::from("甲→乙")]),
    ]);
    assert_eq!(first, expected);
    // 层→桶的变体表是双向一致的。
    for layer in Layer::ALL {
        assert_eq!(Layer::of(layer.bucket()), *layer);
    }
    let context = layered_context(&card, 30);
    assert_eq!(context, layered_context(&card, 30));
    assert!(context.contains("characters"));
    assert!(context.contains("甲→乙"));
}

#[tokio::test]
async fn five_stage_report_counts_fallback_separately() {
    let mut card = card();
    let patch = json!({
        "entries": {
            "entities": {
                "甲": { "loc": "账房" },
                "丁": { "loc": "荒地" }
            },
            "relations": {
                "甲→乙": { "pred": "ally" }
            },
            "unknown": {
                "x": { "v": 1 }
            }
        }
    });
    let chat = Fake {
        patch: patch.clone(),
    };
    let report = five_stage_update(&mut card, TEXT, &chat).await.unwrap();

    // 生成段：信封里的全部键（含桶名不可解析的 `unknown`）。
    assert_eq!(report.generated, 4);
    // 规划段：桶名可解析的三条。
    assert_eq!(report.planned, 3);
    // 校验段：`甲`（已存在）与 `甲→乙`（两端都在正文）通过；`丁` 无出处被拦。
    assert_eq!(report.validated, 2);
    // 应用段：通过校验且键已在卡上的条数（`甲` 与 `甲→乙`）。
    assert_eq!(report.applied, 2);
    // 兜底条数单独统计，且与「实际被拦下的条数」相等：`丁` + 桶名不可解析的 `x`。
    let actual_fallback = 2;
    assert_eq!(report.fallback, actual_fallback);
    assert_eq!(report.fallback, report.generated - report.validated);
    // 兜底不混进正常产出：卡上没有被发明出来的条目。
    assert!(!card.entities.contains_key("丁"));
    assert_eq!(
        card.entities.get("甲").unwrap().value,
        json!({ "loc": "账房" })
    );
    // 被 patch 命中的条目 misses 清零；未被提及的 `乙` 计一次缺失。
    assert_eq!(card.entities.get("甲").unwrap().misses, 0);
    assert_eq!(card.entities.get("乙").unwrap().misses, 1);
}

#[tokio::test]
async fn five_stage_update_survives_bad_patch() {
    let mut card = card();
    let before = card.clone();
    // 载荷不是对象 ⇒ 五段计数全零、卡不变（垃圾不是「未提及」的证据）。
    let chat = Fake {
        patch: json!(["not", "an", "object"]),
    };
    let report = five_stage_update(&mut card, TEXT, &chat).await.unwrap();
    assert_eq!(report, novel::worldlayers::Report::default());
    assert_eq!(card, before);
}
