//! 公开写面的可见性判据：外部 crate 只能经 `kernel::store::Store` 的三口写与三个句柄口。
//!
//! ## 本用例的判据口径（登记，不静默）
//!
//! 规格 §4.3 要求「组件的同名方法降为 `pub(crate)`」，而「同名」的范围由规格 §3
//! `lib.rs` 的口径注落定为：**组件方法名与 crate 根 `Store` 的公开写口逐字同名者**。
//! 逐条处置（依据见该口径注）：
//!
//! 1. `atomlog::Log::append_edge`（∥ `Store::append_edge`）→ **`pub(crate)`**：无经规格
//!    授权的直接调用方，外部 crate 写边只经 crate 根聚合体的 `append_edge`（同闸）。
//! 2. `state::Store::write_entry`（∥ `Store::write_entry`）→ **保持 `pub`**：它是写口三
//!    本体（规格 §1.6 登记的 `Store::write_entry`），也是句柄口 `state_mut()` 的落笔面
//!    （规格 §3 `lib.rs`）——降 `pub(crate)` 会让句柄口 `state_mut()` 对外不可落笔。
//!    **外部 crate 的状态写口唯一入口是 crate 根的 `Store::write_entry`**：`world_mech`
//!    §3「agents.rs」/「economy.rs」的 needs/anxiety 写口（形参 `&mut kernel::store::Store<S>`）
//!    与 `world_asm` §3「engine.rs」T4.3 的 clock 同步都经 crate 根写口，不直接持组件
//!    `state::Store` 落状态（红项「E 导出面可见性越权」条的闭口）。
//! 3. 组件上其余写方法（`append` / `append_durable` / `save` / `load_latest` 等）**不**与
//!    crate 根写口同名，保持 `pub`（句柄落笔面与 `world_mech` / `world_asm` 的合法调用面）。
//!
//! 本用例据此逐条断言：
//!
//! 1. crate 根零通配再导出（禁 `pub use <module>::*`）；
//! 2. crate 根的再导出清单里**没有**任何组件写口类型（`Log` / `state::Store` /
//!    `Checkpointer` / `Report`），即根路径上不存在第二条写入口；
//! 3. crate 根的 `pub` 类型恰为 `Error` / `Why` / `Snap` / `Store`，`pub fn` 恰为聚合体的
//!    `new` + 四个写口 + 三个句柄口（八条）—— 外部 crate 在根路径上只拿得到 `Store` 这一个
//!    写面；
//! 4. 同名方法不是 `pub`：`atomlog::Log::append_edge` 是 `pub(crate)`；口径注留白的
//!    `state::Store::write_entry` 保持 `pub`；
//! 5. 句柄口与三写口**同闸**：经 `atoms_mut` / `events_mut` / `state_mut` 写入后，两条路的
//!    流件行数 / `aid` / `Entry.last_aid` 逐键相等；
//! 6. 功能面：外部 crate 经 `Store` 的四条方法各写一次都成功，回执类型与规格逐项相符
//!    （原子 → `u64` aid、边 → `()`、事件 → `i64` eid、状态 → `Entry`）。
//!
//! 全部在临时目录内做：不触网、不触真实 run 目录。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fs;
use std::path::{Path, PathBuf};

use kernel::schema::model::{Atom, Edge, Entry, Event, When};
use kernel::store::Store;
use kernel::store::checkpoint::{Checkpointer, Registry, Spec};
use serde_json::Value;
use support::assert_matches;

/// 被快照的聚合类型（本用例不存快照，`S` 只用来实例化 `Store<S>`；取单元类型免构造）。
type World = ();

/// `src/lib.rs` 的源码（crate 根的公开面判据都从它读）。
fn lib_source() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("src").join("store").join("mod.rs");
    fs::read_to_string(path).unwrap()
}

/// 组件源码（同名方法的可见性判据从它读）。
fn component_source(name: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join("src").join("store").join(name);
    fs::read_to_string(path).unwrap()
}

/// 源码里每条 `pub use` 语句（按 `;` 收尾归一成一行）。
fn pub_uses(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut in_use = false;
    for line in source.lines() {
        let trimmed = line.trim();
        if !in_use {
            if !trimmed.starts_with("pub use ") {
                continue;
            }
            in_use = true;
            current.clear();
        }
        current.push_str(trimmed);
        if trimmed.ends_with(';') {
            out.push(std::mem::take(&mut current));
            in_use = false;
        }
    }
    out
}

/// 源码里所有 `pub fn <name>` 的名字（按出现序）。
fn pub_fns(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("pub fn ") else {
            continue;
        };
        let name: String = rest
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
            .collect();
        if !name.is_empty() {
            out.push(name);
        }
    }
    out
}

/// 源码里所有 `pub struct <name>` / `pub enum <name>` 的名字（按出现序）。
fn pub_types(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        for keyword in ["pub struct ", "pub enum "] {
            let Some(rest) = trimmed.strip_prefix(keyword) else {
                continue;
            };
            let name: String = rest
                .chars()
                .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_')
                .collect();
            if !name.is_empty() {
                out.push(name);
            }
        }
    }
    out
}

/// 唯一临时目录（写口功能面落盘处；绝对路径，流件组件不设目录闸）。
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!(
        "kernel-store-ports-vis-{tag}-{}-{stamp}",
        std::process::id()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 快照器目录：须过 L1 四闸（相对、无 `..`、不越出当前工作目录）。
fn checkpoint_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    PathBuf::from(format!(
        "ks-ports-vis-chk-{tag}-{}-{stamp}",
        std::process::id()
    ))
}

/// 开聚合体：分区注册表只注册 `clock` 一个分区（本用例不存快照，注册面只为构造快照器）。
fn open_store(dir: &Path, checkpoint: PathBuf) -> Store<World> {
    let mut registry: Registry<World> = Registry::new();
    registry
        .register(Spec {
            name: "clock",
            to_state: Box::new(|_world: &World| Ok(serde_json::json!({ "clock": 0 }))),
            from_state: Box::new(|_world: &mut World, _value: Value| Ok(())),
        })
        .unwrap();
    let checkpointer = Checkpointer::new(registry, checkpoint).unwrap();
    Store::new(dir, 64, checkpointer).unwrap()
}

/// 流件的数据行（剔掉头行；头行带 `rec` 键）。
fn data_rows(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap();
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .filter(|value| value.get("rec").is_none())
        .collect()
}

/// 一个合法原子（`type` 取 `Type::Fact` 的落盘串）。
fn atom_row(text: &str) -> Atom {
    Atom {
        aid: 0,
        kind: kernel::schema::consts::Type::Fact.as_str().to_string(),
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

/// 一个合法事件（`kind` 取 `Axis::Act` 的落盘串）。
fn event_row() -> Event {
    Event {
        eid: 0,
        kind: kernel::schema::consts::Axis::Act.as_str().to_string(),
        who: vec!["tester".to_string()],
        when: When {
            turn: 0,
            hour: Some(8.0),
            tick: 0,
            day: None,
        },
        r#where: String::new(),
        text: "一件事".to_string(),
        cause_eid: None,
        successors: Vec::new(),
        dependencies: Vec::new(),
        is_major: Some(false),
        death: Some(false),
    }
}

/// 一条合法边（端点取已发到的 aid 1 与 2）。
fn edge_row() -> Edge {
    Edge {
        src: 1,
        dst: 2,
        rel: kernel::schema::consts::Bond::About.as_str().to_string(),
        conf: 0.5,
    }
}

#[test]
fn crate_根零通配再导出() {
    let source = lib_source();
    let uses = pub_uses(&source);
    assert!(!uses.is_empty(), "crate 根应有显式再导出清单");
    for line in &uses {
        assert!(
            !line.contains("::*"),
            "禁通配再导出（`pub use <module>::*`）：{line}"
        );
    }
}

#[test]
fn crate_根的再导出清单不含组件写口类型() {
    let source = lib_source();
    let uses = pub_uses(&source);
    // 组件里带写方法（或与根上 Store 同名）的类型一律不在根上再导出：
    // 它们只走模块路径 `kernel::store::<module>::<name>`，根路径上的写面只有 `Store`。
    for line in &uses {
        for forbidden in [
            "atomlog::Log",
            "eventlog::Log",
            "state::Store",
            "::Checkpointer",
            "::Report",
        ] {
            assert!(
                !line.contains(forbidden),
                "根上不得再导出组件写口类型（{forbidden}）：{line}"
            );
        }
    }
    // 反向确认：清单确实非空且覆盖了公开能力面的项（防空转）。
    assert!(
        uses.iter().any(|line| line.contains("export_pack")),
        "再导出清单应含 pack_export::export_pack"
    );
    assert!(
        uses.iter().any(|line| line.contains("scan_run_dir")),
        "再导出清单应含 diagnostics::scan_run_dir"
    );
}

#[test]
fn crate_根的_pub_类型与_pub_函数恰为契约面() {
    let source = lib_source();
    let mut types = pub_types(&source);
    types.sort();
    assert_eq!(
        types,
        vec![
            "Error".to_string(),
            "Snap".to_string(),
            "Store".to_string(),
            "Why".to_string()
        ],
        "crate 根的 pub 类型应恰为 Error / Snap / Store / Why"
    );

    let mut fns = pub_fns(&source);
    fns.sort();
    assert_eq!(
        fns,
        vec![
            "append_atom".to_string(),
            "append_edge".to_string(),
            "append_event".to_string(),
            "atoms_mut".to_string(),
            "checkpoint_mut".to_string(),
            "events_mut".to_string(),
            "new".to_string(),
            "state_mut".to_string(),
            "write_entry".to_string()
        ],
        "crate 根的 pub fn 应恰为聚合体的 new + 四个写口 + 三个句柄口 + checkpoint 读口"
    );
}

#[test]
fn 同名方法不是_pub_写边只经聚合体() {
    // 同名范围（规格 §3 lib.rs 口径注）：组件方法名与 crate 根写口逐字同名者。
    let atomlog = component_source("atomlog.rs");
    assert!(
        !atomlog.contains("pub fn append_edge"),
        "atomlog::Log::append_edge 与 crate 根 Store::append_edge 同名，应降 pub(crate)"
    );
    assert!(
        atomlog.contains("pub(crate) fn append_edge"),
        "atomlog::Log::append_edge 应声明为 pub(crate)"
    );

    // 口径注留白项：写口三本体保持 pub（句柄落笔面；外部 crate 的状态写口经 crate 根写口）。
    let state = component_source("state.rs");
    assert!(
        state.contains("pub fn write_entry"),
        "state::Store::write_entry 是写口三本体，按口径注保持 pub"
    );
}

#[test]
fn 句柄写入与直写三口_行数_aid_与_last_aid_逐键相等() {
    let dir_direct = temp_dir("gate-direct");
    let chk_direct = checkpoint_dir("gate-direct");
    let mut direct = open_store(&dir_direct, chk_direct.clone());

    // 直写路：crate 根的三个写口。
    let direct_aid_first = direct.append_atom(&atom_row("甲")).unwrap();
    let direct_aid_second = direct.append_atom(&atom_row("乙")).unwrap();
    let direct_eid = direct.append_event(&event_row()).unwrap();
    let direct_entry = direct
        .write_entry("键", &serde_json::json!(1), "tester")
        .unwrap();

    // 句柄路：三个组件句柄口（落笔仍走组件自身的写方法）。
    let dir_handle = temp_dir("gate-handle");
    let chk_handle = checkpoint_dir("gate-handle");
    let mut handle = open_store(&dir_handle, chk_handle.clone());
    handle.atoms_mut().append(&atom_row("甲")).unwrap();
    handle.atoms_mut().append(&atom_row("乙")).unwrap();
    let handle_eid = handle.events_mut().append(&event_row()).unwrap();
    let handle_entry = handle
        .state_mut()
        .write_entry("键", &serde_json::json!(1), "tester")
        .unwrap();

    // aid 逐键相等：句柄路不返回回执号，从流件行面读回（发号计数器唯一，两路同号）。
    let direct_atoms = data_rows(&dir_direct.join("atoms.jsonl"));
    let handle_atoms = data_rows(&dir_handle.join("atoms.jsonl"));
    assert_eq!(
        handle_atoms.len(),
        direct_atoms.len(),
        "句柄路与直写路的原子流件行数相等"
    );
    assert_eq!(
        handle_atoms, direct_atoms,
        "句柄路与直写路的原子流件逐行相等（含 aid 与状态原子）"
    );
    let direct_aids: Vec<i64> = direct_atoms
        .iter()
        .filter_map(|row| row.get("aid").and_then(Value::as_i64))
        .collect();
    let handle_aids: Vec<i64> = handle_atoms
        .iter()
        .filter_map(|row| row.get("aid").and_then(Value::as_i64))
        .collect();
    assert_eq!(handle_aids, direct_aids, "句柄路与直写路的 aid 逐键相等");
    assert_eq!(
        direct_aids.first().copied(),
        Some(i64::try_from(direct_aid_first).unwrap()),
        "直写路的首个 aid 与流件行面一致"
    );
    assert_eq!(
        direct_aids.get(1).copied(),
        Some(i64::try_from(direct_aid_second).unwrap()),
        "直写路的次个 aid 与流件行面一致"
    );

    // 事件流件行数与 eid 逐键相等。
    let direct_events = data_rows(&dir_direct.join("events.jsonl"));
    let handle_events = data_rows(&dir_handle.join("events.jsonl"));
    assert_eq!(handle_events.len(), direct_events.len(), "事件流件行数相等");
    assert_eq!(handle_events, direct_events, "事件流件逐行相等");
    assert_eq!(handle_eid, direct_eid, "句柄路与直写路的 eid 相等");

    // 状态回执：rev 与 last_aid 逐键相等（last_aid 指向刚写的那条状态原子）。
    assert_eq!(handle_entry.rev, direct_entry.rev, "状态回执的 rev 相等");
    assert_eq!(
        handle_entry.last_aid, direct_entry.last_aid,
        "状态回执的 last_aid 相等"
    );
    assert_eq!(
        handle_entry.etype, direct_entry.etype,
        "状态回执的 etype 相等"
    );
    assert_eq!(
        handle_entry.value, direct_entry.value,
        "状态回执的 value 相等"
    );
    assert!(
        direct_entry.last_aid.is_some(),
        "状态回执的 last_aid 指向已落盘的状态原子"
    );

    // 边：同名方法降 pub(crate) 后，外部 crate 写边只经 crate 根写口一。
    direct.append_edge(&edge_row()).unwrap();
    let edges = data_rows(&dir_direct.join("edges.jsonl"));
    assert_eq!(edges.len(), 1, "经 crate 根写口写边成功");

    // Windows 上打开着的流件句柄会挡住目录删除：先放掉聚合体再清目录。
    drop(direct);
    drop(handle);
    assert!(
        fs::remove_dir_all(&dir_direct).is_ok(),
        "临时目录应可删除：{dir_direct:?}"
    );
    assert!(
        fs::remove_dir_all(&dir_handle).is_ok(),
        "临时目录应可删除：{dir_handle:?}"
    );
    assert!(
        fs::remove_dir_all(&chk_direct).is_ok(),
        "快照目录应可删除：{chk_direct:?}"
    );
    assert!(
        fs::remove_dir_all(&chk_handle).is_ok(),
        "快照目录应可删除：{chk_handle:?}"
    );
}

#[test]
fn 外部_crate_经聚合体四条方法各写一次都成功() {
    let dir = temp_dir("ports");
    let chk = checkpoint_dir("ports");

    let mut store = open_store(&dir, chk.clone());

    // 写口一之一：原子 → `u64` 的 aid（两个原子给边一对合法端点）。
    let first: u64 = store.append_atom(&atom_row("甲")).unwrap();
    let second: u64 = store.append_atom(&atom_row("乙")).unwrap();
    assert_eq!(first, 1);
    assert_eq!(second, 2);

    // 写口一之二：边 → `()`（以匹配断言钉住 `Ok` 载荷是单元）。
    assert_matches!(store.append_edge(&edge_row()), Ok(()));

    // 写口二：事件 → `i64` 的 eid。
    let eid: i64 = store.append_event(&event_row()).unwrap();
    assert_eq!(eid, 1);

    // 写口三：状态 → `Entry`。
    let entry: Entry = store
        .write_entry("键", &serde_json::json!(1), "tester")
        .unwrap();
    assert_eq!(entry.rev, 1);
    assert_eq!(entry.etype, "scalar");

    // Windows 上打开着的流件句柄会挡住目录删除：先放掉聚合体再清目录。
    drop(store);
    let removed_data = fs::remove_dir_all(&dir);
    let removed_checkpoint = fs::remove_dir_all(&chk);
    assert!(removed_data.is_ok(), "临时目录应可删除：{dir:?}");
    assert!(removed_checkpoint.is_ok(), "快照目录应可删除：{chk:?}");
}
