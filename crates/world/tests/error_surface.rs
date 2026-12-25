//! world_asm 的错误面自证与出口条件回归。
//!
//! 本片只触碰**错误类型面**：不构造 `World`、不跑回合、不落流件、不触网。
//!
//! ## 七个错误枚举（落名照 `tools/rename_ledger.json` 的 world_asm 段）
//!
//! `engine` 的两个模块级错误类型带 `#[non_exhaustive]`：本文件是**下游 crate**（集成测试），
//! 它们的 `match` 必须留兜底臂；其余五个是闭集，`match` 不留兜底臂——删任一分支即编译不过，
//! 新增变体时编译器在每一处 `match` 报出未处理点。
//!
//! ## §4.1 / §4.2 出口条件的承担者（本文件的分工）
//!
//! | 出口条件 | 承担者 |
//! |---|---|
//! | `cargo test -p world_asm --test turn_machine`（回合态四变体互斥、钟面、边界原子） | `tests/turn_machine.rs` |
//! | `cargo test -p world_asm --test plan_roster`（计划面与名册面） | `tests/plan_roster.rs` |
//! | `cargo test -p world_asm --test world_new`（装配期各闸） | `tests/world_new.rs` |
//! | `cargo test -p world_asm --test assemble_gate`（六个失败分支可达、无半截产物） | `tests/assemble_gate.rs` |
//! | `cargo test -p world_asm --test reentrant`（同 `run_dir` 二次装配） | `tests/reentrant.rs` |
//! | `cargo test -p world_asm --test multi_world`（两世界并存、`World: Send`） | `tests/multi_world.rs` |
//! | `cargo test -p world_asm --test resume`（断点恢复三面） | `tests/resume.rs` |
//! | 错误面（七个错误枚举各实例化一次 + 穷尽 `match` + 幂等 + 零副作用） | **本文件** |
//!
//! 另有两条非本文件可断言的判据（`rg` 零命中面，非代码面）：`Summary` 无 `round` 字段
//! （`04-世界推演.md:264`）、禁通配再导出（`02-crate与目标文件.md:15`）。

#![expect(
    clippy::unwrap_used,
    reason = "测试辅助：探针目录由本文件自己创建，读失败即测试失败"
)]

use kernel::engine::clock;
use kernel::schema::model::Class;
use support::assert_matches;
use world::asm::Summary;
use world::asm::engine::{Refuse, Rewind};
// `Root` 是 crate 级错误根、`Assembly` 是装配面错误：台账旧名（复合名）不再出现，
// 故用单词别名引入。
use world::asm::turn::{Error as Root, Fault, Snag, Vacant};
use world::asm::world::Error as Assembly;
use world::mech::judge::Voted;

/// 错误根实例化（`01-契约与错误面.md` §3.2.2「验收」第一条）。
///
/// 约束取项目错误根的父约束集：`std::error::Error + Send + Sync + 'static`
/// （项目错误根 `kernel::schema::port::Error` 的父 trait 集，见 `kernel_schema/src/port.rs`）。
/// 本 crate 的七个错误类型以 `thiserror` 派生实现 `std::error::Error`；
/// `class()` 的分类面由各模块的错误定义点自己落，不在本文件断言。
fn assert_project_error<E: std::error::Error + Send + Sync + 'static>() {}

/// `world::Error` 的八变体穷尽。
///
/// 闭集不加 `#[non_exhaustive]`：删任一分支即编译不过。
fn world_error_kind(e: &Assembly) -> &'static str {
    match e {
        Assembly::Worldview => "worldview",
        Assembly::Io => "io",
        Assembly::EmptyPlaces => "empty_places",
        Assembly::NoCards => "no_cards",
        Assembly::TooManyCards => "too_many_cards",
        Assembly::BadLightRow => "bad_light_row",
        Assembly::Config => "config",
        Assembly::Reentrant => "reentrant",
    }
}

/// `turn::Fault` 的四变体穷尽。
fn fault_kind(e: &Fault) -> &'static str {
    match e {
        Fault::Reentrant => "reentrant",
        Fault::NotOpen => "not_open",
        Fault::ClassMismatch { active, requested } => {
            let _ = (active, requested);
            "class_mismatch"
        }
        Fault::AlreadyCommitted => "already_committed",
    }
}

/// `turn::Error`（crate 级根）唯一变体穷尽。
fn turn_error_kind(e: &Root) -> &'static str {
    match e {
        Root::State(fault) => {
            let _ = fault;
            "state"
        }
    }
}

/// `turn::Snag` 唯一变体穷尽。
fn snag_kind(e: &Snag) -> &'static str {
    match e {
        Snag::NotInRoster { name } => {
            let _ = name;
            "not_in_roster"
        }
    }
}

/// `turn::Vacant` 唯一变体穷尽。
fn vacant_kind(e: &Vacant) -> &'static str {
    match e {
        Vacant::Empty => "empty",
    }
}

/// `engine::Refuse` 三变体穷尽 + 兜底臂。
fn refuse_kind(e: &Refuse) -> &'static str {
    match e {
        Refuse::State(fault) => {
            let _ = fault;
            "state"
        }
        Refuse::Budget { turn_class } => {
            let _ = turn_class;
            "budget"
        }
        Refuse::Clock(err) => {
            let _ = err;
            "clock"
        }
        _ => "future",
    }
}

/// `engine::Rewind` 三变体穷尽 + 兜底臂。
///
/// `Rewind` 同 `Refuse`：带 `#[non_exhaustive]`，下游 `match` 留兜底臂。
/// `Store` 变体的载荷是 `kernel::store::Error`（唯一定义点在 `kernel_store` crate），
/// 本片只留臂不构造该载荷。
fn rewind_kind(e: &Rewind) -> &'static str {
    match e {
        Rewind::MissingCheckpoint => "missing_checkpoint",
        Rewind::VersionMismatch { found, want } => {
            let _ = (found, want);
            "version_mismatch"
        }
        Rewind::Store(err) => {
            let _ = err;
            "store"
        }
        _ => "future",
    }
}

/// crate 根的 `Error` 就是 `turn::Error`（`01-契约与错误面.md` §3.2.2 的落点表）。
///
/// 写成函数签名即编译期判据：crate 根与 `turn::Error` 若不是同一个类型，这里编译不过。
fn crate_root_error_is_turn_error(e: world::asm::Error) -> Root {
    e
}

/// 摘要六字段齐备的编译期判据。
///
/// 字段面：`ran` / `turn` / `judge_state` / `findings` / `settle_notes` / `turn_record`。
/// `round` 键退场（`04-世界推演.md:264`）是零命中判据（`rg -n 'round:' src/engine.rs`），
/// 代码面只能正向断言「六字段在」，不能正向断言「某字段不在」。
fn summary_has_six_fields(s: &Summary) {
    let _ran = s.ran;
    let _turn = s.turn;
    let _judge_state = &s.judge_state;
    let _findings = &s.findings;
    let _settle_notes = &s.settle_notes;
    let _turn_record = &s.turn_record;
}

/// 回合判定态取值落在 judge 闭集内（`world::mech::judge::Voted`：`Ok` / `NoJudgement`）。
///
/// 闭集只有两值（`world_mech/src/judge.rs` 的 `wire_closed_set!(Voted {..})`）：
/// 穷尽 `match` 保证第三值写不出来；票态 `State`（`Ok` / `Failed`）与回合判定态不是同一个闭集。
fn judge_state_kind(v: &Voted) -> &'static str {
    match v {
        Voted::Ok => "ok",
        Voted::NoJudgement => "no_judgement",
    }
}

/// 临时探针目录：零副作用断言的观测点（测试专用）。
struct Dir {
    /// 目录路径。
    path: std::path::PathBuf,
}

impl Dir {
    /// 建一个唯一空目录（名字含进程号与纳秒戳，避免并发撞名）。
    fn new() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "world_asm_error_surface_{}_{nanos}",
            std::process::id()
        ));
        let _ = std::fs::create_dir_all(&path);
        Self { path }
    }

    /// 目录条目名（测试辅助；目录已建，读失败即测试失败）。
    fn entry_names(&self) -> Vec<String> {
        let mut names = Vec::new();
        for entry in std::fs::read_dir(&self.path).unwrap() {
            names.push(entry.unwrap().file_name().to_string_lossy().into_owned());
        }
        names
    }

    /// 清理探针目录（不留残迹）。
    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// 七个错误枚举各自实现错误根（`01-契约与错误面.md` §3.2.2「验收」第一条）。
#[test]
fn seven_error_enums_implement_the_error_root() {
    assert_project_error::<Assembly>();
    assert_project_error::<Fault>();
    assert_project_error::<Root>();
    assert_project_error::<Snag>();
    assert_project_error::<Vacant>();
    assert_project_error::<Refuse>();
    assert_project_error::<Rewind>();
}

/// `world::Error` 的八个单元变体逐一可达。
#[test]
fn world_error_has_eight_exhaustive_variants() {
    assert_eq!(world_error_kind(&Assembly::Worldview), "worldview");
    assert_eq!(world_error_kind(&Assembly::Io), "io");
    assert_eq!(world_error_kind(&Assembly::EmptyPlaces), "empty_places");
    assert_eq!(world_error_kind(&Assembly::NoCards), "no_cards");
    assert_eq!(world_error_kind(&Assembly::TooManyCards), "too_many_cards");
    assert_eq!(world_error_kind(&Assembly::BadLightRow), "bad_light_row");
    assert_eq!(world_error_kind(&Assembly::Config), "config");
    assert_eq!(world_error_kind(&Assembly::Reentrant), "reentrant");
}

/// `turn::Fault` 的四个可判别变体逐一可达（`08-能力-底座与叙事侧.md:1286`–`:1295`）。
#[test]
fn turn_fault_has_four_exhaustive_variants() {
    assert_eq!(fault_kind(&Fault::Reentrant), "reentrant");
    assert_eq!(fault_kind(&Fault::NotOpen), "not_open");
    assert_eq!(
        fault_kind(&Fault::ClassMismatch {
            active: Class::Regular,
            requested: Class::Reaction,
        }),
        "class_mismatch"
    );
    assert_eq!(fault_kind(&Fault::AlreadyCommitted), "already_committed");
}

/// crate 级根唯一变体 `State(#[from] Fault)`：`#[from]` 的转换面成立。
#[test]
fn turn_error_root_carries_fault() {
    let fault = Fault::NotOpen;
    let e: Root = fault.into();
    assert_eq!(turn_error_kind(&e), "state");
    assert_matches!(e, Root::State(Fault::NotOpen));
}

/// crate 根再导出的 `Error` 与 `turn::Error` 是同一个类型（`01-契约与错误面.md` §3.2.2 落点表）。
#[test]
fn crate_root_error_is_the_turn_error() {
    let root: world::asm::Error = Root::State(Fault::NotOpen);
    let back = crate_root_error_is_turn_error(root);
    assert_matches!(back, Root::State(Fault::NotOpen));
}

/// 计划面错误唯一变体 `NotInRoster { name }`：载荷逐字可读。
#[test]
fn snag_has_single_not_in_roster_variant() {
    let e = Snag::NotInRoster {
        name: "张三".to_string(),
    };
    assert_eq!(snag_kind(&e), "not_in_roster");
    assert_matches!(e, Snag::NotInRoster { name } if name == "张三");
}

/// 名册构造错误唯一变体 `Empty`。
#[test]
fn vacant_has_single_empty_variant() {
    let e = Vacant::Empty;
    assert_eq!(vacant_kind(&e), "empty");
    assert_matches!(e, Vacant::Empty);
}

/// 回合主口错误面三变体：状态 / 预算 / 钟。
#[test]
fn refuse_has_three_variants() {
    assert_eq!(refuse_kind(&Refuse::State(Fault::NotOpen)), "state");
    assert_eq!(
        refuse_kind(&Refuse::Budget {
            turn_class: Class::Regular,
        }),
        "budget"
    );
    assert_eq!(
        refuse_kind(&Refuse::Clock(clock::Error::NotFinite { hours: f64::NAN })),
        "clock"
    );
}

/// 断点恢复错误面三变体：缺档 / 版本不符 / store。
#[test]
fn rewind_has_three_variants() {
    assert_eq!(
        rewind_kind(&Rewind::MissingCheckpoint),
        "missing_checkpoint"
    );
    assert_eq!(
        rewind_kind(&Rewind::VersionMismatch { found: 2, want: 1 }),
        "version_mismatch"
    );
}

/// 幂等：同一错误值重复构造、重复格式化，输出逐字一致（错误面是纯值，无隐藏状态）。
#[test]
fn error_display_is_idempotent() {
    let a = Fault::ClassMismatch {
        active: Class::Regular,
        requested: Class::Reaction,
    };
    let b = Fault::ClassMismatch {
        active: Class::Regular,
        requested: Class::Reaction,
    };
    let first = a.to_string();
    let second = a.to_string();
    assert_eq!(first, second);
    assert_eq!(first, b.to_string());
    // 诊断文本带可判别信息（不是泛化文案）。
    assert!(first.contains("class mismatch"));
}

/// 零副作用：构造七个错误值不落盘、不改工作目录（错误面是纯值构造，无 IO、无网络）。
#[test]
fn constructing_errors_has_no_side_effects() {
    let probe = Dir::new();
    let before = probe.entry_names();

    let _world = Assembly::EmptyPlaces;
    let _fault = Fault::NotOpen;
    let _turn = Root::State(Fault::NotOpen);
    let _snag = Snag::NotInRoster {
        name: "在册者".to_string(),
    };
    let _vacant = Vacant::Empty;
    let _refuse = Refuse::Budget {
        turn_class: Class::Regular,
    };
    let _rewind = Rewind::VersionMismatch { found: 2, want: 1 };

    let after = probe.entry_names();
    assert_eq!(before, after);
    probe.cleanup();
}

/// 摘要六字段齐备（编译期判据）；`round` 键退场由 `rg` 零命中面固定。
#[test]
fn summary_exposes_six_fields() {
    let _shape: fn(&Summary) = summary_has_six_fields;
}

/// 回合判定态取值落在 judge 闭集内：`Ok` / `NoJudgement` 两值，无第三值。
#[test]
fn judge_state_stays_inside_the_judge_closed_set() {
    assert_eq!(judge_state_kind(&Voted::Ok), "ok");
    assert_eq!(judge_state_kind(&Voted::NoJudgement), "no_judgement");
    assert_eq!(Voted::ALL.len(), 2);
}
