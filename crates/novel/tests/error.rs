//! `novel::error` 的错误面自证：crate 级错误根实例化、七变体可判别、`class()` 恒 `Runtime`。
//!
//! 本文件只触碰错误类型面：不触网、不落盘、不构造闸面或对账面。
//!
//! 三条判据的落法：
//!
//! | 判据 | 落法 |
//! |---|---|
//! | `assert_project_error::<novel::error::Error>()` 实例化即通过 | 编译期（`assert_project_error` 被调用一次） |
//! | 七变体可被 `match` 判别 | 编译期（`variant_name` 的穷尽 `match`：删任一臂或加变体即编译不过） |
//! | `class()` 恒 `Class::Runtime` | 运行期（本片唯一可构造的变体 `Io`） |
//!
//! 第四条判据「六个模块级错误枚举文件内零 `Io` 变体」是**源码级 `rg` 判据**，不是本文件的
//! 运行期断言：那六个文件由 `arc_rehearsal` / `chapter_gate` / `revision` / `reconcile` /
//! `template_runtime` / `worldlayers` 各分片落地（`_plan/novel-plan.json` notes 第 4 条），
//! 本片不越界读写它们，判据由集成阶段执行
//! `rg -n 'Io' rewrite/crates/novel/src/` 并核对命中集合恰为 `error.rs` 一处。

#![expect(clippy::unwrap_used, reason = "测试")]

use kernel_schema::port::Class;
// `class()` 是标注 trait `kernel_schema::port::Error` 的方法，须在作用域内才可调用
// （本 crate 的 `novel::error::Error` 是它的实现者；本文件不引入 `novel::error::Error` 的
// 同名别名，以免与 trait 名撞名）。
use kernel_schema::port::Error as _;
use support::assert_matches;

use novel::error::Error;

/// 项目错误根实例化（`01-契约与错误面.md` §3.2.2「验收」第一条）。
fn assert_project_error<E: kernel_schema::port::Error>() {}

/// 七变体的穷尽 `match`：「七变体可判别」的编译期判据。
///
/// 闭集不加 `#[non_exhaustive]`：新增变体时本函数报未处理点
/// （`01-契约与错误面.md:156-160-143`、`09-能力-小说与解构链.md:135-137`）。
fn variant_name(e: &Error) -> &'static str {
    match e {
        Error::ArcRehearsal(_) => "ArcRehearsal",
        Error::StorygenLore(_) => "StorygenLore",
        Error::ChapterGate(_) => "ChapterGate",
        Error::Revision(_) => "Revision",
        Error::Reconcile(_) => "Reconcile",
        Error::Template(_) => "Template",
        Error::Io(_) => "Io",
    }
}

#[test]
fn crate_root_error_is_project_error() {
    assert_project_error::<Error>();
}

#[test]
fn seven_variants_are_distinguishable() {
    // 本片只有 `Io` 可构造（其余六个变体的载荷类型分片落地）；判别力由 `variant_name`
    // 的穷尽 `match` 在编译期钉住。
    let io = Error::Io(std::io::Error::new(std::io::ErrorKind::NotFound, "缺文件"));
    assert_matches!(variant_name(&io), "Io");

    // Display 面按 `#[error("io: {0}")]` 渲染：前缀 `io: ` + 内层错误的 Display。
    let rendered = io.to_string();
    assert_eq!(
        rendered.find("io: ").unwrap(),
        0,
        "`Io` 的 Display 以 `io: ` 起头"
    );
    assert!(
        rendered.contains("缺文件"),
        "内层 io::Error 的说明进 Display：{rendered}"
    );
}

#[test]
fn class_is_always_runtime() {
    // `class()` 的体是单一表达式（不按变体分支），七个变体同值；此处取可实例化的 `Io`
    // 一次，钉住「不可恢复 ⇒ Runtime」的口径（`01-契约与错误面.md:157`、`:205`；
    // `specs/novel.md` §3「error.rs」落定段）。
    let io = Error::Io(std::io::Error::new(
        std::io::ErrorKind::PermissionDenied,
        "拒写",
    ));
    assert_matches!(io.class(), Class::Runtime);
}
