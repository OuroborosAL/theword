//! 只读视图装载与投影的用例：二十二字段全投、十一键事件面、三向分流、截断可见化、借用形态。
//!
//! 全程零网络：夹具是本地临时目录里的素材包档与事件流档（写函数在 `tests/support/mock_world.rs`）。

#![expect(clippy::unwrap_used, reason = "测试")]

// 夹具 `Paths.events`（事件流档路径）在本 target 里未被读：本文件的用例一律只喂素材包档
// （`Input.events_path = None`，走素材包内嵌事件行）。该字段在 `adapter_degrade` /
// `visibility` 两个 target 里被读，故夹具形状不改，只在此单点豁免死代码告警。
#[expect(
    dead_code,
    reason = "本 target 只喂素材包档；事件流档路径在别的 target 里读"
)]
#[path = "support/mod.rs"]
mod fixtures;

use std::borrow::Cow;
use std::num::NonZeroU32;
use std::sync::Arc;

use kernel::schema::consts::Axis;
use mind::adapter::adapter_worldsim::{
    Input, Slot, load_material_pack, load_world, project_log_tail,
};
use support::assert_matches;

/// 被测模块的源码（只读判据的源码级断言用）。
const SOURCE: &str = include_str!("../src/adapter/adapter_worldsim.rs");

/// 回合槽上限（`Some(0)` 不可构造，故只经 `NonZeroU32` 造）。
fn cap(n: u32) -> Option<NonZeroU32> {
    NonZeroU32::new(n)
}

#[test]
fn view_exposes_all_twenty_two_fields() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let view = load_material_pack(text.as_bytes()).unwrap();

    // ① 角色行面 ② 世界设定 ③ 当前张力 ④ 经济面 ⑤ 已知地点面
    assert_eq!(view.agents().len(), 2);
    assert_eq!(view.agents()[0].name.as_str(), "甲");
    // 断言语义未改（世界设定串逐段对上 mock 的 `af_world`）；改的是那个算错的段数：
    // 本夹具的 `world_chain` 有**两**节（`{node:"失火旧案"}` 与 `{node:"假账"}`，
    // `tests/support/mock_world.rs` 的 `af_world()`），而 `setting` 的段数口径是
    // `len(world_chain)`（参照实现 `storygen/adapter_worldsim.py:192` 的
    // `f"链{len(chain)}节"`，`05-涌现叙事与小说构造.md:81` 的 22 字段面），
    // 故正确值是「链2节」。
    assert_eq!(view.setting(), "现实主义 / 当代 / 规则1条 / 链2节");
    assert_eq!(view.tension(), "甲在旧码头仓库清点第30批货单");
    assert_eq!(view.economy()["obligations"][0]["who"].as_str(), Some("甲"));
    assert_eq!(view.known_places().len(), 2);
    assert_eq!(view.known_places()[0].as_str(), "旧码头仓库");
    assert_eq!(view.known_places()[1].as_str(), "码头栈桥");
    // ⑥ 关系面 ⑦ 关系边面 ⑧ 人群气质 ⑨ 事件面 ⑩ 回合槽面
    assert_eq!(view.relations()["甲→乙"].as_str(), Some("旧债"));
    assert_eq!(view.relation_edges().len(), 1);
    assert_eq!(
        view.relation_edges()[0]["predicate"].as_str(),
        Some("about")
    );
    assert_eq!(view.relation_edges()[0]["subject"].as_str(), Some("1"));
    assert_eq!(view.crowd_flavor(), "码头夜市的嘈杂");
    assert_eq!(view.events().len(), 60);
    assert_eq!(view.log_tail().len(), 30);
    // ⑪ 世界背景面 ⑫ 原子面 ⑬ 边面 ⑭ 状态条目面 ⑮ 装配时刻
    assert_eq!(
        view.af_world()["world_class"]["type"].as_str(),
        Some("现实主义")
    );
    assert_eq!(view.atoms().len(), 1);
    assert_eq!(view.atoms()[0].aid, 1);
    assert_eq!(view.edges().len(), 2);
    assert_eq!(view.state_entries().len(), 5);
    assert!(view.state_entries().contains_key("af_world"));
    assert_eq!(view.clock().turn, 30);
    // ⑯ 画面层帧 ⑰ 钟点 ⑱ 回合号 ⑲ 时钟刻
    let frame = view.state_frame().unwrap();
    assert_eq!(frame.hour, 8.0);
    assert_eq!(view.hour(), Some(22.75));
    assert_eq!(view.turn(), 30);
    assert_eq!(view.tick(), 1);
    // ⑳ 索引面 ㉑ 形状指纹 ㉒ 内容指纹
    assert_eq!(view.index().n_turns, 30);
    assert!(!view.index().truncated);
    assert_eq!(view.contract_digest(), mock.pack.contract_digest());
    assert_eq!(view.material_digest(), mock.pack.material_digest());
}

#[test]
fn event_rows_keep_the_eleven_key_shape() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let view = load_material_pack(text.as_bytes()).unwrap();

    let value = serde_json::to_value(&view.events()[0]).unwrap();
    let object = value.as_object().unwrap();
    let mut keys: Vec<String> = object.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys.len(), 11);
    // 断言语义未改（键集恰 11 项且逐键相等）；只修排序表：`keys.sort()` 是字节序，
    // （键集相同，表本身不给序）。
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
            "who"
        ]
    );
}

#[test]
fn events_split_into_three_faces_and_applied_follows_cause() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let view = load_material_pack(text.as_bytes()).unwrap();

    // 第一拍：甲的动作进动作面，乙的「发现」进非对话事件面，对话面为空。
    let first = &view.log_tail()[0];
    assert_eq!(first.actions.len(), 1);
    assert_eq!(first.actions[0].kind.as_str(), Axis::Act.as_str());
    assert_eq!(first.dialogue.len(), 0);
    assert_eq!(first.non_dialogue_events.len(), 1);
    assert_eq!(
        first.non_dialogue_events[0].kind.as_str(),
        Axis::Finding.as_str()
    );
    // 有因果才有应用面（只读 cause_eid，不推断因果）。
    assert_eq!(first.applied.len(), 1);
    assert_eq!(first.applied[0].name.as_str(), "甲");

    // 第二拍：乙的话语进对话面。
    let second = &view.log_tail()[1];
    assert_eq!(second.actions.len(), 1);
    assert_eq!(second.dialogue.len(), 1);
    assert_eq!(second.dialogue[0].kind.as_str(), Axis::Speech.as_str());
    assert_eq!(second.non_dialogue_events.len(), 0);
    assert_eq!(second.applied.len(), 2);
}

#[test]
fn per_turn_truncates_the_tail_and_marks_the_index() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("trunc", &mock);

    let truncated = load_world(Input {
        pack: Some(&paths.pack),
        events_path: None,
        per_turn: cap(6),
        strict: true,
    })
    .unwrap();
    assert!(truncated.index().truncated);
    assert_eq!(truncated.log_tail().len(), 6);
    assert_eq!(truncated.index().per_turn, cap(6));
    assert_eq!(truncated.log_tail()[0].turn, 25);
    assert_eq!(truncated.log_tail()[5].turn, 30);

    let full = load_world(Input {
        pack: Some(&paths.pack),
        events_path: None,
        per_turn: None,
        strict: true,
    })
    .unwrap();
    assert!(!full.index().truncated);
    assert_eq!(full.log_tail().len(), 30);
    assert_eq!(full.index().per_turn, None);
}

#[test]
fn slots_share_the_speaker_allocation_and_borrow_text() {
    let mock = fixtures::mock_world::mock();
    let slots = project_log_tail(&mock.events, cap(6));

    // 尾部六拍 × 两事件 = 十二条投影槽。
    assert_eq!(slots.len(), 12);
    let speakers: Vec<&Slot<'_>> = slots.iter().filter(|slot| &*slot.who == "甲").collect();
    assert_eq!(speakers.len(), 6);
    for pair in speakers.array_windows::<2>() {
        assert!(Arc::ptr_eq(&pair[0].who, &pair[1].who));
    }
    for slot in &slots {
        assert_matches!(&slot.text, Cow::Borrowed(_));
    }
}

#[test]
fn view_has_no_mutable_accessor_and_no_mutable_container_impl() {
    // 无可变访问器：无 `&mut self`。
    assert!(!SOURCE.contains("&mut self"));
    // 不实现可变容器 trait。
    assert!(!SOURCE.contains("AsMut"));
    // 签名里没有可变引用（门禁的签名断言口径）。
    for line in SOURCE.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("fn ") || trimmed.starts_with("pub fn ") {
            assert!(!line.contains("&mut"), "签名里不得出现可变引用：{line}");
        }
    }
}

/// 未兑现伏笔投影（2026-12-15 伏笔消费接线）：`payoff_ev` 缺席/为 null 的行出
/// `content`，已兑现行与坏行不进；空表即没有活线程。
#[test]
fn unresolved_foreshadows_projects_only_live_threads() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["world_state"]["entries"]["foreshadows"] = serde_json::json!({
        "value": [
            {"predicate": "about", "content": "旧锁之谜", "plant_ev": 3},
            {"predicate": "about", "content": "已兑现的旧案", "plant_ev": 1, "payoff_ev": 2},
            {"predicate": "about", "content": "null兑现键视同未兑现", "plant_ev": 4, "payoff_ev": null},
            {"predicate": "about", "plant_ev": 5},
            {"predicate": "about", "content": "  ", "plant_ev": 6}
        ],
        "etype": "list",
        "rev": 1,
        "last_aid": null
    });
    let view = load_material_pack(serde_json::to_string(&value).unwrap().as_bytes()).unwrap();
    let threads = view.unresolved_foreshadows();
    assert_eq!(
        threads,
        vec!["旧锁之谜".to_string(), "null兑现键视同未兑现".to_string()],
        "只有未兑现且内容非空的行进投影"
    );

    // 无 foreshadows 条目的包 ⇒ 空表（诚实缺席）。
    let bare = load_material_pack(text.as_bytes()).unwrap();
    assert!(bare.unresolved_foreshadows().is_empty());
}

/// 生产冻结包：`clock.turn = 0` 而事件已走到更后回合，装载必须失败。
#[test]
fn load_rejects_event_turns_past_pack_clock() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["clock"]["turn"] = serde_json::json!(0);
    value["world_state"]["turn"] = serde_json::json!(0);
    let err = load_material_pack(serde_json::to_string(&value).unwrap().as_bytes()).unwrap_err();
    assert_matches!(
        err,
        mind::adapter::adapter_worldsim::Error::Schema(
            kernel::schema::material_pack::Error::ClockStateMismatch { field: "turn" }
        )
    );
}

/// `load_world` 同样拒绝事件回合超前于装配钟的包（verify 走这条路径）。
#[test]
fn load_world_rejects_event_turns_past_pack_clock() {
    let mock = fixtures::mock_world::mock();
    let paths = fixtures::mock_world::write_mock_world("clock-span", &mock);
    let text = std::fs::read_to_string(&paths.pack).unwrap();
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["clock"]["turn"] = serde_json::json!(0);
    value["world_state"]["turn"] = serde_json::json!(0);
    std::fs::write(&paths.pack, serde_json::to_string(&value).unwrap()).unwrap();

    let err = load_world(Input {
        pack: Some(&paths.pack),
        events_path: None,
        per_turn: None,
        strict: true,
    })
    .unwrap_err();
    assert_matches!(
        err,
        mind::adapter::adapter_worldsim::Error::Schema(
            kernel::schema::material_pack::Error::ClockStateMismatch { field: "turn" }
        )
    );
}

/// 适配器不得丢掉 pack 上的 `clock.day`；pack 缺日序时从活钟条目补上。
#[test]
fn adapter_keeps_clock_day_from_pack_or_live_entry() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);

    let mut with_day: serde_json::Value = serde_json::from_str(&text).unwrap();
    with_day["clock"]["day"] = serde_json::json!(4);
    let view = load_material_pack(serde_json::to_string(&with_day).unwrap().as_bytes()).unwrap();
    assert_eq!(view.clock().day, Some(4));

    let mut from_entry: serde_json::Value = serde_json::from_str(&text).unwrap();
    from_entry["world_state"]["entries"]["clock"] = serde_json::json!({
        "value": { "turn": 30, "hour": 22.75, "tick": 1, "day": 6 },
        "etype": "map",
        "rev": 1,
        "last_aid": null
    });
    let filled =
        load_material_pack(serde_json::to_string(&from_entry).unwrap().as_bytes()).unwrap();
    assert_eq!(filled.clock().day, Some(6));
    assert_eq!(filled.clock().turn, 30);
}

/// 活钟条目与 pack.clock 回合不一致时，装载 fail-closed。
#[test]
fn load_rejects_live_clock_entry_mismatch() {
    let mock = fixtures::mock_world::mock();
    let text = fixtures::mock_world::pack_json(&mock);
    let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
    value["world_state"]["entries"]["clock"] = serde_json::json!({
        "value": { "turn": 5, "hour": 22.75, "tick": 1, "day": 0 },
        "etype": "map",
        "rev": 1,
        "last_aid": null
    });
    let err = load_material_pack(serde_json::to_string(&value).unwrap().as_bytes()).unwrap_err();
    assert_matches!(
        err,
        mind::adapter::adapter_worldsim::Error::Schema(
            kernel::schema::material_pack::Error::ClockStateMismatch { field: "turn" }
        )
    );
}
