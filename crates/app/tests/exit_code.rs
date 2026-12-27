//! `app::cli::exit_code` 的四类映射，以及「配置错误打印后 `std::process::exit(2)`」的子进程实测。
//!
//! 四个分类各用一个本地测试替身（只实现 `kernel::schema::port::Error` 的 `class()`）；
//! **不连任何服务、不引第三方 mock 库**（`app` 的 dev-dependency 只有 `support`）。
//!
//! 子进程口径：一律用 `std::process::Command` + **固定字面量参数表**拉起本 crate 的可执行文件
//! （`CARGO_BIN_EXE_app`，cargo 为集成测试注入的标准级环境变量），工作目录设成测试夹具根，
//! 因此参数里没有任何由外部拼接进来的内容、不经 shell（Rust 的 `Command` 直接 exec，不解析
//! 命令行字符串）。传给子进程的环境只用 `env_remove` 清除，测试进程自身不改环境。
//!
//! 断言宏用工作区的 `support::assert_matches`（`std::assert_matches` 在 1.99 仍未稳定）。

#![expect(clippy::unwrap_used, reason = "测试")]

use std::fmt;
use std::path::PathBuf;
// 进程拉起口：Rust 的 `std::process::Command` 是 exec 参数表（不经 shell）。
use std::process::Command as Spawn;

use app::cli::exit_code;
use kernel::schema::port::Class;
use support::assert_matches;

mod common;

/// 值级失败替身：`class()` 恒为 [`Class::Value`]。
#[derive(Debug)]
struct Invalid;

impl fmt::Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid")
    }
}

impl std::error::Error for Invalid {}

impl kernel::schema::port::Error for Invalid {
    fn class(&self) -> Class {
        Class::Value
    }
}

/// 类型级失败替身：`class()` 恒为 [`Class::Type`]。
#[derive(Debug)]
struct Mistyped;

impl fmt::Display for Mistyped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("mistyped")
    }
}

impl std::error::Error for Mistyped {}

impl kernel::schema::port::Error for Mistyped {
    fn class(&self) -> Class {
        Class::Type
    }
}

/// 运行期失败替身：`class()` 恒为 [`Class::Runtime`]。
#[derive(Debug)]
struct Broken;

impl fmt::Display for Broken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("broken")
    }
}

impl std::error::Error for Broken {}

impl kernel::schema::port::Error for Broken {
    fn class(&self) -> Class {
        Class::Runtime
    }
}

/// 其它失败替身：`class()` 恒为 [`Class::Other`]。
#[derive(Debug)]
struct Opaque;

impl fmt::Display for Opaque {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("opaque")
    }
}

impl std::error::Error for Opaque {}

impl kernel::schema::port::Error for Opaque {
    fn class(&self) -> Class {
        Class::Other
    }
}

/// 测试夹具根：唯一临时目录（口径见 [`common::temp_dir`]；不先删同名目录）。
fn fixture(name: &str) -> PathBuf {
    common::temp_dir(name)
}

/// 本 crate 的可执行文件路径（cargo 为集成测试注入的标准环境变量）。
fn binary() -> &'static str {
    env!("CARGO_BIN_EXE_app")
}

#[test]
fn value_and_type_map_to_two() {
    // §11.15.9：Class::Value / Class::Type ⇒ 2（数值经 `Exit::code()` 取，别处不写码值）。
    assert_eq!(exit_code(&Invalid).code(), 2);
    assert_eq!(exit_code(&Mistyped).code(), 2);
}

#[test]
fn runtime_and_other_map_to_one() {
    // §11.15.9：Class::Runtime / Class::Other ⇒ 1（数值经 `Exit::code()` 取，别处不写码值）。
    assert_eq!(exit_code(&Broken).code(), 1);
    assert_eq!(exit_code(&Opaque).code(), 1);
}

#[test]
fn config_failure_exits_with_two() {
    // 空配置目录 ⇒ app::config::load 失败 ⇒ 打印后 std::process::exit(2)（Exit::Config）。
    let base = fixture("app-exit-code-config");
    std::fs::create_dir_all(base.join("empty-configs")).unwrap();

    // 固定字面量参数表 + 工作目录（exec 语义，不解析命令行字符串、不经 shell）。
    let output = Spawn::new(binary())
        .current_dir(&base)
        .args(["chain", "--run-dir", "run", "--config-dir", "empty-configs"])
        .env_remove("DEGRADE_STRICT")
        .env_remove("RUST_LOG")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2), "配置错误必须以 2 退出");
    // 「打印后 exit(2)」：诊断信息必须出现在 stderr 上。
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        !stderr.trim().is_empty(),
        "配置错误的诊断信息必须打印到 stderr"
    );

    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn help_lists_all_subcommands() {
    // --help 列出全部 9 个子命令：init / validate / chain / resume / rewind / inject / inspect / export / check-run-dir。
    let output = Spawn::new(binary()).arg("--help").output().unwrap();
    assert_eq!(output.status.code(), Some(0), "--help 必须成功");
    let stdout = String::from_utf8_lossy(&output.stdout);
    for name in [
        "init",
        "validate",
        "chain",
        "resume",
        "rewind",
        "inject",
        "inspect",
        "export",
        "check-run-dir",
    ] {
        assert!(stdout.contains(name), "--help 必须列出子命令 {name}");
    }

    // clap 用法错误用 ≠ 2 的码（64 / EX_USAGE）：与 Exit::Config 的语义位可判别（§1.3）。
    let base = fixture("app-exit-code-usage");
    let other = Spawn::new(binary())
        .current_dir(&base)
        .args(["not-a-subcommand", "--run-dir", "run"])
        .output()
        .unwrap();
    assert_matches!(other.status.code(), Some(code) if code != 0 && code != 2);

    let _ = std::fs::remove_dir_all(&base);
}
