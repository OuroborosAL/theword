//! `world::mech::config` 快照面测试：八段一次反序列化、同字段 `Arc::ptr_eq`、四类配置错、
//! 装配期槽数闸、`Snapshot` 无 `Default`、`Snapshot` 的手写 `Deserialize`（三张表
//! 反序列化成立、多一个键在反序列化期即被拒）。
//!
//! 全程零网络、零线程：只在临时目录里写四份 YAML（键面照
//! `configs/worldsim/{worldsim,schedule,sight,budget}.yaml` 的冻结键）。

#![expect(clippy::unwrap_used, reason = "测试")]
#![expect(clippy::expect_used, reason = "测试")]

#[path = "mech_common/mod.rs"]
mod common;

use std::collections::HashMap;
use std::sync::Arc;

use support::assert_matches;
use world::mech::Config;
use world::mech::config::{self, Error, Snapshot};

/// `worldsim.yaml`（键面照 `configs/worldsim/worldsim.yaml` 的冻结键）。
const WORLD_YAML: &str = r#"weather:
  enabled: true
  period: 16.0
  speed: 3.2
  peak: 0.85
  indoor_factor: 0.22
  dose_rate: 0.075
  dose_decay: 0.975
  band_w: 58.0
  tier_bounds:
    - 0.05
    - 0.2
    - 0.42
    - 0.65
  canvas_cap: 200000
  forced_level: null
economy:
  evidence_threshold: 3
  attention_cost: 10
  boost_per_round: 2
  boost_max_stock: 50
  deposit_rate: 0.02
  loan_rate: 0.06
  ledger_sources:
    - 生产
    - 拾获
    - 外来输入
    - 损耗
  reputation_decay: 0.01
  reputation_min: 0
  reputation_max: 100
  pitch_reward: 20
  pitch_period_rounds: 10
  pitch_vote_enabled: false
  steal_hostility_threshold: -0.3
  consume_per_agent: 2
  upkeep_fee: 1
  overdue_rep_penalty: 5
judge:
  steps:
    - classify
    - cause
    - consequences
    - agency
  votes_high_enabled: false
  votes_high: 3
  drive_delta_limit: 20
agents:
  needs_baseline:
    libido_supply: 0.5
    narcissistic_supply: 0.5
    safety: 0.5
    superego_pressure: 0.3
  decay_per_hour:
    libido_supply: 0.02
    narcissistic_supply: 0.02
    safety: 0.01
    superego_pressure: 0.01
  threshold:
    libido_supply: 0.3
    narcissistic_supply: 0.3
    safety: 0.3
    superego_pressure: 0.7
  goal_cap: 2
  anxiety_max: 100
  aggression_max: 1.0
  upkeep_safety_drop: 0.1
  upkeep_aggression_bump: 0.1
consistency:
  conf:
    时间线: 0.9
    事实: 0.8
    世界观: 0.7
    人物: 0.6
  period_words:
    清晨:
      lo: 5
      hi: 8
    上午:
      lo: 8
      hi: 11
    中午:
      lo: 11
      hi: 13
    下午:
      lo: 13
      hi: 17
    傍晚:
      lo: 17
      hi: 19
    夜晚:
      lo: 19
      hi: 23
    深夜:
      lo: 23
      hi: 5
  digest_cap: 8
limits:
  neighborhood_visits: 20000
  cascade_passes: 10
"#;

/// `budget.yaml`（键面照 `configs/worldsim/budget.yaml` 的冻结键；槽数取
/// `JUDGE_STEPS` = 4，即每档「判定步数 × 每步出站上限 1」的导出值）。
const BUDGET_YAML: &str = r#"budget:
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

/// `schedule.yaml`（键面照 `configs/worldsim/schedule.yaml` 的冻结键）。
const SCHEDULE_YAML: &str = r#"schedule:
  component_order:
    default:
      - perceive
      - judge
      - act
      - settle
      - reflect
    per_class: {}
  next_acting:
    mode: fixed_cycle
    llm_select_threshold: 0.8
"#;

/// `sight.yaml`（`sight` 段不进快照；此件只验证「多出来的配置件不影响快照」）。
const SIGHT_YAML: &str = r#"light_decay: 0.80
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

/// 在临时目录里写出四份配置件。
fn write_configs(tag: &str, world: &str, budget: &str, schedule: &str) -> common::Tmp {
    let dir = common::Tmp::new(tag).unwrap();
    std::fs::write(dir.path().join("worldsim.yaml"), world).unwrap();
    std::fs::write(dir.path().join("budget.yaml"), budget).unwrap();
    std::fs::write(dir.path().join("schedule.yaml"), schedule).unwrap();
    std::fs::write(dir.path().join("sight.yaml"), SIGHT_YAML).unwrap();
    dir
}

/// 八段一次反序列化进不可变快照：八段读取面全部命中。
#[test]
fn snapshot_loads_eight_sections() {
    let dir = write_configs("ok", WORLD_YAML, BUDGET_YAML, SCHEDULE_YAML);
    let snap = config::snapshot(dir.path()).unwrap();

    let weather = snap.weather().unwrap();
    assert_eq!(weather.period, 16.0);
    assert_eq!(weather.tier_bounds, [0.05, 0.2, 0.42, 0.65]);
    assert_eq!(weather.canvas_cap, 200000);
    assert_eq!(weather.forced_level, None);

    let economy = snap.economy().unwrap();
    assert_eq!(economy.ledger_sources.len(), 4);
    assert_eq!(economy.steal_hostility_threshold, -0.3);
    assert!(!economy.pitch_vote_enabled);

    let budget = snap.budget().unwrap();
    assert_eq!(budget.tiers.len(), 5);

    let schedule = snap.schedule().unwrap();
    assert_eq!(schedule.component_order_default.len(), 5);
    assert_eq!(schedule.component_order_per_class.len(), 5);

    let judge = snap.judge().unwrap();
    assert_eq!(judge.steps.len(), 4);

    let agents = snap.agents().unwrap();
    assert_eq!(agents.needs_baseline.len(), 4);
    assert_eq!(agents.decay_per_hour.len(), 4);
    assert_eq!(agents.threshold.len(), 4);

    let consistency = snap.consistency().unwrap();
    assert_eq!(consistency.conf.len(), 4);
    assert_eq!(consistency.period_words.len(), 7);

    let limits = snap.limits().unwrap();
    assert_eq!(limits.neighborhood_visits, 20000);
    assert_eq!(limits.cascade_passes, 10);
}

/// 两次装配的同一字符串字段满足 `Arc::ptr_eq`（进程内驻留表）。
#[test]
fn strings_are_interned_across_snapshots() {
    let dir = write_configs("intern", WORLD_YAML, BUDGET_YAML, SCHEDULE_YAML);
    let first = config::snapshot(dir.path()).unwrap();
    let second = config::snapshot(dir.path()).unwrap();
    assert!(!first.values.is_empty());
    for (key, value) in first.values.iter() {
        let Some(other) = second.values.get(key) else {
            continue;
        };
        assert!(
            std::sync::Arc::ptr_eq(value, other),
            "字符串字段未共享同一 Arc：{key}"
        );
    }
}

/// 缺键：装配期即 `Err`（不返回缺省值）。
#[test]
fn missing_key_is_err() {
    let world = WORLD_YAML.replace("  period: 16.0\n", "");
    let dir = write_configs("missing", &world, BUDGET_YAML, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::MissingKey { .. },
            ..
        }
    );
}

/// 未知键：表外键即拒。
#[test]
fn unknown_key_is_err() {
    let world = WORLD_YAML.replace("  enabled: true\n", "  enabled: true\n  bogus: 1\n");
    let dir = write_configs("unknown", &world, BUDGET_YAML, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::UnknownKey { .. },
            ..
        }
    );
}

/// 类型不符：值形不合契约即拒。
#[test]
fn bad_type_is_err() {
    let world = WORLD_YAML.replace("  period: 16.0", "  period: sixteen");
    let dir = write_configs("badtype", &world, BUDGET_YAML, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::BadType { .. },
            ..
        }
    );
}

/// 值越界：某档槽数改小 ⇒ 装配期 `Err`（判定步数 4 是下界）。
#[test]
fn slots_below_judge_steps_is_err() {
    let budget = BUDGET_YAML.replace(
        "    reaction:\n      max_calls: 4",
        "    reaction:\n      max_calls: 2",
    );
    let dir = write_configs("range", WORLD_YAML, &budget, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::OutOfRange { .. },
            ..
        }
    );
}

/// YAML 语法错：`Err(BadYaml { .. })`，行号回指原文。
#[test]
fn bad_yaml_is_bad_yaml() {
    let world = format!("{WORLD_YAML}\n  broken: [\n");
    let dir = write_configs("syntax", &world, BUDGET_YAML, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(err, Error::BadYaml { .. });
}

/// 读取面：表里没有的键即 `Err`，不返回缺省值。
#[test]
fn accessors_reject_missing_keys() {
    let empty = Snapshot {
        values: HashMap::new(),
        numbers: HashMap::new(),
        flags: HashMap::new(),
    };
    let err = empty.weather().unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::MissingKey { .. },
            ..
        }
    );
}

/// `Snapshot` 无 `Default` 实现（源码级固定；不引 `trybuild`）。
#[test]
fn snapshot_has_no_default_impl() {
    let source = include_str!("../src/mech/config.rs");
    assert!(
        !source.contains("Default for Snapshot"),
        "Snapshot 不得实现 Default：配置坏了还继续跑"
    );
}

/// `Snapshot` 的手写 `Deserialize` 真被执行：`{values, numbers, flags}` 三张表反序列化
/// 成立、同串经驻留表共享同一 `Arc<str>`、多一个键在**反序列化期**即被拒。
#[test]
fn snapshot_deserializes_three_tables_and_rejects_extra_key() {
    let text = "values:
  a: hello
  b: world
numbers:
  n: 1.5
flags:
  f: true
";
    let snapshot: Snapshot = yaml_serde::from_str(text).expect("三张表应反序列化成功");
    assert_eq!(snapshot.values.len(), 2, "字符串表应有两项");
    assert_eq!(snapshot.numbers.get("n"), Some(&1.5), "数值表应有 n = 1.5");
    assert_eq!(snapshot.flags.get("f"), Some(&true), "布尔表应有 f = true");
    // 同串两次反序列化 => 驻留表共享同一 `Arc<str>`（`Arc::ptr_eq` 成立）。
    let again: Snapshot = yaml_serde::from_str(text).expect("三张表应反序列化成功");
    let first = snapshot.values.get("a").expect("键 a 应在字符串表里");
    let second = again.values.get("a").expect("键 a 应在字符串表里");
    assert!(
        Arc::ptr_eq(first, second),
        "同名字符串应共享同一 Arc<str>（驻留表口径）"
    );
    // 多一个键 => 反序列化期即被拒（`deny_unknown_fields`），不进运行期。
    let extra = "values:
  a: hello
numbers: {}
flags: {}
extra: 1
";
    assert!(
        yaml_serde::from_str::<Snapshot>(extra).is_err(),
        "多一个键应在反序列化期被拒"
    );
}

/// 实现里不用 `unwrap_or_default()` 兜配置。
#[test]
fn no_unwrap_or_default() {
    let source = include_str!("../src/mech/config.rs");
    assert!(
        !source.contains("unwrap_or_default"),
        "配置读取面不得用 unwrap_or_default() 兜缺省值"
    );
}

/// `judge.steps` 空、截断、重复、乱序一律在 `snapshot()` 期拒绝。
#[test]
fn judge_steps_must_be_canonical_four() {
    let cases = [
        (
            "empty",
            WORLD_YAML.replace(
                "  steps:\n    - classify\n    - cause\n    - consequences\n    - agency\n",
                "  steps: []\n",
            ),
        ),
        (
            "truncated",
            WORLD_YAML.replace(
                "  steps:\n    - classify\n    - cause\n    - consequences\n    - agency\n",
                "  steps:\n    - classify\n",
            ),
        ),
        (
            "duplicate",
            WORLD_YAML.replace(
                "    - cause\n    - consequences\n    - agency\n",
                "    - classify\n    - consequences\n    - agency\n",
            ),
        ),
        (
            "reordered",
            WORLD_YAML.replace(
                "    - classify\n    - cause\n    - consequences\n    - agency\n",
                "    - cause\n    - classify\n    - consequences\n    - agency\n",
            ),
        ),
    ];
    for (tag, world) in cases {
        let dir = write_configs(tag, &world, BUDGET_YAML, SCHEDULE_YAML);
        let err = config::snapshot(dir.path()).unwrap_err();
        assert_matches!(
            err,
            Error::BadValue {
                why: Config::OutOfRange { .. },
                ..
            }
        );
    }
}

/// `snapshot()` 必须 typed-read `consistency()`：非整数时段小时不得装载成功。
#[test]
fn snapshot_rejects_non_integral_consistency_hour() {
    let world = WORLD_YAML.replace("      lo: 5\n", "      lo: 5.5\n");
    let dir = write_configs("period-frac", &world, BUDGET_YAML, SCHEDULE_YAML);
    let err = config::snapshot(dir.path()).unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::BadType { .. },
            ..
        }
    );
}

/// 手写三张表也必须能跑 `validate()`：缺 `limits` 即拒。
#[test]
fn validate_rejects_missing_limits() {
    let dir = write_configs("validate-ok", WORLD_YAML, BUDGET_YAML, SCHEDULE_YAML);
    let mut snap = config::snapshot(dir.path()).unwrap();
    snap.validate().expect("完整快照应通过闸");
    snap.numbers.remove("limits.cascade_passes");
    let err = snap.validate().unwrap_err();
    assert_matches!(
        err,
        Error::BadValue {
            why: Config::MissingKey { .. },
            ..
        }
    );
}
