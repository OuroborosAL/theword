//! Phase 3 Batch 1 Kernel 底座新能力集成测试：
//! 1. `engine::space` 动态增删改移（Object / Source / place_cells）+ 门开关联动 + 缓存失效；
//! 2. `engine::calendar` 季节 / 跨年 / 星期 / 昼长偏置 / 节日；
//! 3. `store::{eventlog, atomlog, state}` 查询与 `open_readonly` 零写盘保证；
//! 4. `store::pack_export::export_pack_with_day` 贯通世界日序；
//! 5. `store::checkpoint::Checkpointer::{save_with_watermarks, verify_head_watermarks}`。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use kernel::engine::calendar::{
    CalendarDate, DAYS_PER_YEAR, Season, daylight_bias_hours, festival_name, from_day,
};
use kernel::engine::space::{Cell, Kind, MutationError, Object, Role, Space};
use kernel::schema::consts::{Axis, Bond, SCHEMA_VERSION, Type};
use kernel::schema::model::{Atom, Edge, Event, Snapshot, When};
use kernel::schema::port::Ledger;
use kernel::store::Store;
use kernel::store::atomlog::Log as AtomLog;
use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use kernel::store::eventlog::Log as EventLog;
use kernel::store::pack_export::{Inputs, export_pack_with_day};
use kernel::store::state::Store as StateStore;
use serde_json::{Value, json};
use support::assert_matches;

fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "kernel-phase3-{tag}-{}-{stamp}",
        std::process::id()
    ))
}

fn unique_cwd_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    PathBuf::from(format!("tmp-phase3-{tag}-{}-{stamp}", std::process::id()))
}

fn sample_atom(content: &str) -> Atom {
    Atom {
        aid: 0,
        kind: Type::Fact.as_str().to_string(),
        who: "alice".to_string(),
        when: When {
            turn: 1,
            hour: Some(8.0),
            tick: 0,
            day: Some(2),
        },
        r#where: "hall".to_string(),
        content: content.to_string(),
        prev: None,
        evidence: Vec::new(),
        tags: Vec::new(),
    }
}

fn sample_event(place: &str, text: &str) -> Event {
    Event {
        eid: 0,
        kind: Axis::Act.as_str().to_string(),
        who: vec!["alice".to_string()],
        when: When {
            turn: 1,
            hour: Some(9.0),
            tick: 0,
            day: Some(2),
        },
        r#where: place.to_string(),
        text: text.to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

#[test]
fn space_dynamic_mutators_invalidate_cache_and_toggle_door() {
    let mut space = Space::new(4, 1, (0, 0));
    let _ = space.layer(0);
    let rev0 = space.revision();

    // 初始 4 格全通
    assert_eq!(space.reach(&Cell(0, 0, 0)), space.reach(&Cell(0, 3, 0)));

    // 放入一扇门在 (0, 1, 0)，然后关门 -> 阻断通行并使连通分量失效重算
    let door = Object::new("door-1", Kind::Door, "北门", Cell(0, 1, 0));
    space.add_object(door).unwrap();
    assert!(space.revision() > rev0);

    // 重 ID / 空 ID / 越界 / 负光强全部拒收
    assert_matches!(
        space.add_object(Object::new("door-1", Kind::Prop, "重复", Cell(0, 0, 0))),
        Err(MutationError::DuplicateId { .. })
    );
    assert_matches!(
        space.add_object(Object::new("  ", Kind::Prop, "空", Cell(0, 0, 0))),
        Err(MutationError::EmptyName)
    );
    assert_matches!(
        space.add_object(Object::new("oob", Kind::Prop, "越界", Cell(0, 9, 0))),
        Err(MutationError::OutOfBounds { .. })
    );
    assert_matches!(
        space
            .add_object(Object::new("neg", Kind::Lamp, "坏灯", Cell(0, 0, 0)).with_intensity(-1.0)),
        Err(MutationError::InvalidIntensity { .. })
    );

    let rev_before_close = space.revision();
    space.set_object_open("door-1", false).unwrap();
    assert!(space.revision() > rev_before_close);
    assert!(space.get_object("door-1").unwrap().closed());
    assert!(!space.passable(&Cell(0, 1, 0)));
    assert_ne!(space.reach(&Cell(0, 0, 0)), space.reach(&Cell(0, 3, 0)));

    // 开门后恢复连通
    space.set_object_open("door-1", true).unwrap();
    assert!(space.passable(&Cell(0, 1, 0)));
    assert_eq!(space.reach(&Cell(0, 0, 0)), space.reach(&Cell(0, 3, 0)));

    // 灯具增改移、携带、隐藏、移除
    let lamp = Object::new("lamp-1", Kind::Lamp, "提灯", Cell(0, 0, 0))
        .with_lit(false)
        .with_intensity(0.6);
    space.add_object(lamp).unwrap();
    space.set_object_lit("lamp-1", true).unwrap();
    space
        .set_object_carried_by("lamp-1", Some("alice".to_string()))
        .unwrap();
    space.set_object_hidden("lamp-1", true).unwrap();
    space.set_object_intensity("lamp-1", 0.9).unwrap();
    space.move_object("lamp-1", Cell(0, 2, 0)).unwrap();
    let got = space.get_object("lamp-1").unwrap();
    assert!(got.lit());
    assert!(got.hidden());
    assert_eq!(got.carried_by(), Some("alice"));
    assert_eq!(got.cell(), Cell(0, 2, 0));
    assert!((got.intensity() - 0.9).abs() < 1e-9);
    let removed = space.remove_object("lamp-1").unwrap();
    assert_eq!(removed.id(), "lamp-1");
    assert_matches!(
        space.remove_object("lamp-1"),
        Err(MutationError::NotFound { .. })
    );

    // 持久光源增改删
    let idx = space.add_source(Cell(0, 0, 0), 0.7, Role::Window).unwrap();
    assert_eq!(space.sources().len(), 1);
    space.set_source_intensity(idx, 0.0).unwrap();
    assert_eq!(space.sources()[idx].1, 0.0);
    assert_matches!(
        space.set_source_intensity(99, 0.5),
        Err(MutationError::NotFound { .. })
    );
    let _ = space.remove_source(idx).unwrap();
    assert!(space.sources().is_empty());

    // 地点代表格
    space.set_place_cell("market", Cell(0, 3, 0)).unwrap();
    assert_eq!(space.place_cell("market"), Some(Cell(0, 3, 0)));
    assert_eq!(space.place_cells().len(), 1);
    assert_matches!(
        space.set_place_cell(" ", Cell(0, 0, 0)),
        Err(MutationError::EmptyName)
    );
}

#[test]
fn calendar_seasons_rollover_daylight_bias_and_festivals() {
    let d0 = from_day(0);
    assert_eq!(
        d0,
        CalendarDate {
            year: 1,
            season: Season::Spring,
            month: 1,
            day_of_month: 1,
            weekday: 1,
        }
    );
    assert_eq!(festival_name(&d0), Some("元日"));
    assert_eq!(daylight_bias_hours(Season::Spring), 0.0);
    assert_eq!(daylight_bias_hours(Season::Summer), 2.0);
    assert_eq!(daylight_bias_hours(Season::Autumn), 0.0);
    assert_eq!(daylight_bias_hours(Season::Winter), -2.0);

    // 夏至祭（6 月 15 日 = day 5*30 + 14 = 164）
    let summer = from_day(164);
    assert_eq!(summer.season, Season::Summer);
    assert_eq!(summer.month, 6);
    assert_eq!(summer.day_of_month, 15);
    assert_eq!(festival_name(&summer), Some("夏至祭"));

    // 仲秋节（8 月 15 日 = day 7*30 + 14 = 224）
    let autumn = from_day(224);
    assert_eq!(autumn.season, Season::Autumn);
    assert_eq!(festival_name(&autumn), Some("仲秋节"));

    // 岁除（12 月 30 日 = day 359）与跨年（day 360 -> year 2, month 1, day 1）
    let last_day = from_day(DAYS_PER_YEAR - 1);
    assert_eq!(last_day.season, Season::Winter);
    assert_eq!(last_day.month, 12);
    assert_eq!(last_day.day_of_month, 30);
    assert_eq!(festival_name(&last_day), Some("岁除"));

    let next_year = from_day(DAYS_PER_YEAR);
    assert_eq!(next_year.year, 2);
    assert_eq!(next_year.month, 1);
    assert_eq!(next_year.day_of_month, 1);
    assert_eq!(
        next_year.weekday,
        u8::try_from((DAYS_PER_YEAR % 7) + 1).unwrap()
    );
}

#[test]
fn stores_query_helpers_and_open_readonly_do_not_touch_disk() {
    // 1. 不存在的目录：三个 open_readonly 绝不创建目录或文件
    let missing = unique_temp_dir("missing-ro");
    assert!(!missing.exists());
    let ro_ev = EventLog::open_readonly(&missing).unwrap();
    let ro_at = AtomLog::open_readonly(&missing).unwrap();
    let ro_st = StateStore::open_readonly(&missing).unwrap();
    assert!(!missing.exists(), "open_readonly 绝不得创建目录");
    assert!(ro_ev.events_by_place("hall").is_empty());
    assert!(ro_at.get_atom(1).is_none());
    assert!(ro_st.state().entries.is_empty());

    // 2. 真实写入后用只读句柄查询并确认拒写
    let dir = unique_temp_dir("populated-ro");
    let chk = unique_cwd_dir("chk-ro");
    {
        let mut reg: Registry<()> = Registry::new();
        reg.register(Spec {
            name: "clock",
            to_state: Box::new(|(): &()| Ok(json!({ "turn": 0 }))),
            from_state: Box::new(|(): &mut (), _v: Value| Ok(())),
        })
        .unwrap();
        let cp = Checkpointer::new(reg, chk.clone()).unwrap();
        let mut store = Store::new(&dir, 64, cp).unwrap();

        let a1 = i64::try_from(store.append_atom(&sample_atom("alpha")).unwrap()).unwrap();
        let a2 = i64::try_from(store.append_atom(&sample_atom("beta")).unwrap()).unwrap();
        store
            .append_edge(&Edge {
                src: a1,
                dst: a2,
                rel: Bond::Causes.as_str().to_string(),
                conf: 0.9,
            })
            .unwrap();
        store.append_event(&sample_event("hall", "e-hall")).unwrap();
        store.append_event(&sample_event("dock", "e-dock")).unwrap();
        store
            .write_entry("agent/alice/gold", &json!(42), "engine")
            .unwrap();
    }

    let mut ev_ro = EventLog::open_readonly(&dir).unwrap();
    let hall_evs = ev_ro.events_by_place("hall");
    assert_eq!(hall_evs.len(), 1);
    assert_eq!(hall_evs[0].text, "e-hall");
    assert!(ev_ro.events_by_place("nowhere").is_empty());
    assert_matches!(
        ev_ro.append(&sample_event("hall", "forbidden")),
        Err(kernel::store::Error::EventLogReadonly)
    );

    let mut at_ro = AtomLog::open_readonly(&dir).unwrap();
    assert_eq!(at_ro.get_atom(1).unwrap().content, "alpha");
    assert!(at_ro.get_atom(999).is_none());
    assert_eq!(at_ro.edges_from(1).len(), 1);
    assert_eq!(at_ro.edges_from(1)[0].dst, 2);
    assert_eq!(at_ro.edges_to(2).len(), 1);
    assert_eq!(at_ro.edges_to(2)[0].src, 1);
    assert!(at_ro.edges_from(2).is_empty());
    assert!(at_ro.append(&sample_atom("forbidden")).is_err());

    let mut st_ro = StateStore::open_readonly(&dir).unwrap();
    assert_eq!(st_ro.read("agent/alice/gold").unwrap().value, json!(42));
    assert!(
        st_ro
            .write_entry("agent/alice/gold", &json!(99), "engine")
            .is_err()
    );

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&chk);
}

#[test]
fn pack_export_with_day_propagates_world_day() {
    let dir = unique_temp_dir("pack-day");
    fs::create_dir_all(&dir).unwrap();
    let snapshot = Snapshot {
        version: SCHEMA_VERSION,
        turn: 1,
        hour: Some(9.0),
        tick: 0,
        entries: BTreeMap::new(),
    };
    let mut ev = sample_event("hall", "day event");
    ev.eid = 1;
    let events = vec![ev];
    let inputs = Inputs {
        run_dir: &dir,
        events: &events,
        atoms: &[],
        edges: &[],
        world_state: &snapshot,
        agent_rows: &[],
    };
    let mut ledger = Ledger::new();
    let pack = export_pack_with_day(inputs, None, Some(7), &mut ledger).unwrap();
    assert_eq!(pack.clock().day, Some(7));

    let on_disk: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("material_pack.json")).unwrap()).unwrap();
    assert_eq!(on_disk["clock"]["day"], json!(7));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn checkpoint_save_and_verify_watermarks() {
    let dir = unique_cwd_dir("watermarks");
    let mut reg: Registry<i64> = Registry::new();
    reg.register(Spec {
        name: "clock",
        to_state: Box::new(|v: &i64| Ok(json!({ "turn": *v }))),
        from_state: Box::new(|v: &mut i64, val: Value| {
            *v = val.get("turn").and_then(Value::as_i64).unwrap_or(0);
            Ok(())
        }),
    })
    .unwrap();
    let mut cp = Checkpointer::new(reg, dir.clone()).unwrap();
    let _path = cp.save_with_watermarks(&3, 3, 120, 45).unwrap();

    assert!(cp.verify_head_watermarks(3, 120, 45).unwrap());
    assert!(!cp.verify_head_watermarks(3, 121, 45).unwrap());
    assert!(!cp.verify_head_watermarks(3, 120, 46).unwrap());
    assert!(!cp.verify_head_watermarks(4, 120, 45).unwrap());

    // meta.json 仍严格保持 5 键
    let meta: Value =
        serde_json::from_str(&fs::read_to_string(dir.join("meta.json")).unwrap()).unwrap();
    assert_eq!(meta.as_object().unwrap().len(), 5);

    let _ = fs::remove_dir_all(&dir);
}
