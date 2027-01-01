//! Round 4 长跑压力与跨模块联动回归测试：
//! 1. `eventlog` + `atomlog` + `state` 在 500 条事件 / 200 次批量写 / 50 份滚动检查点下的
//!    写入 → `prune_keep(5)` → `save_with_watermarks` → `verify_head_watermarks` → `open_readonly`
//!    零写盘一致性压力验证（含目录文件数与 mtime 未变断言）；
//! 2. `calendar` + `daylight` 季节昼长偏置组合断言（冬短夏长、跨年连续）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use kernel::engine::calendar::{DAYS_PER_YEAR, Season, daylight_bias_hours, from_day};
use kernel::engine::daylight;
use kernel::schema::consts::{Axis, Bond, Type};
use kernel::schema::model::{Atom, Edge, Event, When};
use kernel::store::Store;
use kernel::store::atomlog::Log as AtomLog;
use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use kernel::store::eventlog::Log as EventLog;
use kernel::store::state::Store as StateStore;
use serde_json::{Value, json};

fn unique_temp_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    std::env::temp_dir().join(format!(
        "kernel-phase4-{tag}-{}-{stamp}",
        std::process::id()
    ))
}

fn unique_cwd_dir(tag: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    PathBuf::from(format!("tmp-phase4-{tag}-{}-{stamp}", std::process::id()))
}

fn dir_snapshot(dir: &Path) -> BTreeMap<String, (u64, Option<SystemTime>)> {
    let mut snap = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let meta = entry.metadata().unwrap();
        snap.insert(
            entry.file_name().to_string_lossy().into_owned(),
            (meta.len(), meta.modified().ok()),
        );
    }
    snap
}

#[test]
fn soak_500_events_200_batch_writes_50_checkpoints_and_readonly_check() {
    let run_dir = unique_temp_dir("soak");
    let chk_dir = unique_cwd_dir("soak-chk");

    let mut reg: Registry<i64> = Registry::new();
    reg.register(Spec {
        name: "clock",
        to_state: Box::new(|turn: &i64| Ok(json!({ "turn": *turn }))),
        from_state: Box::new(|turn: &mut i64, val: Value| {
            *turn = val.get("turn").and_then(Value::as_i64).unwrap_or(0);
            Ok(())
        }),
    })
    .unwrap();
    let cp = Checkpointer::new(reg, chk_dir.clone()).unwrap();
    let mut store = Store::new(&run_dir, 200_000, cp).unwrap();

    // 1. 写入 500 条事件（跨多地点、多角色、多回合）+ 因果原子与边
    let places = ["hall", "market", "dock", "tower"];
    let actors = ["alice", "bob", "carol", "dave"];
    let mut prev_aid: Option<i64> = None;
    for i in 0..500_i64 {
        let turn = i / 10;
        let place = places[usize::try_from(i % 4).unwrap()];
        let who = actors[usize::try_from(i % 4).unwrap()];
        let ev = Event {
            eid: 0,
            kind: Axis::Act.as_str().to_string(),
            who: vec![who.to_string()],
            when: When {
                turn,
                hour: Some(f64::from(u32::try_from(i % 24).unwrap())),
                tick: i,
                day: Some(u32::try_from(turn / 8).unwrap()),
            },
            r#where: place.to_string(),
            text: format!("event-{i}"),
            cause_eid: None,
            successors: Vec::new(),
            dependencies: Vec::new(),
            is_major: Some(i % 50 == 0),
            death: Some(false),
        };
        let eid = store.append_event(&ev).unwrap();
        assert_eq!(eid, i + 1);

        if i < 60 {
            let aid = i64::try_from(
                store
                    .append_atom(&Atom {
                        aid: 0,
                        kind: Type::Fact.as_str().to_string(),
                        who: who.to_string(),
                        when: ev.when.clone(),
                        r#where: place.to_string(),
                        content: format!("atom-{i}"),
                        prev: prev_aid,
                        evidence: Vec::new(),
                        tags: Vec::new(),
                    })
                    .unwrap(),
            )
            .unwrap();
            if let Some(p) = prev_aid {
                store
                    .append_edge(&Edge {
                        src: p,
                        dst: aid,
                        rel: Bond::Causes.as_str().to_string(),
                        conf: 0.85,
                    })
                    .unwrap();
            }
            prev_aid = Some(aid);
        }
    }

    // 2. 200 次批量写（10 批 × 20 键），每批仅落盘一次 state.json
    for batch in 0..10_i64 {
        store.state_mut().begin_batch();
        for j in 0..20_i64 {
            let key = format!("agent/soak/k{}", batch * 20 + j);
            store
                .state_mut()
                .write_entry(&key, &json!(batch * 100 + j), "soak")
                .unwrap();
        }
        let committed = store.state_mut().commit_batch().unwrap();
        assert_eq!(committed, 20);
    }

    // 3. 保存 50 份滚动检查点并绑定真实流件水位
    let final_next_aid = store.atoms_mut().next_aid();
    let final_next_eid = store.events_mut().next_eid();
    for round in 1..=50_i64 {
        let _ = store
            .checkpoint_mut()
            .save_with_watermarks(&round, round, final_next_aid, final_next_eid)
            .unwrap();
    }

    // 4. prune_keep(5) 后确认只剩 5 份检查点且最新水位校验通过
    let removed = store.checkpoint_mut().prune_keep(5).unwrap();
    assert_eq!(removed, 45);
    assert!(
        store
            .checkpoint_mut()
            .verify_head_watermarks(50, final_next_aid, final_next_eid)
            .unwrap()
    );
    assert!(
        !store
            .checkpoint_mut()
            .verify_head_watermarks(50, final_next_aid + 1, final_next_eid)
            .unwrap()
    );
    let chk_files: Vec<String> = fs::read_dir(&chk_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("checkpoint-") && name.ends_with(".json"))
        .collect();
    assert_eq!(chk_files.len(), 5);

    drop(store);

    // 5. open_readonly 零写盘一致性校验（目录文件数、大小、mtime 均完全不变）
    let before = dir_snapshot(&run_dir);
    let ev_ro = EventLog::open_readonly(&run_dir).unwrap();
    let at_ro = AtomLog::open_readonly(&run_dir).unwrap();
    let st_ro = StateStore::open_readonly(&run_dir).unwrap();

    assert_eq!(ev_ro.next_eid(), 501);
    assert_eq!(ev_ro.events_by_turn_range(0, 49).len(), 500);
    assert_eq!(ev_ro.events_by_place("hall").len(), 125);
    assert_eq!(ev_ro.events_by_who("bob").len(), 125);
    assert_eq!(at_ro.next_aid(), final_next_aid);
    assert_eq!(at_ro.get_atom(1).unwrap().content, "atom-0");
    assert_eq!(at_ro.edges_from(1).len(), 1);
    assert_eq!(at_ro.edges_to(60).len(), 1);
    assert_eq!(st_ro.keys_with_prefix("agent/soak/").len(), 200);
    assert_eq!(st_ro.read("agent/soak/k199").unwrap().value, json!(919));

    let after = dir_snapshot(&run_dir);
    assert_eq!(before.len(), after.len(), "open_readonly 不得增删目录文件");
    assert_eq!(before, after, "open_readonly 不得改动文件大小或 mtime");

    drop(ev_ro);
    drop(at_ro);
    drop(st_ro);
    let _ = fs::remove_dir_all(&run_dir);
    let _ = fs::remove_dir_all(&chk_dir);
}

#[test]
fn calendar_and_daylight_seasonal_bias_and_year_continuity() {
    // 固定 360 日年历连续推进两年，验证跨年与季节偏置单调关系（冬短 < 春/秋 < 夏长）
    let base_day_hours = 12.0_f64;
    let summer_len = base_day_hours + daylight_bias_hours(Season::Summer);
    let spring_len = base_day_hours + daylight_bias_hours(Season::Spring);
    let autumn_len = base_day_hours + daylight_bias_hours(Season::Autumn);
    let winter_len = base_day_hours + daylight_bias_hours(Season::Winter);
    assert!(winter_len < spring_len);
    assert_eq!(spring_len, autumn_len);
    assert!(spring_len < summer_len);

    // 组合天光曲线：经季节偏置折算的等效日照时刻在冬季清晨更暗、夏季清晨更亮
    let early_morning = 6.0_f64;
    let winter_hour = daylight::wrap_hour(early_morning + daylight_bias_hours(Season::Winter));
    let summer_hour = daylight::wrap_hour(early_morning + daylight_bias_hours(Season::Summer));
    assert!(
        daylight::daylight_at(winter_hour) < daylight::daylight_at(summer_hour),
        "冬季清晨等效天光应低于夏季"
    );

    // 连续两年日期无跳变、无重复
    let mut prev = from_day(0);
    for day in 1..(DAYS_PER_YEAR * 2) {
        let cur = from_day(day);
        assert_eq!(cur.weekday, (prev.weekday % 7) + 1);
        if day % DAYS_PER_YEAR == 0 {
            assert_eq!(cur.year, prev.year + 1);
            assert_eq!(cur.month, 1);
            assert_eq!(cur.day_of_month, 1);
            assert_eq!(cur.season, Season::Spring);
        } else if day % 30 == 0 {
            assert_eq!(cur.year, prev.year);
            assert_eq!(cur.month, prev.month + 1);
            assert_eq!(cur.day_of_month, 1);
        } else {
            assert_eq!(cur.year, prev.year);
            assert_eq!(cur.month, prev.month);
            assert_eq!(cur.day_of_month, prev.day_of_month + 1);
        }
        prev = cur;
    }
}
