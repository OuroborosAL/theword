//! 三个公开写口的跨面自洽判据：一次 `append_event` 后三流件行数与回执 `eid` / `aid` 自洽；
//! 写状态后 `state.json` 的 `entries` 与内存面逐键相等、`Entry.last_aid` 指向刚写的那条状态原子；
//! 依赖图上 `decon` / `narrative_*`（及 `novel`）不含 `kernel_store`。
//!
//! 口径：
//! - 写口只经 `kernel_store::Store` 取（不直接调组件的写方法）；组件由聚合体在构造期开出。
//! - 行数按**数据行**计：流件首行可能是头行（`{"rec":"stream",...}`），本用例按「无 `rec`
//!   键即数据行」剔除，不硬编码头行的存在与否。
//! - 状态面「内存面」由**重开**的 `state::Store` 提供（它按 `state.json` 重建 `entries`）；
//!   `kernel_store::Store` 按规格不外露状态面访问口，故重开是同口径的读取方式。
//! - 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::path::{Path, PathBuf};
use std::sync::Arc;

use kernel_schema::model::{Atom, Edge, Event, When};
use kernel_store::checkpoint::{Checkpointer, Registry, Spec};
use kernel_store::{Store, atomlog, state};
use serde_json::{Value, json};
use support::assert_matches;

/// 被快照的聚合类型：本用例只走「构造快照器」这一步（不存 / 不载快照），故取单元类型
/// `()`；`Store<S>` 与 `Checkpointer<S>` 只需一个类型参数。
type World = ();

/// 唯一临时目录（流件 / 状态面落盘处；绝对路径，本 crate 的流件组件不设目录闸）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let pid = std::process::id();
    let dir = std::env::temp_dir().join(format!("kernel-store-write-ports-{tag}-{pid}-{stamp}"));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// 快照器专用目录：`Checkpointer::new` 的目录须过 L1 四闸（相对、无 `..`、realpath 不越出
/// 当前工作目录），故取当前工作目录下的相对名（测试进程的 cwd 是 crate 根）。
fn checkpoint_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let pid = std::process::id();
    PathBuf::from(format!("ks-write-ports-chk-{tag}-{pid}-{stamp}"))
}

/// 开聚合体：分区注册表只注册 `clock` 一个分区（本用例不存快照，注册面只为构造快照器）。
fn open_store(dir: &Path, checkpoint: PathBuf) -> (Store<World>, PathBuf) {
    let mut registry: Registry<World> = Registry::new();
    registry
        .register(Spec {
            name: "clock",
            to_state: Box::new(|_world: &World| Ok(json!({ "clock": 0 }))),
            from_state: Box::new(|_world: &mut World, _value: Value| Ok(())),
        })
        .unwrap();
    let checkpointer = Checkpointer::new(registry, checkpoint.clone()).unwrap();
    let store = Store::new(dir, 64, checkpointer).unwrap();
    (store, checkpoint)
}

/// 清理临时目录（调用前须先放掉所有持有句柄的组件，否则 Windows 上删不掉）。
fn cleanup(dir: &Path) {
    assert!(
        std::fs::remove_dir_all(dir).is_ok(),
        "临时目录应可删除：{dir:?}"
    );
}

/// 流件的数据行（剔除空行与头行）：每行一个 JSON 值。
fn data_rows(path: &Path) -> Vec<Value> {
    let text = std::fs::read_to_string(path).unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|value| value.get("rec").is_none())
        .collect()
}

/// 一个合法原子（`type` 取 `Type::Fact` 的落盘串）。
fn atom(text: &str) -> Atom {
    Atom {
        aid: 0,
        kind: kernel_schema::consts::Type::Fact.as_str().to_string(),
        who: "tester".to_string(),
        when: When {
            turn: 0,
            hour: Some(8.0),
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        content: text.to_string(),
        prev: None,
        evidence: Vec::new(),
        tags: Vec::new(),
    }
}

/// 一个合法事件（`kind` 取 `Axis::Act` 的落盘串；`death` 与 `kind` 推论一致）。
fn event(text: &str) -> Event {
    Event {
        eid: 0,
        kind: kernel_schema::consts::Axis::Act.as_str().to_string(),
        who: vec!["tester".to_string()],
        when: When {
            turn: 0,
            hour: Some(8.0),
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        text: text.to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

#[test]
fn 一次_append_event_后三流件行数与回执_eid_aid_自洽() {
    let dir = temp_dir("event");
    let (mut store, chk) = open_store(&dir, checkpoint_dir("event"));

    // 先落两个原子：给边一个合法端点对，并让写口一的回执 aid 可判（1、2）。
    let first = store.append_atom(&atom("甲")).unwrap();
    let second = store.append_atom(&atom("乙")).unwrap();
    assert_eq!(first, 1);
    assert_eq!(second, 2);

    // 写口一之二：边（起点 / 终点都在账）。
    store
        .append_edge(&Edge {
            src: 1,
            dst: 2,
            rel: kernel_schema::consts::Bond::About.as_str().to_string(),
            conf: 0.5,
        })
        .unwrap();

    // 写口二：事件。
    let eid = store.append_event(&event("第一件事")).unwrap();
    assert_eq!(eid, 1);

    // 三文件行数与回执自洽：atoms 恰两个原子（事件轴不附带落原子，§1.7 口径注 7）、
    // edges 恰一条边、events 恰一条事件；回执号即落盘号。
    let atoms = data_rows(&dir.join("atoms.jsonl"));
    let edges = data_rows(&dir.join("edges.jsonl"));
    let events = data_rows(&dir.join("events.jsonl"));
    assert_eq!(atoms.len(), 2, "原子流件应恰两行数据行：{atoms:?}");
    assert_eq!(edges.len(), 1, "边流件应恰一行数据行：{edges:?}");
    assert_eq!(events.len(), 1, "事件流件应恰一行数据行：{events:?}");
    let first_row = atoms.first().unwrap();
    let second_row = atoms.get(1).unwrap();
    assert_eq!(first_row.get("aid"), Some(&json!(first)));
    assert_eq!(second_row.get("aid"), Some(&json!(second)));
    let edge_row = edges.first().unwrap();
    assert_eq!(edge_row.get("src"), Some(&json!(1)));
    assert_eq!(edge_row.get("dst"), Some(&json!(2)));
    assert_eq!(events.first().unwrap().get("eid"), Some(&json!(eid)));

    // Windows 上打开着的流件句柄会挡住目录删除：先放掉聚合体再清目录。
    drop(store);
    cleanup(&dir);
    cleanup(&chk);
}

#[test]
fn 写状态后_state_json_与内存面逐键相等且_last_aid_指向状态原子() {
    let dir = temp_dir("state");
    let (mut store, chk) = open_store(&dir, checkpoint_dir("state"));

    // 先落一个普通原子，让状态原子的 aid 不等于 1（证明 last_aid 是发到的那一号）。
    assert_eq!(store.append_atom(&atom("前序")).unwrap(), 1);

    let entry = store.write_entry("天气", &json!("晴"), "tester").unwrap();
    assert_eq!(entry.etype, "scalar");
    assert_eq!(entry.rev, 1);
    assert_matches!(entry.last_aid, Some(_));

    // 状态原子确实落在 atoms 流件里，且 `last_aid` 指向它（type / who / aid 三面）。
    let atoms = data_rows(&dir.join("atoms.jsonl"));
    assert_eq!(atoms.len(), 2, "状态原子应进原子流件：{atoms:?}");
    let state_atom = atoms.get(1).unwrap();
    assert_eq!(state_atom.get("type"), Some(&json!("state")));
    assert_eq!(state_atom.get("who"), Some(&json!("tester")));
    let written_aid = state_atom.get("aid").and_then(Value::as_i64);
    assert_eq!(entry.last_aid, written_aid);

    // 落盘面：state.json 的 entries 与「重开的状态仓」逐键相等。
    let text = std::fs::read_to_string(dir.join("state.json")).unwrap();
    let on_disk: Value = serde_json::from_str(&text).unwrap();
    let disk_entries = on_disk.get("entries").unwrap().as_object().unwrap();

    let stream = Arc::new(atomlog::Stream::open(&dir).unwrap());
    let reopened = state::Store::open(&dir, stream).unwrap();
    let memory = reopened.state().entries.clone();
    assert_eq!(disk_entries.len(), memory.len());
    for (key, disk_entry) in disk_entries {
        let memory_entry = memory.get(key).unwrap();
        assert_eq!(disk_entry.get("etype"), Some(&json!(memory_entry.etype)));
        assert_eq!(disk_entry.get("rev"), Some(&json!(memory_entry.rev)));
        assert_eq!(
            disk_entry.get("last_aid"),
            Some(&json!(memory_entry.last_aid))
        );
        assert_eq!(disk_entry.get("value"), Some(&memory_entry.value));
    }

    // 读面：重开后的 `read` 与回执同键同值（缺键返回 None，不返回默认表）。
    let read_back = reopened.read("天气").unwrap();
    assert_eq!(read_back.rev, entry.rev);
    assert_eq!(read_back.last_aid, entry.last_aid);
    assert!(reopened.read("不存在").is_none());

    // Windows 上打开着的流件句柄会挡住目录删除：先放掉所有持有者再清目录。
    drop(reopened);
    drop(store);
    cleanup(&dir);
    cleanup(&chk);
}

#[test]
fn 依赖图里_叙事侧与解构链不含_kernel_store() {
    // 判据：`cargo metadata --no-deps` 显示 `decon` / `narrative_*`（以及 `novel`）的依赖集
    // 不含 `kernel_store` —— 写口类型不可命名，缺这条依赖就写不出 `let mut store: Store`。
    // 这些 crate 尚未落地时本判据为空集通过；`kernel_store` 自身必须出现在成员里（防空转）。
    //
    // 口径：不读环境变量（`rg 'std::env::var' rewrite/crates/` 的命中集合只许 `app/src/config.rs`），
    // 直接用 PATH 上的 `cargo`；`--no-deps` 不解析外部依赖，不触网。
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let output = std::process::Command::new("cargo")
        .args([
            "metadata",
            "--no-deps",
            "--format-version",
            "1",
            "--manifest-path",
        ])
        .arg(&manifest)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "cargo metadata 失败：{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let meta: Value = serde_json::from_slice(&output.stdout).unwrap();
    let packages = meta.get("packages").unwrap().as_array().unwrap();

    let mut saw_self = false;
    for package in packages {
        let name = package
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if name == "kernel_store" {
            saw_self = true;
            continue;
        }
        let forbidden = name == "decon" || name == "novel" || name.starts_with("narrative_");
        if !forbidden {
            continue;
        }
        let deps: Vec<&str> = package
            .get("dependencies")
            .and_then(Value::as_array)
            .map(|deps| {
                deps.iter()
                    .filter_map(|dep| dep.get("name").and_then(Value::as_str))
                    .collect()
            })
            .unwrap_or_default();
        assert!(
            !deps.contains(&"kernel_store"),
            "{name} 的依赖集不得含 kernel_store（写口类型不可命名）：{deps:?}"
        );
    }
    assert!(saw_self, "cargo metadata 的成员里应含 kernel_store");
}
