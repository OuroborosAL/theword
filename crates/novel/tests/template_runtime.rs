//! 模板库运行时测试：`load(force)` 的两条路径逐字相等、缺键报 `BadTemplate`、空库返回空 / `None`
//! 而非 panic、闸裁决是纯函数。
//!
//! 取库面只有 `load(force)` 一个入口（`novel.md:228` 的逐字签名，无注入位）。为覆盖
//! 「`force` 两条路径逐字相等」「缺键报缺键名」「空库不发散」三条，本文件用**测试自建的
//! 系统临时目录**当工作目录，写入三节模板 JSON 后调用公开的 `load`——不读仓库里的任何数据、
//! 不联网、不写 `crates/`。改工作目录是进程级副作用，故全部磁盘场景收在同一个 `#[test]` 里
//! 顺序执行，并在每条场景后立刻复原。
#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::panic, reason = "测试允许 panic 断言")]

use novel::template_runtime::{self, Error};
use serde_json::json;

/// 测试用临时模板库：建 `<tmp>/templates/`、写三节 JSON、把进程工作目录切进去；`Drop` 复原并删目录。
struct Fixture {
    base: std::path::PathBuf,
    previous: std::path::PathBuf,
}

impl Fixture {
    fn new(tag: &str, sections: &[(&str, serde_json::Value)]) -> Self {
        let base = std::env::temp_dir().join(format!(
            "novel-template-runtime-{}-{tag}",
            std::process::id()
        ));
        remove(&base);
        let dir = base.join("templates");
        std::fs::create_dir_all(&dir).unwrap();
        for (name, value) in sections {
            std::fs::write(
                dir.join(format!("{name}.json")),
                serde_json::to_string(value).unwrap(),
            )
            .unwrap();
        }
        let previous = std::env::current_dir().unwrap();
        std::env::set_current_dir(&base).unwrap();
        Self { base, previous }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // 复原工作目录与删临时目录各自独立：任一步失败都不影响断言结果。
        match std::env::set_current_dir(&self.previous) {
            Ok(()) | Err(_) => {}
        }
        remove(&self.base);
    }
}

/// 删临时目录（删不掉只说明系统占用了句柄，不影响断言）。
fn remove(path: &std::path::Path) {
    match std::fs::remove_dir_all(path) {
        Ok(()) | Err(_) => {}
    }
}

/// 满键模板库（三节齐备）。
fn full_sections() -> Vec<(&'static str, serde_json::Value)> {
    vec![
        (
            "personality",
            json!({"templates": [
                {"key": "孤勇者", "archetype": "英雄", "top_defense": "压抑",
                 "defense_profile": {"压抑": 1, "升华": 2}, "n": 40,
                 "gates": [{"if": "攻击", "then": "先蓄积"}]}
            ]}),
        ),
        (
            "plot",
            json!({"templates": [
                {"signature": "启程", "shape": "上升", "entry_state": "平",
                 "exit_state": "谜面", "tension_exit": 2},
                {"signature": "对峙", "shape": "下降", "entry_state": "谜面",
                 "exit_state": "危机", "tension_exit": 4}
            ]}),
        ),
        (
            "world",
            json!({"templates": {"都市/2024": {"气压": 1}, "都市/1999": {"气压": 2}}}),
        ),
    ]
}

/// 磁盘取库面：`force` 两条路径逐字相等、三节都可取；缺键报缺键名；空库给空 / `None` 不 panic。
#[test]
fn library_loads_deterministically() {
    // ① 满键库：`force` 两条路径逐字相等；三节各取一条。
    let full = Fixture::new("full", &full_sections());
    assert_eq!(
        template_runtime::load(true).unwrap(),
        template_runtime::load(false).unwrap()
    );
    assert!(template_runtime::available());

    let persona = template_runtime::pick_personality("英雄", "压抑", Some(&json!({"资产": 7})));
    assert_eq!(persona["jung"]["archetype"], json!("英雄"));
    assert_eq!(persona["book_delta"], json!({"资产": 7}));

    let plot = template_runtime::pick_plot("下降").unwrap();
    assert_eq!(plot["signature"], json!("对峙"));
    let world = template_runtime::pick_world("都市", "2024").unwrap();
    assert_eq!(world["气压"], json!(1));
    drop(full);

    // ② 缺 `templates` 键的那一节 ⇒ `BadTemplate { key: "<节名>.templates" }`。
    let broken = Fixture::new(
        "broken",
        &[
            ("personality", json!({"templates": []})),
            ("plot", json!({"templates_by_shape": []})),
            ("world", json!({"templates": {}})),
        ],
    );
    match template_runtime::load(false) {
        Err(Error::BadTemplate { key }) => assert_eq!(key, "plot.templates"),
        Ok(value) => panic!("缺 templates 键应报 BadTemplate，实际: {value}"),
    }
    drop(broken);

    // ③ 缺整节文件 ⇒ `BadTemplate { key: <缺的节名> }`。
    let partial = Fixture::new(
        "partial",
        &[
            ("personality", json!({"templates": []})),
            ("world", json!({"templates": {}})),
        ],
    );
    match template_runtime::load(true) {
        Err(Error::BadTemplate { key }) => assert_eq!(key, "plot"),
        Ok(value) => panic!("缺节应报 BadTemplate，实际: {value}"),
    }
    drop(partial);

    // ④ 空库：不发散匹配、不 panic，给空 / None。
    let empty = Fixture::new(
        "empty",
        &[
            ("personality", json!({"templates": []})),
            ("plot", json!({"templates": []})),
            ("world", json!({"templates": {}})),
        ],
    );
    assert!(!template_runtime::available());
    assert_eq!(
        template_runtime::pick_personality("英雄", "压抑", None),
        serde_json::Value::Null
    );
    assert!(template_runtime::pick_plot("上升").is_none());
    assert!(template_runtime::pick_world("都市", "2024").is_none());
    drop(empty);
}

/// 闸裁决：三条判定各报一条违例；条件满足时 `passed` 为真；同一入参两次逐字相等。
#[test]
fn action_gate_verdicts() {
    let persona = json!({"gates": [
        {"if": "攻击", "then": "先蓄积"},
        {"if": "亲密", "then": "先信任"},
        {"if": "自省", "then": "先受挫"}
    ]});
    let cold = json!({"accumulation": 0.1, "provoked": false,
                      "trust_events": 0, "narcissistic_blow": false});
    let verdict = template_runtime::validate_action(&persona, "出手攻击", &cold);
    assert_eq!(verdict["passed"], json!(false));
    assert_eq!(verdict["violations"].as_array().map(Vec::len), Some(1));
    assert_eq!(
        verdict,
        template_runtime::validate_action(&persona, "出手攻击", &cold)
    );

    let intimacy = template_runtime::validate_action(&persona, "坦白求助", &cold);
    assert_eq!(intimacy["violations"].as_array().map(Vec::len), Some(1));

    let warm = json!({"accumulation": 0.9, "provoked": true,
                      "trust_events": 3, "narcissistic_blow": true});
    let passed = template_runtime::validate_action(&persona, "出手攻击并坦白并道歉", &warm);
    assert_eq!(passed["passed"], json!(true));
    assert_eq!(passed["violations"], json!([]));
}

/// 闸的空面：persona 无 `gates` 时恒通过（不假装判过，也不误报）。
#[test]
fn action_gate_without_gates_passes() {
    let verdict = template_runtime::validate_action(&json!({}), "动手攻击", &json!({}));
    assert_eq!(verdict["passed"], json!(true));
    assert_eq!(verdict["violations"], json!([]));
}
