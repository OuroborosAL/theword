//! `crate::mech::agents` —— 角色建档与驱力 / needs 状态。
//!
//! **L1 依赖（本模块不自持角色状态类型与驱力键集）**：
//!
//!   - `Need`：四值闭集，落盘字面 `libido_supply` / `narcissistic_supply` /
//!     `safety` / `superego_pressure`（参照实现 `worldsim/schema.py:51`）；须带
//!     `ALL` / `as_str()` / `TryFrom<&str>`（即用
//!     `kernel::wire_closed_set!` 声明）。
//!   - `Mood`：四档闭集，落盘字面 `无` / `现实` / `神经症` / `道德`
//!     （参照实现 `worldsim/schema.py:52`）；同样须带 `ALL` / `as_str()` /
//!     `TryFrom<&str>`；**「无」是首位**（参照实现 `worldsim/agents.py:81` 的
//!     `_ANX_NONE = ANXIETY_KINDS[0]`）。
//!   - `Agent`：须有公开字段 `name: String` / `needs: BTreeMap<Need, f64>` /
//!     `anxiety: f64` / `aggression: f64`，并 `Default`（本模块按 `Default` +
//!     逐字段赋值构造，避免「字段面增补 ⇒ 结构体字面量缺字段」的脆写法）。
//!
//! **写口纪律**：所有 needs / anxiety 写入**只经** `kernel::store::Store::write_entry`
//! （`kernel_store` crate 根的写口三，三个写口之一）；本模块不直接写流件文件、不持 `Log`。
//!
//! **驱力语义**：needs 值域 `[0, 1]`、四键；衰减量 = `needs_baseline` 驱动的
//! `decay_per_hour[k] × hours`；衰减越阈即生成目标并泄压（回阈）；满足回填 clamp 到
//! `[0, 1]`；表外 need / 表外焦虑档在类型层不可构造（闭集单源在 L1）。

use std::collections::BTreeMap;

// L1 的契约错误根：模块别名取单词名 `Schema`（台账旧名 `SchemaError` 不再出现；本 crate
// 自己的 crate 级错误根是 `crate::mech::Error`，故此处以模块别名避让）。
use kernel::schema::error as Schema;
use kernel::schema::material_pack::Persona;
use kernel::schema::model::When;
use kernel::schema::schema_actor::{Agent, Mood, Need};
use kernel::schema::tuning::DEFENSE_LOW;
use kernel::store::Store;

use crate::mech::config;
use crate::mech::{Config, Error};

/// 维持压力落到的驱力键（落盘字面；闭集单源在 L1 `kernel::schema::schema_actor`）。
///
/// 本模块只按字面取键，不另立驱力键表（参照实现 `worldsim/agents.py:340` 的
/// `_NEED_SAFETY`）。
const SAFETY: &str = "safety";

/// 画像全缺时的模板占位（参照实现 `worldsim/agents.py:86-91`）。
const PLACEHOLDER: &str = "(画像缺·模板占位)";

/// 画像全缺时的一致性规则占位（参照实现 `worldsim/agents.py:91`）。
const RULE_PLACEHOLDER: &str = "(画像缺·无一致性规则)";

// —— 建档 ——

/// 画像 → 角色建档：needs 基线由 `agents` 段与阈值派生，画像全缺走模板占位并出声。
///
/// 参照实现 `worldsim/agents.py:243-260`（建档七写：needs 四键 + `alive` + `anxiety`
/// + `aggression`）。
///
/// 本实现追加第八写 `consistency_rules`（解析后画像的规则面）：一致性哨兵只读状态面，
/// 参照实现的规则落盘点在本 crate 无对应物，已登记。
///
/// 本实现再追加第九写 `persona`（解析后画像 JSON，键 `agent/{name}/persona`）：演化 /
/// 读口只认这一键；建档不落则 `--evolve-persona` 永远读不到画像。占位路径同样落解析后
/// 的占位画像，与规则面同口径。
///
/// **签名偏差（规格未给配置面与写口，已登记）**：规格给的签名是
/// `build_agent(name, persona, when)`，但 needs 基线必须由 `agents` 段的
/// `needs_baseline` 与 `threshold` 派生（规格测试清单第一条），建档七写必须经
/// `Store::write_entry`（§3「agents.rs」写口纪律），画像占位必须出声（三条都要求
/// 配置面 / 写口 / 账口，规格签名里没有）。故本实现按「规格三参在前、追加参数在后」
/// 补 `cfg` / `store` / `sink` 三个形参；参数类型与顺序语义见各自的 `///`。
///
/// 出声走注入的降级账（`&mut dyn Sink`）：L1 的 `Kind` 闭集里没有角色域变体，本模块
/// 取语义最近的 `MaterialPackPsycheUnavailable`（画像素材不可用），并在此登记该
/// 取值口径（待总纲补角色域 kind）。
///
/// 失败面：建档自闸不过 ⇒ `Err(kernel::schema::error::Error)`（L1 契约错误根）。
pub fn build_agent<S>(
    name: &str,
    persona: &Persona,
    when: &When,
    cfg: &config::Agents,
    store: &mut Store<S>,
    sink: &mut dyn kernel::schema::port::Sink,
) -> Result<Agent, Schema::Error> {
    when.validate()?;
    let (persona, placeholder) = resolve_persona(persona);
    if placeholder {
        sink.degrade(
            kernel::schema::port::Kind::MaterialPackPsycheUnavailable,
            ctx(),
            &format!("agents.persona_default:{name}"),
        );
    }
    let needs = needs_baseline(&persona, cfg, !placeholder)?;
    let agent = Agent {
        name: name.to_string(),
        needs,
        anxiety: 0.0,
        aggression: 0.0,
    };
    closed(&agent.needs)?;
    write_agent(store, &agent.name, "alive", &serde_json::Value::Bool(true))
        .map_err(schema_error)?;
    write_agent(store, &agent.name, "anxiety", &serde_json::Value::from(0.0))
        .map_err(schema_error)?;
    write_agent(
        store,
        &agent.name,
        "aggression",
        &serde_json::Value::from(0.0),
    )
    .map_err(schema_error)?;
    for (need, value) in &agent.needs {
        write_agent(
            store,
            &agent.name,
            need.as_str(),
            &serde_json::Value::from(*value),
        )
        .map_err(schema_error)?;
    }
    // 第八写：画像一致性规则。用**解析后**的画像（占位路径的占位规则同样落盘）——
    // 一致性哨兵（`consistency::rules_of`）只读状态面，不落盘即永远判不到；
    // 占位词面自带「画像缺」标记，在状态里可见，与降级出声同口径。
    let rules: Vec<serde_json::Value> = persona
        .consistency_rules
        .iter()
        .map(|rule| serde_json::Value::from(rule.as_str()))
        .collect();
    write_agent(
        store,
        &agent.name,
        "consistency_rules",
        &serde_json::Value::Array(rules),
    )
    .map_err(schema_error)?;
    // 第九写：解析后画像 JSON。读口 `World::agent_persona` 只认 `agent/{name}/persona`；
    // 用已解析（含占位）的画像，与上面的规则面同一份。序列化失败按建档失败收口。
    let persona_json = serde_json::to_value(&persona)
        .map_err(|err| Schema::Error(format!("agents.persona: serialize failed: {err}")))?;
    write_agent(store, &agent.name, "persona", &persona_json).map_err(schema_error)?;
    Ok(agent)
}

// —— 驱力 ——

/// 驱力衰减：四键各衰减一次，clamp 到 `[0, 1]`；越阈即生成目标并泄压（回阈）。
///
/// 参照实现 `worldsim/agents.py:273-302`。衰减量 = `agents` 段的 `decay_per_hour[k] ×
/// hours`；越阈方向由 YAML 数据判（`needs_baseline[k] > threshold[k]` ⇒ 低侧触发，
/// 否则高侧触发，参照实现 `worldsim/agents.py:291`）。
///
/// **签名偏差（规格未给配置面，已登记）**：衰减率、阈值与基线都在 `agents` 段里，
/// 规格签名 `(store, agent, hours)` 里没有配置面，故追加 `cfg` 形参（追加在规格
/// 三参之后，顺序语义不变）。
///
/// 每次变更在 `Store` 里留下一条 `agent/<name>/<need>` 记录；返回值是逐键注记
/// （同 `hours` 下逐字可复现）。
pub fn tick_needs<S>(
    store: &mut Store<S>,
    agent: &mut Agent,
    hours: f64,
    cfg: &config::Agents,
) -> Result<Vec<String>, Error> {
    if !(hours.is_finite()) || hours < 0.0 {
        return Err(Error::Config {
            origin: std::path::PathBuf::from("agents.tick_needs"),
            line: 0,
            why: Config::OutOfRange {
                key: "agents.tick_needs.hours",
            },
        });
    }
    let mut notes: Vec<String> = Vec::new();
    for &need in Need::ALL {
        let key = need.as_str();
        let decay_rate = cfg
            .decay_per_hour
            .get(key)
            .copied()
            .ok_or(missing("agents.decay_per_hour"))?;
        let threshold = cfg
            .threshold
            .get(key)
            .copied()
            .ok_or(missing("agents.threshold"))?;
        let baseline = cfg
            .needs_baseline
            .get(key)
            .copied()
            .ok_or(missing("agents.needs_baseline"))?;
        let old = agent.needs.get(&need).copied().unwrap_or(0.0);
        let decayed = old - decay_rate * hours;
        let mut new = clamp(decayed, 0.0, 1.0);
        let low_side = baseline > threshold;
        let fired = if low_side {
            new < threshold
        } else {
            new > threshold
        };
        let tension = if low_side { 1.0 - new } else { new };
        if fired && tension >= threshold {
            new = threshold;
            notes.push(format!("{key}: 越阈生成目标(泄压→{threshold})"));
        }
        if new != old {
            agent.needs.insert(need, new);
            write_agent(store, &agent.name, key, &serde_json::Value::from(new))?;
            notes.push(format!("{key}: 衰减 {old}→{new}"));
        }
    }
    Ok(notes)
}

/// 需求满足回填：回填量 clamp 到 `[0, 1]`，写入 `agent/<name>/<need>`。
///
/// 参照实现 `worldsim/agents.py:305-315`。**表外 need 在类型层不可构造**（闭集单源
/// 在 L1 `kernel::schema::schema_actor::Need`）：形参类型即 `Need`，表外键传不
/// 进来。
pub fn satisfy<S>(
    store: &mut Store<S>,
    agent: &mut Agent,
    need: Need,
    amount: f64,
) -> Result<f64, Error> {
    let old = agent.needs.get(&need).copied().unwrap_or(0.0);
    let new = clamp(old + amount, 0.0, 1.0);
    agent.needs.insert(need, new);
    write_agent(
        store,
        &agent.name,
        need.as_str(),
        &serde_json::Value::from(new),
    )?;
    Ok(new)
}

/// 判定驱力增量落账：`drive_delta` 逐键加到 needs 上，clamp 到 `[0, 1]`，写穿状态仓。
///
/// 参照实现 `worldsim` 的 act 步落账语义（`04-世界推演.md:451` 的 `drive_delta`）：
/// 增量可正可负（胜回填、败损耗），表外 need 在类型层不可构造（`BTreeMap<Need, f64>`
/// 的键即闭集）。零增量键不写（不制造无变化的状态版本）。
pub fn apply_drive<S>(
    store: &mut Store<S>,
    agent: &mut Agent,
    delta: &BTreeMap<Need, f64>,
) -> Result<(), Error> {
    for (need, amount) in delta {
        if *amount == 0.0 {
            continue;
        }
        let old = agent.needs.get(need).copied().unwrap_or(0.0);
        let new = clamp(old + amount, 0.0, 1.0);
        if new == old {
            continue;
        }
        agent.needs.insert(*need, new);
        write_agent(
            store,
            &agent.name,
            need.as_str(),
            &serde_json::Value::from(new),
        )?;
    }
    Ok(())
}

/// 焦虑升压：clamp 到 `[0, anxiety_max]`；「无」档是零效果（no-op）。
///
/// 参照实现 `worldsim/agents.py:318-331`（「无」= `ANXIETY_KINDS[0]` 位）。
///
/// **签名偏差（规格未给配置面，已登记）**：上限 `anxiety_max` 在 `agents` 段里，故
/// 追加 `cfg` 形参。
///
/// **表外焦虑档在类型层不可构造**：形参类型即 `Mood`（闭集单源在 L1）。
pub fn bump_anxiety<S>(
    store: &mut Store<S>,
    agent: &mut Agent,
    kind: Mood,
    pts: f64,
    cfg: &config::Agents,
) -> Result<(), Error> {
    if Mood::ALL.first() == Some(&kind) {
        return Ok(());
    }
    let max = cfg.anxiety_max;
    let new = clamp(agent.anxiety + pts, 0.0, max);
    agent.anxiety = new;
    write_agent(store, &agent.name, "anxiety", &serde_json::Value::from(new))?;
    Ok(())
}

/// 维持压力：safety 降、aggression 升，效果量走 `agents` 段的同一份配置。
///
/// 参照实现 `worldsim/agents.py:333-348`（`upkeep_safety_drop` /
///
/// `upkeep_aggression_bump` 是效果量单源；`press` 只是压力语境量）。
///
/// **签名偏差（规格未给配置面，已登记）**：效果量在 `agents` 段里，故追加 `cfg`
/// 形参。
pub fn apply_upkeep_pressure<S>(
    store: &mut Store<S>,
    agent: &mut Agent,
    press: f64,
    cfg: &config::Agents,
) -> Result<(), Error> {
    // 压力语境量：规格签名返回 ()，故 press 只入调试面（效果量仍走配置单源）。
    tracing::debug!(press, name = %agent.name, "agents: 维持压力");
    let Some(safety) = safety_key() else {
        return Err(missing("agents.safety_key"));
    };
    let old = agent.needs.get(&safety).copied().unwrap_or(0.0);
    let new = clamp(old - cfg.upkeep_safety_drop, 0.0, 1.0);
    agent.needs.insert(safety, new);
    write_agent(store, &agent.name, SAFETY, &serde_json::Value::from(new))?;
    let aggression = clamp(
        agent.aggression + cfg.upkeep_aggression_bump,
        0.0,
        cfg.aggression_max,
    );
    agent.aggression = aggression;
    write_agent(
        store,
        &agent.name,
        "aggression",
        &serde_json::Value::from(aggression),
    )?;
    Ok(())
}

// —— 内部小工具 ——

/// 画像面：全缺 ⇒ 模板占位（并出声）。
///
/// 参照实现 `worldsim/agents.py:186-212`：六字段全缺是合法终态但**出声**，占位不冒充
/// 真画像（占位画像不触发低档标记）。
fn resolve_persona(persona: &Persona) -> (Persona, bool) {
    let empty = persona.freud_id.is_empty()
        && persona.freud_core_conflict.is_empty()
        && persona.freud_defenses.is_empty()
        && persona.jung_archetype.is_empty()
        && persona.jung_individuation_stage.is_empty()
        && persona.consistency_rules.is_empty();
    if !empty {
        return (persona.clone(), false);
    }
    (
        Persona {
            freud_id: PLACEHOLDER.to_string(),
            freud_core_conflict: PLACEHOLDER.to_string(),
            freud_defenses: vec![PLACEHOLDER.to_string()],
            jung_archetype: PLACEHOLDER.to_string(),
            jung_individuation_stage: PLACEHOLDER.to_string(),
            consistency_rules: vec![RULE_PLACEHOLDER.to_string()],
            freud_superego: None,
            jung_shadow: None,
        },
        true,
    )
}

/// needs 基线派生（参照实现 `worldsim/agents.py:228-241`）。
///
/// 三标记在场 ⇒ 对应基线取低档（`min(needs_baseline[k], threshold[k])`）：个体标识在
/// 场 ⇒ `libido_supply` 低；核心冲突在场 ⇒ `safety` 低；防御机制 ≥ 2 条 ⇒
/// `narcissistic_supply` 低。占位画像（`markers = false`）不降档。
fn needs_baseline(
    persona: &Persona,
    cfg: &config::Agents,
    markers: bool,
) -> Result<BTreeMap<Need, f64>, Schema::Error> {
    let mut out: BTreeMap<Need, f64> = BTreeMap::new();
    for &need in Need::ALL {
        let key = need.as_str();
        let Some(baseline) = cfg.needs_baseline.get(key).copied() else {
            return Err(Schema::Error(format!("agents.needs_baseline: 缺键 {key}")));
        };
        let Some(threshold) = cfg.threshold.get(key).copied() else {
            return Err(Schema::Error(format!("agents.threshold: 缺键 {key}")));
        };
        let low = markers && low_marker(need, persona);
        let value = if low {
            baseline.min(threshold)
        } else {
            baseline
        };
        if !(0.0..=1.0).contains(&value) {
            return Err(Schema::Error(format!(
                "agents.needs_baseline: {key} 的基线越界（{value} ∉ [0, 1]）"
            )));
        }
        out.insert(need, value);
    }
    Ok(out)
}

/// 低档标记：个体标识 ⇒ `libido_supply`；核心冲突 ⇒ `safety`；防御 ≥ 2 ⇒
/// `narcissistic_supply`。
fn low_marker(need: Need, persona: &Persona) -> bool {
    match need.as_str() {
        "libido_supply" => !persona.freud_id.is_empty(),
        "safety" => !persona.freud_core_conflict.is_empty(),
        "narcissistic_supply" => persona.freud_defenses.len() >= DEFENSE_LOW,
        _ => false,
    }
}

/// 建档自闸：needs 键面**闭合**（不多不少、值在 `[0, 1]`）。
///
/// 参照实现 `worldsim/agents.py:367-371` 的键面闭合闸（多余键 / 缺键即拒）。
fn closed(needs: &BTreeMap<Need, f64>) -> Result<(), Schema::Error> {
    if needs.len() != Need::ALL.len() {
        return Err(Schema::Error(format!(
            "agents.needs: 键面须闭合 {}（实得 {} 键）",
            Need::ALL.len(),
            needs.len()
        )));
    }
    for &need in Need::ALL {
        let Some(value) = needs.get(&need) else {
            return Err(Schema::Error(format!(
                "agents.needs: 缺键 {}",
                need.as_str()
            )));
        };
        if !(0.0..=1.0).contains(value) {
            return Err(Schema::Error(format!(
                "agents.needs: {} 的值越界（{value} ∉ [0, 1]）",
                need.as_str()
            )));
        }
    }
    Ok(())
}

/// 维持压力落到的驱力键（按落盘字面取；闭集单源在 L1）。
fn safety_key() -> Option<Need> {
    Need::ALL
        .iter()
        .copied()
        .find(|need| need.as_str() == SAFETY)
}

/// 区间截断（`[0, 1]`）。
fn clamp(value: f64, lo: f64, hi: f64) -> f64 {
    if value < lo {
        lo
    } else if value > hi {
        hi
    } else {
        value
    }
}

/// 落位：把角色的当前位置写进状态仓（`agent/<名>/location`）。
///
/// 语义是「最后已知位置」——装配期的初始落位与未来移动机制的更新共用同一写口。
/// 不写Places校验：名单隶属是调用方的输入契约责任（装配侧 fail-closed 判过）。
pub fn place_agent<S>(
    store: &mut Store<S>,
    name: &str,
    location: &str,
) -> Result<(), Schema::Error> {
    write_agent(store, name, "location", &serde_json::Value::from(location)).map_err(schema_error)
}

/// 写口：角色状态键（`agent/<名>/<键>`）经 `Store::write_entry`（crate 根写口三）落。
fn write_agent<S>(
    store: &mut Store<S>,
    name: &str,
    key: &str,
    value: &serde_json::Value,
) -> Result<(), Error> {
    let path = format!("agent/{name}/{key}");
    store
        .write_entry(&path, value, name)
        .map_err(|_err| Error::Config {
            origin: std::path::PathBuf::from("agents.write_entry"),
            line: 0,
            why: Config::BadType {
                key: "agents.write_entry",
            },
        })?;
    Ok(())
}

/// 建档失败面收口：规格要求 `build_agent` 的失败面是 L1 契约错误
/// ，而写口返回 `Error`，
/// 故在此把诊断串收成 `kernel::schema::error::Error`。
fn schema_error(err: Error) -> Schema::Error {
    Schema::Error(format!("agents: {err}"))
}

/// 缺配置键（静态键名）。
fn missing(key: &'static str) -> Error {
    Error::Config {
        origin: std::path::PathBuf::from("agents.config"),
        line: 0,
        why: Config::MissingKey { key },
    }
}

/// 降级记录的 ctx 面。
///
/// L1 的 `Ctx.kind` 只有 LLM 闭集，角色域的记录没有专属位点；此处取世界域最接近的
/// 位点并在此登记口径（待总纲补角色域 ctx 位点）。
fn ctx() -> kernel::schema::port::Ctx<'static> {
    kernel::schema::port::Ctx {
        kind: kernel::schema::consts::Model::WorldlayersPatch,
        domain: kernel::schema::consts::Domain::Storygen,
        run_dir: None,
    }
}
