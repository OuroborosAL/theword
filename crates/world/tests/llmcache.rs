//! LLM 答案缓存用例：命中 0 出站 / 失败行必重调 / 坏行跳过 + 恰一条降级 / 首行不合形即拒。

#![expect(
    clippy::unwrap_used,
    reason = "测试：本文件只用 unwrap 取断言值，不含 expect"
)]

#[path = "mech_common/mod.rs"]
mod common;

use std::cell::Cell;
use std::path::{Path, PathBuf};

use kernel::schema::cache::{Parts, cache_key};
use kernel::schema::port::{Ctx, Kind, Loud, Sink};
use support::assert_matches;
use world::mech::llmcache::Cache;
use world::mech::{Config, Error};

/// 假降级出口：只计数与记 kind，不落真账本。
#[derive(Default)]
struct Dummy {
    /// 降级记录（kind + 备注）。
    degrades: Vec<(Kind, String)>,
}

impl Sink for Dummy {
    fn degrade(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) {
        self.degrades.push((kind, note.to_string()));
    }

    fn drop_item(&mut self, _kind: Kind, _ctx: Ctx<'_>, _note: &str) {}

    fn tick(&mut self, _kind: Kind, _n: u64) {}

    fn fail(&mut self, kind: Kind, _ctx: Ctx<'_>, note: &str) -> Loud {
        Loud {
            kind,
            note: note.to_string(),
        }
    }
}

/// 缓存键占位（`Parts` 的七字段）。
fn parts(kind: &str) -> Parts {
    Parts {
        model: "test-model".to_string(),
        kind: kind.to_string(),
        system: "system".to_string(),
        user: "user".to_string(),
        schema_json: "{}".to_string(),
        temperature: 0.0,
        reasoning_effort: "none".to_string(),
        seed: None,
    }
}

/// 首行头记录（与 `world::mech::llmcache` 的落盘形制逐字同形）。
fn header_line() -> String {
    r#"{"rec":"header","version":1,"producer":"world_mech.llmcache"}"#.to_string()
}

/// 数据行（`ok` / `failed` 两态）。
fn row_line(key: &str, state: &str, value: &str) -> String {
    format!(
        concat!(
            r#"{{"rec":"entry","key":"{key}","kind":"judge.classify","#,
            r#""state":"{state}","value":"{value}","ts":"0"}}"#
        ),
        key = key,
        state = state,
        value = value,
    )
}

/// 写出缓存文件（首行头 + 给定的数据行）。
fn write_cache(dir: &Path, lines: &[String]) -> PathBuf {
    let path = dir.join("llmcache.jsonl");
    let mut text = String::new();
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    std::fs::write(&path, text).unwrap();
    path
}

/// 同一 parts 两次调用：第二次 `hit == true` 且出站次数为 0。
#[test]
fn 命中则不再出站() {
    let tmp = common::Tmp::new("llmcache-hit").unwrap();
    let path = tmp.path().join("llmcache.jsonl");
    let mut cache = Cache::open(&path).unwrap();
    let mut sink = Dummy::default();
    let calls = Cell::new(0u32);
    let target = parts("judge.classify");

    let first = cache
        .get_or_call(&mut sink, "judge.classify", &target, || {
            calls.set(calls.get() + 1);
            Ok(String::from("新值"))
        })
        .unwrap();
    assert!(!first.hit);
    assert_eq!(first.value, "新值");
    assert_eq!(calls.get(), 1);

    let second = cache
        .get_or_call(&mut sink, "judge.classify", &target, || {
            calls.set(calls.get() + 1);
            Ok(String::from("不该被调用"))
        })
        .unwrap();
    assert!(second.hit);
    assert_eq!(second.value, "新值");
    // 命中时 `call` 不被调用 ⇒ 出站次数不增。
    assert_eq!(calls.get(), 1);
}

/// 写入一行 `failed` 后再取必重调，且返回值不携带失败行内容。
#[test]
fn 失败行必重调() {
    let tmp = common::Tmp::new("llmcache-failed").unwrap();
    let target = parts("judge.classify");
    let key = cache_key(&target).to_hex();
    let path = write_cache(
        tmp.path(),
        &[
            header_line(),
            row_line(&key, "ok", "上一次成功的值"),
            // 同一键的失败行在后 ⇒ 内存索引 last-wins 取到它（失败行必重调）。
            row_line(&key, "failed", "上一次失败的值"),
        ],
    );
    let mut cache = Cache::open(&path).unwrap();
    let mut sink = Dummy::default();
    let calls = Cell::new(0u32);

    let got = cache
        .get_or_call(&mut sink, "judge.classify", &target, || {
            calls.set(calls.get() + 1);
            Ok(String::from("重调得到的新值"))
        })
        .unwrap();
    // 失败行必重调 ⇒ 出站次数为 1；返回值不携带失败行内容。
    assert_eq!(calls.get(), 1);
    assert!(!got.hit);
    assert_eq!(got.value, "重调得到的新值");
    assert!(!got.value.contains("上一次失败的值"));
}

/// 注入 1 行坏字节：该行跳过、其余行照常，且账上恰一条 `LlmCacheCorruptLine`。
#[test]
fn 坏行跳过并记账() {
    let tmp = common::Tmp::new("llmcache-corrupt").unwrap();
    let target = parts("judge.classify");
    let key = cache_key(&target).to_hex();
    let path = write_cache(
        tmp.path(),
        &[
            header_line(),
            row_line(&key, "ok", "缓存值"),
            String::from("{这不是合法 JSON"),
        ],
    );
    let mut cache = Cache::open(&path).unwrap();
    let mut sink = Dummy::default();
    let calls = Cell::new(0u32);

    let got = cache
        .get_or_call(&mut sink, "judge.classify", &target, || {
            calls.set(calls.get() + 1);
            Ok(String::from("不该被调用"))
        })
        .unwrap();
    // 其余行照常：好行命中 ⇒ 0 次出站。
    assert!(got.hit);
    assert_eq!(got.value, "缓存值");
    assert_eq!(calls.get(), 0);
    // 坏行恰一条降级。
    assert_eq!(sink.degrades.len(), 1);
    assert_matches!(sink.degrades[0].0, Kind::LlmCacheCorruptLine);
}

/// `reasoning_effort` / `seed` 变化必须分键，不得误命中旧回包。
#[test]
fn effort_and_seed_are_part_of_the_cache_key() {
    let tmp = common::Tmp::new("llmcache-effort-seed").unwrap();
    let path = tmp.path().join("llmcache.jsonl");
    let mut cache = Cache::open(&path).unwrap();
    let mut sink = Dummy::default();
    let calls = Cell::new(0u32);
    let base = parts("judge.classify");

    cache
        .get_or_call(&mut sink, "judge.classify", &base, || {
            calls.set(calls.get() + 1);
            Ok(String::from("base"))
        })
        .unwrap();
    assert_eq!(calls.get(), 1);

    let mut other_effort = parts("judge.classify");
    other_effort.reasoning_effort = "low".to_string();
    let effort_miss = cache
        .get_or_call(&mut sink, "judge.classify", &other_effort, || {
            calls.set(calls.get() + 1);
            Ok(String::from("effort"))
        })
        .unwrap();
    assert!(!effort_miss.hit);
    assert_eq!(effort_miss.value, "effort");

    let mut other_seed = parts("judge.classify");
    other_seed.seed = Some(3);
    let seed_miss = cache
        .get_or_call(&mut sink, "judge.classify", &other_seed, || {
            calls.set(calls.get() + 1);
            Ok(String::from("seed"))
        })
        .unwrap();
    assert!(!seed_miss.hit);
    assert_eq!(seed_miss.value, "seed");
    assert_eq!(calls.get(), 3);
}

/// 首行非 JSON ⇒ 构造期 `Err`（`Error::Config` + `Config::Syntax`）。
#[test]
fn 首行不合形即拒() {
    let tmp = common::Tmp::new("llmcache-head").unwrap();
    let path = write_cache(tmp.path(), &[String::from("不是 JSON")]);
    let err = Cache::open(&path).unwrap_err();
    assert_matches!(
        err,
        Error::Config {
            why: Config::Syntax { .. },
            ..
        }
    );
}
