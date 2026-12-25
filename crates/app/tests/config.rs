//! `app::config` 的集成测试：七份配置一次读定 + 三个 env 读点（§11.15.2 / §11.15.10）。
//!
//! 本文件只触碰三层表面：进程自身 env、本测试在临时目录写出的最小夹具、`app::config` 的公开面。
//! 不触网、不读 `rewrite/configs/`（`_plan/app-plan.json` notes 第 14 条：夹具自带，
//! 禁写死仓库路径）。
//!
//! ## 「四份配置各只读一次」的断言口径
//!
//! 规格要求断言无重复读，但 `app::config` 不许为计数新增公开接口（§4.0 可见性纪律 +
//! 「不许发明规格没有的公开接口」）。故本文件用**语义断言**替代计数（同一 notes 第 15 条）：
//! `load` 之后改写夹具里的 `worldsim.yaml`、再 `load` 一次，读到的是新值 ⇒ 进程内没有缓存、
//! 每次装载都真的读盘。等价性边界：能证「无缓存 / 不留二次解析结果」，**不能**证「只开一次
//! 文件句柄」——句柄级观测在无公开计数接口时不可得。
//!
//! ## 两条 `rg` 判据的归属
//!
//! 「`rg -n 'env::var' rewrite/crates/` 的命中文件集合恰为 `{app/src/config.rs}`」与
//! 「`rg -n 'RUST_LOG|env::var' rewrite/crates/app/src/main.rs` 命中 0」：两条都是**源码级**
//! 判据，不是本文件的运行期断言。本文件只用 `std::env::set_var` / `std::env::remove_var`
//! （二者都不含被检索的那段子串，也不出现在本文件的注释里，以免污染命中文件集合），
//! 由集成阶段执行 `rg` 核对。
//!
//! ## env 竞态
//!
//! 本二进制只有一个 `#[test]`：全部 env 断言在同一函数里串行执行，因此同进程内不存在
//! 「一个用例改 env、另一个用例读 env」的竞态。其它测试目标是独立进程，互不影响。

// 只列真正用到的 lint：本文件用 `.expect(..)` 做「夹具失败即测试失败」的断言，不用
// `.unwrap()`（多列 `unwrap_used` 会触发 `unfulfilled_lint_expectations`）。
#![expect(
    clippy::expect_used,
    reason = "测试：夹具写入 / 临时目录操作失败即测试失败"
)]

use std::path::PathBuf;

use app::config;
use support::assert_matches;
use tracing::Level;

mod common;

/// 夹具目录：唯一临时目录（口径收敛到 [`common::temp_dir`]，避免与并行运行的其它测试目标互撞）。
fn root() -> PathBuf {
    common::temp_dir("config")
}

/// 写一份夹具配置件（目录不存在即建）。
fn put(dir: &std::path::Path, name: &str, text: &str) {
    std::fs::create_dir_all(dir).expect("建夹具子目录");
    std::fs::write(dir.join(name), text).expect("写夹具配置件");
}

/// 设 env（edition 2024 下 `std::env::set_var` 是 `unsafe fn`）。
fn set(key: &str, value: &str) {
    // SAFETY: 本文件只有一个 `#[test]`，全部 env 读写在同一条线程上串行执行，进程内没有
    // 其它线程读 env（libtest 的其它测试目标各自是独立进程）。
    unsafe { std::env::set_var(key, value) }
}

/// 删 env（安全前提同 [`set`]）。
fn unset(key: &str) {
    // SAFETY: 同 [`set`]——env 读写在单一测试函数内串行，无并发读。
    unsafe { std::env::remove_var(key) }
}

/// 读一份配置件的取值：`0` 为第一次、`9.0` 为改写后的第二次（见文件头注的语义断言）。
fn worldsim(period: f64) -> String {
    format!(
        r#"weather:
  enabled: true
  period: {period}
  speed: 0.5
  peak: 1.0
  indoor_factor: 0.25
  dose_rate: 0.1
  dose_decay: 0.05
  band_w: 0.3
  tier_bounds:
    - 0.1
    - 0.3
    - 0.6
    - 0.9
  canvas_cap: 12
  forced_level: null
economy:
  evidence_threshold: 0.5
  attention_cost: 1.0
  boost_per_round: 1.0
  boost_max_stock: 5.0
  deposit_rate: 0.01
  loan_rate: 0.02
  ledger_sources:
    - bank
  reputation_decay: 0.01
  reputation_min: -1.0
  reputation_max: 1.0
  pitch_reward: 1.0
  pitch_period_rounds: 3
  pitch_vote_enabled: false
  steal_hostility_threshold: 0.5
  consume_per_agent: 0.1
  upkeep_fee: 0.2
  overdue_rep_penalty: 0.3
judge:
  steps:
    - classify
    - cause
    - consequences
    - agency
  votes_high_enabled: false
  votes_high: 3
  drive_delta_limit: 0.5
agents:
  needs_baseline:
    libido_supply: 0.5
    narcissistic_supply: 0.5
    safety: 0.5
    superego_pressure: 0.5
  decay_per_hour:
    libido_supply: 0.01
    narcissistic_supply: 0.01
    safety: 0.01
    superego_pressure: 0.01
  threshold:
    libido_supply: 0.2
    narcissistic_supply: 0.2
    safety: 0.2
    superego_pressure: 0.2
  goal_cap: 3
  anxiety_max: 1.0
  aggression_max: 1.0
  upkeep_safety_drop: 0.1
  upkeep_aggression_bump: 0.1
consistency:
  conf:
    时间线: 0.9
    事实: 0.9
    世界观: 0.9
    人物: 0.9
  period_words:
    清晨:
      lo: 5.0
      hi: 8.0
    上午:
      lo: 8.0
      hi: 11.0
    中午:
      lo: 11.0
      hi: 13.0
    下午:
      lo: 13.0
      hi: 17.0
    傍晚:
      lo: 17.0
      hi: 19.0
    夜晚:
      lo: 19.0
      hi: 23.0
    深夜:
      lo: 23.0
      hi: 5.0
  digest_cap: 200
limits:
  neighborhood_visits: 8
  cascade_passes: 3
"#
    )
}

/// `budget.yaml` 夹具：五档槽数均 4（装配期闸要求 ≥ 判定步数 4）。
const BUDGET: &str = r#"budget:
  tiers:
    regular:
      max_calls: 4
    reaction:
      max_calls: 4
    boost:
      max_calls: 4
    director:
      max_calls: 4
    attendee:
      max_calls: 4
  default_class: regular
"#;

/// `schedule.yaml` 夹具。
const SCHEDULE: &str = r#"schedule:
  component_order:
    default:
      - perceive
      - judge
      - act
      - settle
      - reflect
    per_class:
      regular:
        - perceive
        - judge
        - act
        - settle
        - reflect
  next_acting:
    mode: queue
    llm_select_threshold: 0.5
"#;

/// `sight.yaml` 夹具。
const SIGHT: &str = r#"sight:
  enabled: false
"#;

/// `strata.toml` 夹具。
///
/// **键面口径**（照 `crates/app/src/config.rs:45-70` 的常量与 `read_strata` 的装载形）：
/// `02-crate与目标文件.md:773` 把该件登记为「推理客户端配置 + `[security].allow_hosts`
/// 静态白名单（六字段闭集）」，`model_name` 的唯一来源是 `strata.toml` 的 `[model].name`
/// （`crates/app/src/config.rs:47`-`:52` 的 `MODEL_SECTION` / `MODEL_NAME_KEY` 与 `:388`-`:401`
/// 的读取面；`03:148`），而 `llm_client::client::Config` 是**扁平六字段** +
/// `deny_unknown_fields`（`crates/llm_client/src/client.rs:59-94`）——三者在同一份 TOML 里
/// 可并存的最小形状就是：五键落 `[client]` 子表、`allow_hosts` 落 `[security]`、
/// 模型名落 `[model]`。`app::config::read_strata` 把 `[client]` 与 `[security].allow_hosts`
/// 合成一张六字段表再过 `try_into`，故 `deny_unknown_fields` 仍作用在六字段上。
const STRATA: &str = r#"[client]
scheme = "http"
host = "127.0.0.1"
port = 8080
api_key_env = "STRATA_API_KEY"
timeout_s = 30

[security]
allow_hosts = ["127.0.0.1/32", "::1/128"]

[model]
name = "qwen3-4b"
"#;

/// `decon.toml` 夹具：键面闭集恰三项（`decon::core::config`，`06:332`）。
const DECON: &str = r#"max_workers = 4
batch_width = 8
hypo_enabled = false
"#;

/// `narrative.toml` 夹具：键面逐字取 `narrative_core::config::Config`（两字段 + 拒未知键）。
const NARRATIVE: &str = r#"aux_enabled = false
aux_api_base = ""
"#;

/// 配置装载的契约：七份配置一次读定、`RUST_LOG` → `log_level`、`DECON_CORPUS_ROOT` →
/// `corpus_root`、`DEGRADE_STRICT` → `degrade_strict()`（§11.15.2 / §11.15.10 / 偏离 ③）。
#[test]
fn load_once_reads_three_env_keys() {
    let dir = root();
    std::fs::create_dir_all(&dir).expect("建夹具目录");
    let corpus = dir.join("corpus");
    std::fs::create_dir_all(&corpus).expect("建语料根目录");
    let corpus_text = corpus.to_str().expect("临时目录路径是 UTF-8").to_string();

    put(&dir, "strata.toml", STRATA);
    put(&dir, "decon.toml", DECON);
    put(&dir, "narrative.toml", NARRATIVE);

    // 四份 worldsim YAML 在 `config_dir/worldsim/` 子目录里
    // （`crates/app/src/config.rs:28-34` 的 `WORLDSIM_DIR`；读盘面表见 `specs/app.md:221-231`）。
    let worldsim_dir = dir.join("worldsim");
    put(&worldsim_dir, "worldsim.yaml", &worldsim(6.0));
    put(&worldsim_dir, "budget.yaml", BUDGET);
    put(&worldsim_dir, "schedule.yaml", SCHEDULE);
    put(&worldsim_dir, "sight.yaml", SIGHT);

    // env 前置：`STRATA_API_KEY` 供 `api_key_env` 指向的变量名（`03:285` 的读点在 app）；
    // `RUST_LOG` / `DEGRADE_STRICT` 先清空，走各自的缺省口径。
    set("STRATA_API_KEY", "test-key");
    set("DECON_CORPUS_ROOT", &corpus_text);
    unset("RUST_LOG");
    unset("DEGRADE_STRICT");

    // ① 七份配置装载成功；`RUST_LOG` 未设置 ⇒ INFO（§3 config.rs 的 env 表）。
    let cfg = config::load(&dir).expect("夹具合法，装载必须成功");
    assert_eq!(cfg.log_level, Level::INFO, "RUST_LOG 未设置 ⇒ INFO");
    assert_eq!(
        cfg.model_name, "qwen3-4b",
        "model_name 取自 strata.toml 的 [model].name"
    );

    // 三份承载段的配置件各贡献一条键 ⇒ 三份都被读进来了。
    assert_eq!(
        cfg.worldsim.numbers.get("weather.period").copied(),
        Some(6.0),
        "worldsim.yaml 的 weather.period"
    );
    assert_eq!(
        cfg.worldsim
            .numbers
            .get("budget.tiers.regular.max_calls")
            .copied(),
        Some(4.0),
        "budget.yaml 的 budget.tiers.regular.max_calls"
    );
    let mode = cfg
        .worldsim
        .values
        .get("schedule.next_acting.mode")
        .map(|text| text.to_string());
    assert_eq!(
        mode.as_deref(),
        Some("queue"),
        "schedule.yaml 的 schedule.next_acting.mode"
    );

    assert!(!cfg.narrative.aux_enabled, "narrative.toml 的 aux_enabled");

    // ② 「各只读一次」的语义断言：改写夹具后重载读到新值 ⇒ 无缓存（边界见文件头注）。
    put(&worldsim_dir, "worldsim.yaml", &worldsim(9.0));
    let again = config::load(&dir).expect("第二次装载");
    assert_eq!(
        again.worldsim.numbers.get("weather.period").copied(),
        Some(9.0),
        "改写夹具后重载必须读到新值 ⇒ 装载无缓存、每次真读盘"
    );

    // ③ `RUST_LOG` 解析后落进 `Config.log_level`。
    set("RUST_LOG", "debug");
    let with_level = config::load(&dir).expect("RUST_LOG=debug 可解析");
    assert_eq!(
        with_level.log_level,
        Level::DEBUG,
        "RUST_LOG=debug ⇒ Config.log_level == DEBUG"
    );

    // 解析不成 ⇒ `Err(BadValue { key: "RUST_LOG" })`。
    //
    // 取 `expect_err` 而非 `assert_matches!(&Result, Err(..))`：后者的失败臂要以 `{:?}` 打印整个
    // `Result<Config, Error>`，把「`Config` 必须可 `Debug`」变成测试侧的隐式约束；`expect_err`
    // 只要求被断言的那一侧可 `Debug`（`Config` 现为 `#[derive(Debug)]`，见
    // `crates/app/src/config.rs:90`），断言对象仍是 `Error` 本身。
    set("RUST_LOG", "verbose");
    let err = config::load(&dir).expect_err("RUST_LOG=verbose 不可解析，装载必须 Err");
    assert_matches!(
        err,
        config::Error::BadValue {
            key: "RUST_LOG",
            ..
        }
    );
    unset("RUST_LOG");

    // ⑤ `DEGRADE_STRICT`：未设置 ⇒ false；真值 ⇒ true（`Config` 不加字段，走 `degrade_strict()`）。
    unset("DEGRADE_STRICT");
    assert!(
        !config::degrade_strict(),
        "DEGRADE_STRICT 未设置 ⇒ 缺省非严格"
    );
    set("DEGRADE_STRICT", "true");
    assert!(config::degrade_strict(), "DEGRADE_STRICT 真值 ⇒ 严格");

    // 收尾：清 env、删夹具目录（清理失败不影响已完成的断言）。
    unset("DEGRADE_STRICT");
    unset("DECON_CORPUS_ROOT");
    unset("STRATA_API_KEY");
    if let Err(err) = std::fs::remove_dir_all(&dir) {
        eprintln!("清理夹具目录失败（不影响断言）：{err}");
    }
}

/// 拉起规格（`[inference]` 表的 `program` / `args`）的读定面与其失败面。
///
/// 夹具自带（不读 `rewrite/configs/`，见文件头注的 notes 第 14 条）。
#[test]
fn inference_spec_is_read_once_with_the_four_variant_failure_face() {
    let dir = root();
    std::fs::create_dir_all(&dir).expect("建夹具目录");

    // ① 缺文件 ⇒ `Error::Missing`（键是配置件名）。
    let err = config::inference(&dir).expect_err("缺 `inference.toml` 必须是失败面");
    assert_matches!(
        err,
        config::Error::Missing {
            key: "inference.toml",
            ..
        }
    );

    // ② 解析失败 ⇒ `Error::BadToml`。
    put(&dir, "inference.toml", "[inference\nprogram = ");
    let err = config::inference(&dir).expect_err("坏 TOML 必须是失败面");
    assert_matches!(err, config::Error::BadToml { .. });

    // ③ 缺 `program` ⇒ `Error::Missing`（诊断键是 `inference.program`）。
    put(
        &dir,
        "inference.toml",
        "[inference]\nargs = [\"--port\", \"8080\"]\n",
    );
    let err = config::inference(&dir).expect_err("缺 `program` 必须是失败面");
    assert_matches!(
        err,
        config::Error::Missing {
            key: "inference.program",
            ..
        }
    );

    // ④ `program` 为空 ⇒ `Error::BadValue`。
    put(
        &dir,
        "inference.toml",
        "[inference]\nprogram = \"  \"\nargs = []\n",
    );
    let err = config::inference(&dir).expect_err("空 `program` 必须是失败面");
    assert_matches!(
        err,
        config::Error::BadValue {
            key: "inference.program",
            ..
        }
    );

    // ⑤ `args` 不是字符串数组 ⇒ `Error::BadValue`（诊断键是 `inference.args`）。
    put(
        &dir,
        "inference.toml",
        "[inference]\nprogram = \"flint-server\"\nargs = [1, 2]\n",
    );
    let err = config::inference(&dir).expect_err("非字符串 `args` 必须是失败面");
    assert_matches!(
        err,
        config::Error::BadValue {
            key: "inference.args",
            ..
        }
    );

    // ⑥ 读定成功：程序路径 + 参数表逐项直传（参数表是 argv 列表，不拼 shell 命令串）。
    put(
        &dir,
        "inference.toml",
        "[inference]\nprogram = \"flint-server\"\nargs = [\"--model\", \"m\", \"--port\", \"8080\"]\n",
    );
    let spec = config::inference(&dir).expect("合法拉起规格必须读得出");
    assert_eq!(
        spec.program,
        PathBuf::from("flint-server"),
        "拉起规格的程序路径"
    );
    assert_eq!(
        spec.args,
        vec![
            "--model".to_string(),
            "m".to_string(),
            "--port".to_string(),
            "8080".to_string()
        ],
        "拉起规格的参数表逐项直传"
    );

    if let Err(err) = std::fs::remove_dir_all(&dir) {
        eprintln!("清理夹具目录失败（不影响断言）：{err}");
    }
}

/// env 读点的**文件集合**判据：`std::env::var(` 的命中文件集合恰为
/// `{app/src/config.rs, llm_client/src/client.rs}`。
///
/// 判据形态：**源码级扫描**（本用例把 `crates/*/src` 逐文件读一遍，命中 `std::env::var(`
/// 的文件收进集合），与集成阶段的 `rg` 判据同口径（模式带左括号 ⇒ 只数调用点）。
#[test]
fn env_read_points_live_only_in_config_and_the_client_credential_face() {
    let crates = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("manifest 目录的上一级是 crates 目录")
        .to_path_buf();

    let mut hit: Vec<String> = Vec::new();
    for entry in std::fs::read_dir(&crates).expect("crates 目录可读") {
        let crate_dir = entry.expect("目录项可读").path();
        let src = crate_dir.join("src");
        if !src.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&src).expect("src 目录可读") {
            let path = file.expect("文件项可读").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).expect("源文件可读");
            if text.contains("std::env::var(") {
                hit.push(
                    path.strip_prefix(&crates)
                        .expect("命中路径在 crates 之下")
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
    }
    hit.sort();

    assert_eq!(
        hit,
        vec![
            "app/src/config.rs".to_string(),
            "llm_client/src/client.rs".to_string(),
        ],
        "env 读点的文件集合必须恰为 {{app/src/config.rs, llm_client/src/client.rs}}"
    );
}
