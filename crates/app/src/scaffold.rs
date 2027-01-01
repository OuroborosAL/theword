//! 项目脚手架与离线预检（`init` / `validate`）。
//!
//! 解决「用户只输入部分世界设定 → 自动补全为合法可运行工程 → 零 LLM 离线一次性预检」的第一公里问题。
//! 内嵌的默认配置模板严格对齐 `world::mech::config`、`strata.toml` 与 `narrative.toml` 的校验契约。

use std::path::{Path, PathBuf};

use kernel::schema::port::{Ask, Ledger, Pending, Reply, Request};
use serde::{Deserialize, Serialize};

/// 默认 `worldsim/worldsim.yaml`（严格满足 `world::mech::config::snapshot` 六段校验）。
pub const DEFAULT_WORLDSIM_YAML: &str = r#"weather:
  enabled: true
  period: 6.0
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
  canvas_cap: 1024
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
  consume_per_agent: 1
  upkeep_fee: 1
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
"#;

/// 默认 `worldsim/budget.yaml`（五档均 >= 4 次调用，满足判定链槽数下界）。
pub const DEFAULT_BUDGET_YAML: &str = r#"budget:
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

/// 默认 `worldsim/schedule.yaml`。
pub const DEFAULT_SCHEDULE_YAML: &str = r#"schedule:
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

/// 默认 `worldsim/sight.yaml`（10 键视线参数，与装配缺省同值）。
pub const DEFAULT_SIGHT_YAML: &str = r#"light_decay: 0.80
light_min: 0.05
fog_k: 0.32
dust_block: 225
daylight_default: 0.55
dark_light: 0.12
sight_range: 60
hear_radius: 12.0
floor_weight: 3.0
sight_dust_damp: 0.85
"#;

/// 默认 `strata.toml`（本机回环默认配置，无明文密钥）。
pub const DEFAULT_STRATA_TOML: &str = r#"[client]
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

/// 默认 `narrative.toml`（严格匹配 `mind::adapter::config::Config`）。
pub const DEFAULT_NARRATIVE_TOML: &str = r#"aux_enabled = false
aux_api_base = ""
"#;

/// 默认 `inference.toml` 模板（需在实跑前将 `program` 指向真实推理服务二进制）。
pub const DEFAULT_INFERENCE_TOML: &str = r#"[inference]
program = "flint-server"
args = ["--model", "qwen3-4b", "--port", "8080"]
"#;

/// 用户可传入的部分世界设定片段（所有字段均可省略，缺省自动补全）。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct PartialWorldSpec {
    /// 时代标签（缺省 `"架空近代"`）。
    #[serde(default)]
    pub era: Option<String>,
    /// 世界硬约束规则列表。
    #[serde(default)]
    pub world_rules: Vec<String>,
    /// 地点名表（缺省 `["茶馆", "街口", "码头"]`）。
    #[serde(default)]
    pub places: Vec<String>,
    /// 角色卡列表（缺省自动生成两位初始角色）。
    #[serde(default)]
    pub cards: Vec<yaml_serde::Value>,
    /// 书载光线观察行（可选）。
    #[serde(default)]
    pub light_obs: Vec<yaml_serde::Value>,
}

/// 脚手架初始化摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InitReport {
    /// 写入的运行目录。
    pub run_dir: PathBuf,
    /// 写入的配置目录。
    pub config_dir: PathBuf,
    /// 实际写入的文件数量。
    pub files_written: usize,
    /// 因已存在且未传 `--force` 而保留的文件数量。
    pub files_skipped: usize,
}

/// 离线预检摘要。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationReport {
    /// 配置目录路径。
    pub config_dir: PathBuf,
    /// 运行目录路径。
    pub run_dir: PathBuf,
    /// 模型名（取自 `strata.toml`）。
    pub model_name: String,
    /// 时代标签（取自 `af_world.{yaml,json}`）。
    pub era: String,
    /// 校验到的地点数量。
    pub places: usize,
    /// 校验到的角色卡数量。
    pub actors: usize,
    /// 预检期间捕获的警告（不阻塞通过）。
    pub warnings: Vec<String>,
}

/// 离线预检专用零网络占位 `Ask` 实现（`World::new` 不发请求）。
struct OfflineAsk;

impl Ask for OfflineAsk {
    fn ask<'a>(&'a self, _req: &'a Request) -> Pending<'a> {
        Box::pin(async move {
            Ok(Reply {
                text: String::new(),
            })
        })
    }
}

fn roads_text(places: &[String]) -> String {
    let mut roads = Vec::new();
    for pair in places.windows(2) {
        roads.push(format!("- [{}, {}]", pair[0], pair[1]));
    }
    if places.len() > 2 {
        roads.push(format!("- [{}, {}]", places[places.len() - 1], places[0]));
    }
    let mut text = roads.join("\n");
    text.push('\n');
    text
}

/// 初始化可运行的 `config_dir` 与 `run_dir`（支持从零或从用户提供的部分设定 YAML 补全）。
///
/// # Errors
///
/// 部分设定 YAML 解析失败、目录创建或写盘失败时返回简短错误说明。
pub fn init_project(
    run_dir: &Path,
    config_dir: &Path,
    partial_yaml: Option<&str>,
    force: bool,
) -> Result<InitReport, String> {
    let spec = match partial_yaml {
        Some(raw) if !raw.trim().is_empty() => yaml_serde::from_str::<PartialWorldSpec>(raw)
            .map_err(|err| format!("parse partial world spec: {err}"))?,
        _ => PartialWorldSpec::default(),
    };

    let era = spec
        .era
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("架空近代");

    let places: Vec<String> = if spec.places.is_empty() {
        vec!["茶馆".to_string(), "街口".to_string(), "码头".to_string()]
    } else {
        spec.places
            .into_iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    };
    if places.is_empty() {
        return Err("partial world spec places must not be empty".to_string());
    }
    let first_place = places[0].clone();

    let world_rules = if spec.world_rules.is_empty() {
        vec!["凭据缺失不可入库".to_string()]
    } else {
        spec.world_rules
    };

    let af_world = serde_json::json!({
        "version": kernel::schema::consts::SCHEMA_VERSION,
        "producer": "app.init",
        "world_class": { "era": era },
        "world_rules": world_rules,
        "world_baseline": { "地理": [first_place.clone()], "经济": ["银本位"], "气候": ["温和"] },
        "world_chain": ""
    });
    let af_world_text = serde_json::to_string_pretty(&af_world)
        .map_err(|err| format!("serialize default af_world: {err}"))?;
    let places_text =
        yaml_serde::to_string(&places).map_err(|err| format!("serialize default places: {err}"))?;

    let cards_text = if spec.cards.is_empty() {
        let second_place = places.get(1).unwrap_or(&first_place);
        format!(
            "- name: 沈砚\n  location: {first_place}\n  faction: 茶帮\n  assets:\n    money: 100\n    food: 10\n    material: 5\n  items:\n    - id: 沈砚-钥\n      name: 铜钥匙\n  persona:\n    freud.id: 谨慎求存\n    freud.core_conflict: 信任与自保\n    freud.defenses:\n      - rationalization\n    jung.archetype: 守望者\n    jung.individuation_stage: 初期\n    consistency_rules:\n      - 说话克制\n- name: 周衡\n  location: {second_place}\n  faction: 码头帮\n  assets:\n    money: 80\n    food: 8\n    material: 4\n  items:\n    - id: 周衡-册\n      name: 账册\n  persona:\n    freud.id: 探寻真相\n    freud.core_conflict: 秩序与自由\n    freud.defenses:\n      - intellectualization\n    jung.archetype: 探索者\n    jung.individuation_stage: 初期\n    consistency_rules:\n      - 重视凭据\n"
        )
    } else {
        yaml_serde::to_string(&spec.cards)
            .map_err(|err| format!("serialize partial cards: {err}"))?
    };

    let mut written = 0usize;
    let mut skipped = 0usize;

    let worldsim_dir = config_dir.join("worldsim");
    std::fs::create_dir_all(&worldsim_dir)
        .map_err(|err| format!("create config dir ({}): {err}", worldsim_dir.display()))?;
    std::fs::create_dir_all(run_dir)
        .map_err(|err| format!("create run dir ({}): {err}", run_dir.display()))?;

    let files: Vec<(PathBuf, String)> = vec![
        (
            worldsim_dir.join("worldsim.yaml"),
            DEFAULT_WORLDSIM_YAML.to_string(),
        ),
        (
            worldsim_dir.join("budget.yaml"),
            DEFAULT_BUDGET_YAML.to_string(),
        ),
        (
            worldsim_dir.join("schedule.yaml"),
            DEFAULT_SCHEDULE_YAML.to_string(),
        ),
        (
            worldsim_dir.join("sight.yaml"),
            DEFAULT_SIGHT_YAML.to_string(),
        ),
        (
            config_dir.join("strata.toml"),
            DEFAULT_STRATA_TOML.to_string(),
        ),
        (
            config_dir.join("narrative.toml"),
            DEFAULT_NARRATIVE_TOML.to_string(),
        ),
        (
            config_dir.join("inference.toml"),
            DEFAULT_INFERENCE_TOML.to_string(),
        ),
        (run_dir.join(crate::wiring::AF_WORLD_FILE), af_world_text),
        (run_dir.join("places.yaml"), places_text),
        (run_dir.join("roads.yaml"), roads_text(&places)),
        (run_dir.join(crate::wiring::CARDS_FILE), cards_text),
    ];

    let mut ledger = Ledger::new();
    for (path, content) in files {
        if path.exists() && !force {
            skipped += 1;
            continue;
        }
        kernel::store::fsio::write_text(&path, &content, true, &mut ledger)
            .map_err(|err| format!("write scaffold file ({}): {err}", path.display()))?;
        written += 1;
    }

    if !spec.light_obs.is_empty() {
        let light_path = run_dir.join("light_obs.yaml");
        if !light_path.exists() || force {
            let text = yaml_serde::to_string(&spec.light_obs)
                .map_err(|err| format!("serialize light_obs: {err}"))?;
            kernel::store::fsio::write_text(&light_path, &text, true, &mut ledger)
                .map_err(|err| format!("write light_obs ({}): {err}", light_path.display()))?;
            written += 1;
        } else {
            skipped += 1;
        }
    }

    Ok(InitReport {
        run_dir: run_dir.to_path_buf(),
        config_dir: config_dir.to_path_buf(),
        files_written: written,
        files_skipped: skipped,
    })
}

/// 离线一次性校验工程配置与装配件（零 LLM、零拉起子进程、不污染目标 `run_dir`）。
///
/// 实际校验项：
/// 1. `config::load(config_dir)`（6 份配置 + `RUST_LOG`）；
/// 2. `config::inference(config_dir)`（缺失或非法时记录警告）；
/// 3. 复制装配件至隔离临时目录并调用 `wiring::build_world` 进行真实装配与开局资产守恒核验。
///
/// # Errors
///
/// 任何配置解析错误、装配件缺失/非法或 `World::new` 拒绝均返回可读诊断。
pub fn validate_project(run_dir: &Path, config_dir: &Path) -> Result<ValidationReport, String> {
    let cfg = crate::config::load(config_dir)
        .map_err(|err| format!("config load failed ({}): {err}", config_dir.display()))?;

    let mut warnings = Vec::new();
    match crate::config::inference(config_dir) {
        Ok(spec) => {
            if let Err(err) = crate::wiring::cross_check_strata_and_inference(
                config_dir,
                &cfg.strata,
                &cfg.model_name,
                &spec,
            ) {
                return Err(err);
            }
        }
        Err(err) => {
            warnings.push(format!("inference.toml check warning: {err}"));
        }
    }

    let places_path = run_dir.join("places.yaml");
    if !places_path.is_file() {
        return Err(format!("missing {}", places_path.display()));
    }
    let places_raw =
        std::fs::read_to_string(&places_path).map_err(|err| format!("read places.yaml: {err}"))?;
    let places: Vec<String> =
        yaml_serde::from_str(&places_raw).map_err(|err| format!("parse places.yaml: {err}"))?;

    let cards_path = run_dir.join(crate::wiring::CARDS_FILE);
    if !cards_path.is_file() {
        return Err(format!("missing {}", cards_path.display()));
    }
    let actors = crate::pipeline::load_actor_names(run_dir);
    if actors.is_empty() {
        return Err("cards.yaml contains no valid actor names".to_string());
    }

    let af_world_path = run_dir.join(crate::wiring::AF_WORLD_FILE);
    if !af_world_path.is_file() {
        return Err(format!("missing {}", af_world_path.display()));
    }
    let era = crate::pipeline::read_world_era(run_dir);
    if era.is_empty() {
        warnings.push("af_world.yaml has empty world_class.era".to_string());
    }
    match world::mech::worldview::diagnose(&af_world_path) {
        world::mech::worldview::State::Ok => {}
        state => {
            return Err(format!(
                "af_world.yaml worldview rejected ({})",
                state.as_str()
            ));
        }
    }

    // 在临时目录执行真实 `build_world` + 守恒校验，避免污染用户的 `run_dir`。
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let scratch = std::env::temp_dir().join(format!("app-validate-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&scratch).map_err(|err| format!("create validate scratch: {err}"))?;
    let copy_result = (|| -> Result<(), String> {
        for name in [
            crate::wiring::AF_WORLD_FILE,
            "places.yaml",
            crate::wiring::CARDS_FILE,
            "light_obs.yaml",
        ] {
            let src = run_dir.join(name);
            if src.is_file() {
                std::fs::copy(&src, scratch.join(name))
                    .map_err(|err| format!("copy {name} to scratch: {err}"))?;
            }
        }
        let args = crate::wiring::Args {
            run_dir: scratch.clone(),
            seed: 0,
            config: cfg.worldsim.clone(),
        };
        let offline = OfflineAsk;
        let world = crate::wiring::build_world(&args, &offline)
            .map_err(|err| format!("build_world rejected assembly: {err}"))?;
        world
            .check_conservation()
            .map_err(|err| format!("opening conservation check failed: {err}"))?;
        Ok(())
    })();
    let snap_dir = world::asm::world::snapshot_dir(&scratch);
    let _ = std::fs::remove_dir_all(&scratch);
    let _ = std::fs::remove_dir_all(&snap_dir);
    copy_result?;

    Ok(ValidationReport {
        config_dir: config_dir.to_path_buf(),
        run_dir: run_dir.to_path_buf(),
        model_name: cfg.model_name,
        era,
        places: places.len(),
        actors: actors.len(),
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("app-scaffold-{tag}-{}-{nanos}", std::process::id()))
    }

    #[test]
    fn init_then_validate_and_build_world_succeeds() {
        let base = tmp("default");
        let run_dir = base.join("run");
        let cfg_dir = base.join("configs");

        let init = init_project(&run_dir, &cfg_dir, None, false);
        assert!(init.is_ok(), "init_project failed: {init:?}");
        if let Ok(rep) = init {
            assert!(rep.files_written >= 10);
            assert_eq!(rep.files_skipped, 0);
        }

        // 幂等再初始化（不带 force）应全部跳过。
        let second = init_project(&run_dir, &cfg_dir, None, false);
        if let Ok(rep) = second {
            assert_eq!(rep.files_written, 0);
            assert!(rep.files_skipped >= 10);
        }

        let validated = validate_project(&run_dir, &cfg_dir);
        assert!(validated.is_ok(), "validate_project failed: {validated:?}");
        if let Ok(rep) = validated {
            assert_eq!(rep.places, 3);
            assert_eq!(rep.actors, 2);
            assert_eq!(rep.era, "架空近代");
            assert_eq!(rep.model_name, "qwen3-4b");
        }

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn init_with_partial_yaml_fills_missing_defaults() {
        let base = tmp("partial");
        let run_dir = base.join("run");
        let cfg_dir = base.join("configs");
        let partial = "era: 民国初年\nplaces:\n  - 码头\n  - 当铺\n";
        let init = init_project(&run_dir, &cfg_dir, Some(partial), true);
        assert!(init.is_ok(), "partial init failed: {init:?}");
        let validated = validate_project(&run_dir, &cfg_dir);
        assert!(validated.is_ok(), "partial validate failed: {validated:?}");
        if let Ok(rep) = validated {
            assert_eq!(rep.era, "民国初年");
            assert_eq!(rep.places, 2);
            assert_eq!(rep.actors, 2);
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
