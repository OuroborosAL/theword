//! clap 命令面与退出码面。
//!
//! 本文件只做两件事：
//!
//! 1. 声明 clap 子命令闭集 [`Command`]（三变体 `Chain` / `Resume` / `CheckRunDir`）与其解析
//!    入口 [`Cli`]。
//! 2. 声明进程退出码闭集 [`Exit`] 与错误分类到退出码的唯一映射 [`exit_code`]。

use std::path::PathBuf;

// `Class` 是错误分类闭集（`kernel::schema::port`，四变体，
// `refactor-spec-v2/01-契约与错误面.md:132`）。错误根 trait 的 `class()` 一律走 UFCS
// （`Error::class(e)`），不引入 trait 短名，既避免与 `std::error::Error` 混淆，也避免
// 无用的 trait 导入。
use kernel::schema::port::Class;

/// 命令行入口：一个子命令，必填。
#[derive(clap::Parser, Debug)]
pub struct Cli {
    /// 子命令（`chain` / `resume` / `check-run-dir`）。
    #[command(subcommand)]
    pub cmd: Command,
}

/// 子命令闭集：装配并推进、从 checkpoint 续跑、诊断既有运行目录。
///
/// 闭集不加 `#[non_exhaustive]`（`rewrite/RUST-FEATURES.md:112`-`:117` 的闭集纪律第 3 条：
/// 新增变体必须让每处 `match` 编译期报错）。
#[derive(clap::Subcommand, Debug)]
pub enum Command {
    /// 装配世界并推进指定回合数，成文后落盘（端到端主入口）。
    Chain {
        /// 运行目录：装配件的读取处与本轮产物的落点。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录；缺省走 [`crate::config::load`] 的缺省根。
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// 推进的回合数（缺省 1）。
        #[arg(long, default_value_t = 1)]
        turns: u32,
        /// 世界随机总账种子（缺省 0）。
        #[arg(long, default_value_t = 0)]
        seed: i64,
    },
    /// 从既有 `run_dir` 的 checkpoint 恢复出世界并继续跑（进程级续跑入口）。
    Resume {
        /// 运行目录：checkpoint 的读取处。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录；缺省走缺省根 `configs`。
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// 续跑推进的回合数（缺省 1）。
        #[arg(long, default_value_t = 1)]
        turns: u32,
    },
    /// 诊断既有 `run_dir` 的流件损坏情况（只报告，不删除、不改写）。
    CheckRunDir {
        /// 运行目录：被诊断的流件所在处。
        #[arg(long)]
        run_dir: PathBuf,
    },
}

/// 退出码闭集（`refactor-spec-v2/specs/app.md:74`；`refactor-spec-v2/02-crate与目标文件.md:421`
/// 的命令面行）；clap 的用法错误用 ≠ 2 的码（64 / `EX_USAGE`），不进本闭集。
///
/// 判别值是进程退出码本身（整数），因此**不**走 `kernel::wire_closed_set!`——该宏生成
/// `ALL` / `WIRE` / serde 词面，语义是「落盘串闭集」，与进程退出码不同型。
///
/// **数值单一源**：三个码值只写在 [`Exit::code`] 的穷尽 `match` 里（`0` / `1` / `2` 各出现
/// 一次），变体声明处**不**再抄第二份字面量——消费一律经 [`Exit::code`]，禁 `as` 算术截断
/// （`rewrite/RUST-FEATURES.md:171` 的 F17 条：整数窄化一律走 `try_from` / `try_into`）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Exit {
    /// 成功。
    Ok,
    /// 运行期失败（`Class::Runtime` / `Class::Other`）。
    Failure,
    /// 配置 / 值级失败（`Class::Value` / `Class::Type`）。
    Config,
}

impl Exit {
    /// 唯一的数值来源：0 / 1 / 2 各在此出现一次，别处不再写字面量。
    pub fn code(&self) -> u8 {
        match self {
            Exit::Ok => 0,
            Exit::Failure => 1,
            Exit::Config => 2,
        }
    }
}

/// 错误分类 → 进程退出码（`refactor-spec-v2/10-能力-画面组合根与门禁.md:425` 的 §11.15.9 验收：
/// `Class::Value` / `Class::Type` → 2、`Class::Runtime` / `Class::Other` → 1）。
///
/// 返回 `Exit`（不返回裸 `i32`）：码值由 [`Exit::code`] 给出，码表只有一份，别处不再写
/// 0 / 1 / 2 字面量。
pub fn exit_code(e: &dyn kernel::schema::port::Error) -> Exit {
    // 返回闭集变体而非裸整数：码值只由 `Exit::code()` 一处给出，`as` 转换被 F17 禁用。
    // 分类取 `class()`；用全路径 UFCS，调用点不依赖 trait 是否在作用域内。
    match kernel::schema::port::Error::class(e) {
        Class::Value => Exit::Config,
        Class::Type => Exit::Config,
        Class::Runtime => Exit::Failure,
        Class::Other => Exit::Failure,
    }
}
