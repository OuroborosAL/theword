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
    /// 子命令（`init` / `validate` / `chain` / `resume` / `rewind` / `inject` / `inspect` / `export` / `check-run-dir`）。
    #[command(subcommand)]
    pub cmd: Command,
}

/// 子命令闭集：初始化、预检、装配推进、续跑、只读观测、契约导出、流件诊断。
///
/// 闭集不加 `#[non_exhaustive]`（`rewrite/RUST-FEATURES.md:112`-`:117` 的闭集纪律第 3 条：
/// 新增变体必须让每处 `match` 编译期报错）。
#[derive(clap::Subcommand, Debug)]
pub enum Command {
    /// 从零或用户提供的部分设定 YAML 一键初始化可运行工程。
    Init {
        /// 运行目录（`af_world.yaml` / `places.yaml` / `cards.yaml` 落点）。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录（缺省 `configs`）。
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// 可选的部分世界设定 YAML 文件路径。
        #[arg(long)]
        partial: Option<PathBuf>,
        /// 覆盖已存在的同名文件。
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// 零 LLM、零拉起进程离线校验配置与装配件。
    Validate {
        /// 运行目录：装配件读取处。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录（缺省 `configs`）。
        #[arg(long)]
        config_dir: Option<PathBuf>,
    },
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
        /// 每 N 回合写一次检查点（缺省 1；收尾恒强制落盘）。
        #[arg(long, default_value_t = 1)]
        checkpoint_every: u32,
        /// 每 N 回合刷新一次角色心智评估（缺省 1；收尾恒强制导出）。
        #[arg(long, default_value_t = 1)]
        eval_every: u32,
        /// 每 N 回合执行一次守恒对账（缺省 0 = 仅收尾对账）。
        #[arg(long, default_value_t = 0)]
        audit_every: u32,
        /// 结构化运行报告输出路径（缺省 `<run_dir>/audit/run_report.json`）。
        #[arg(long)]
        report_json: Option<PathBuf>,
        /// 禁用持久化 `judge_cache.jsonl`。
        #[arg(long, default_value_t = false)]
        no_cache: bool,
        /// 启用重大事件触发的荣格人格演化闭环（缺省关闭）。
        #[arg(long, default_value_t = false)]
        evolve_persona: bool,
        /// 仅保留最近 N 份检查点（0 = 不裁剪）。
        #[arg(long, default_value_t = 0)]
        prune_checkpoints: usize,
        /// `judge_cache.jsonl` 体积上限（MiB；0 = 不限；超限轮转为 `.bak`）。
        #[arg(long, default_value_t = 0)]
        max_cache_mb: u64,
        /// Turn 0 循环前预生成 `world_baseline.json`（缺省关闭）。
        #[arg(long, default_value_t = false)]
        bootstrap_baseline: bool,
        /// 将本次运行的全部 LLM 请求/响应录制到指定 JSONL 磁带文件（与 `--cassette-replay` 互斥）。
        #[arg(long)]
        cassette_record: Option<PathBuf>,
        /// 从指定 JSONL 磁带文件离线回放 LLM 响应，零网络、零拉起推理服务（与 `--cassette-record` 互斥）。
        #[arg(long)]
        cassette_replay: Option<PathBuf>,
        /// 不拉起推理服务，用规则回退推进回合。
        #[arg(long, default_value_t = false)]
        offline: bool,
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
        /// 每 N 回合写一次检查点（缺省 1；收尾恒强制落盘）。
        #[arg(long, default_value_t = 1)]
        checkpoint_every: u32,
        /// 每 N 回合刷新一次角色心智评估（缺省 1；收尾恒强制导出）。
        #[arg(long, default_value_t = 1)]
        eval_every: u32,
        /// 每 N 回合执行一次守恒对账（缺省 0 = 仅收尾对账）。
        #[arg(long, default_value_t = 0)]
        audit_every: u32,
        /// 结构化运行报告输出路径（缺省 `<run_dir>/audit/run_report.json`）。
        #[arg(long)]
        report_json: Option<PathBuf>,
        /// 禁用持久化 `judge_cache.jsonl`。
        #[arg(long, default_value_t = false)]
        no_cache: bool,
        /// 启用重大事件触发的荣格人格演化闭环（缺省关闭）。
        #[arg(long, default_value_t = false)]
        evolve_persona: bool,
        /// 仅保留最近 N 份检查点（0 = 不裁剪）。
        #[arg(long, default_value_t = 0)]
        prune_checkpoints: usize,
        /// `judge_cache.jsonl` 体积上限（MiB；0 = 不限；超限轮转为 `.bak`）。
        #[arg(long, default_value_t = 0)]
        max_cache_mb: u64,
        /// 将本次运行的全部 LLM 请求/响应录制到指定 JSONL 磁带文件（与 `--cassette-replay` 互斥）。
        #[arg(long)]
        cassette_record: Option<PathBuf>,
        /// 从指定 JSONL 磁带文件离线回放 LLM 响应，零网络、零拉起推理服务（与 `--cassette-record` 互斥）。
        #[arg(long)]
        cassette_replay: Option<PathBuf>,
        /// 不拉起推理服务，用规则回退推进回合。
        #[arg(long, default_value_t = false)]
        offline: bool,
    },
    /// 将活跃检查点安全回滚至指定回合及之前（后续检查点移入可恢复备份目录）。
    Rewind {
        /// 运行目录。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录（缺省 `configs`）。
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// 目标回合号（选择 `round <= to_turn` 的最新有效检查点）。
        #[arg(long)]
        to_turn: i64,
        /// 允许将后续检查点移动至备份子目录并切换 `meta.json`。
        #[arg(long, default_value_t = false)]
        force: bool,
    },
    /// 向既有 `run_dir` 注入一条导演事件并保存检查点（持 `.world-lease`，无需拉起 LLM 服务）。
    Inject {
        /// 运行目录。
        #[arg(long)]
        run_dir: PathBuf,
        /// 配置目录（缺省 `configs`）。
        #[arg(long)]
        config_dir: Option<PathBuf>,
        /// 事件主导角色名（可空，代表世界级事件）。
        #[arg(long, default_value = "")]
        actor: String,
        /// 导演事件正文。
        #[arg(long)]
        text: String,
        /// 其他涉及角色名（可重复传入）。
        #[arg(long)]
        others: Vec<String>,
        /// 若给出，事件仍立刻按当前时钟写入；该 eid 排入指定日内小时 `[0, 24)`，到期后开一档带 cause_eid 的 Director 回合，不重写导演句。
        #[arg(long)]
        at_hour: Option<f64>,
        /// 预约 Director 回合的日序；缺省为当前世界日。不推迟事件落盘。
        #[arg(long)]
        at_day: Option<u32>,
    },
    /// 只读观测既有 `run_dir` 的时间线、角色表与异常摘要。
    Inspect {
        /// 运行目录。
        #[arg(long)]
        run_dir: PathBuf,
        /// 输出格式（`text` / `json`）。
        #[arg(long, value_enum, default_value_t = crate::inspect::OutputFormat::Text)]
        format: crate::inspect::OutputFormat,
        /// 仅显示该回合及之后的事件。
        #[arg(long)]
        from_turn: Option<i64>,
        /// 仅显示指定角色的事件与状态行。
        #[arg(long)]
        actor: Option<String>,
    },
    /// 重导出或只读校验 `material_pack.json` 契约合规性。
    Export {
        /// 运行目录。
        #[arg(long)]
        run_dir: PathBuf,
        /// 仅校验既有 `material_pack.json`，不重新导出写盘。
        #[arg(long, default_value_t = false)]
        verify_only: bool,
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
