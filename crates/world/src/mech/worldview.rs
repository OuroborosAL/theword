//! `crate::mech::worldview` —— AfWorld 背景接线：四键只读视图 + 三态诊断。
//!
//! 纪律：
//!
//! 落盘契约（`06-decon五相链.md`:201）：文件缝六键
//! `{version, producer, world_class, world_rules, world_baseline, world_chain}`，
//! 生产侧类型是 `decon::psyche::p4_world::Artifact`（`deny_unknown_fields`）。
//! 消费侧只取四个数据键（`world_class` / `world_rules` / `world_baseline` /
//! `world_chain`）落进视图；`version` / `producer` 只做形状校验
//! （`version` ≠ [`SCHEMA_VERSION`] ⇒ `Stale`）。

use std::collections::BTreeMap;
use std::path::Path;

use kernel::schema::consts::{Domain, Model, SCHEMA_VERSION};
use kernel::schema::port::{Ctx, Kind, Sink};
use serde::{Deserialize, Serialize};

use crate::mech::Error;
use crate::mech::Reject;

// 接线诊断三态：落盘串逐字取参照实现 `worldsim/worldview.py` 的 `diagnose` 三态
// （`"ok"` / `"missing"` / `"stale"`）。
kernel::wire_closed_set!(State {
    Ok => "ok",
    Missing => "missing",
    Stale => "stale",
});

/// 基线面「地理」域键（`world_baseline` 的域键）。
pub(crate) const GEO_DOMAIN: &str = "地理";

/// 基线面「经济」域键（`world_baseline` 的域键）。
pub(crate) const ECON_DOMAIN: &str = "经济";

/// 基线面「气候」域键（`world_baseline` 的域键；`crate::mech::obsface` 消费）。
pub(crate) const CLIMATE_DOMAIN: &str = "气候";

/// 时代面映射面的 `era` 键（`world_class` 的时代标签）。
const ERA_KEY: &str = "era";

/// 时代面映射面的 `world_chain` 键（世界链面逐字透传）。
const CHAIN_KEY: &str = "world_chain";

/// 世界观只读视图：四字段私有 + 四个 `&self` 访问器。
///
/// 四字段分别是四键投影面：世界约束（`world_rules`）、初始地形 hint
/// （`world_baseline` 的「地理」域）、初始经济 hint（`world_baseline` 的「经济」域）、
/// 时代面（`world_class` 的 era 标签 + `world_baseline` 在场域键 + `world_chain`）。
///
/// **四键透传，不截断不加工**：域缺即空表（是数据真值，不是冒充），
/// 多事实域以换行连接落在时代面里（唯一的连接口径在本模块内，见 [`View::era_view`]）。
///
/// 读面口径：本型只有四个访问器，是四个数据键的**唯一**读面——`world_class` 的读面
/// 只有 era 标签（其余键面无访问器承载，随产物原样留在 af_world 文件里，本型不复制）；
/// `world_chain` 随时代面透传（`world_chain` 键），不丢数据。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    /// 世界约束：`world_rules` 逐字透传。
    world_rules: Vec<String>,
    /// 初始地形 hint：`world_baseline` 的「地理」域逐字透传副本（域缺即空表）。
    world_geo: Vec<String>,
    /// 初始经济 hint：`world_baseline` 的「经济」域逐字透传副本（域缺即空表）。
    world_econ: Vec<String>,
    /// 时代面：`era` 标签 + 在场域键 → 事实串 + `world_chain`。
    world_era: BTreeMap<String, String>,
}

impl View {
    /// 世界约束：`world_rules` 逐字透传（不截断不加工）。
    pub fn constraints(&self) -> &[String] {
        &self.world_rules
    }

    /// 初始地形 hint：`world_baseline` 的「地理」域逐字透传副本。
    ///
    /// 域缺即空表：域可少不可多（生产侧契约），回空表是数据真值，不是冒充。
    pub fn geo_hints(&self) -> &[String] {
        &self.world_geo
    }

    /// 初始经济 hint：`world_baseline` 的「经济」域逐字透传副本。
    ///
    /// 域缺即空表（口径同 [`View::geo_hints`]）。
    pub fn econ_hints(&self) -> &[String] {
        &self.world_econ
    }

    /// 时代面：`world_class` 的 era 标签 + `world_baseline` 在场域键 → 事实串 +
    /// `world_chain`。
    ///
    /// 键面：`era`（时代标签）/ `world_chain`（世界链面）/ 每个在场基线域键
    /// （该域事实串；多事实以换行连接——本模块唯一的一处连接口径，
    /// 不引入第二份域值拆分规则）。
    pub fn era_view(&self) -> &BTreeMap<String, String> {
        &self.world_era
    }
}

/// 装载 af_world 产物：成功即给只读视图，拒收一律 `Err`（不出半截对象）。
///
/// 拒收三支：产物缺（或不可读）⇒ `Reject::Missing`；`version` 与
/// [`SCHEMA_VERSION`] 不符 ⇒ `Reject::Stale`；形状不合六键契约 ⇒
/// `Reject::ShapeMismatch`。三者都先出声（`sink.degrade`）再回拒收错型
/// （参照实现 `worldsim/worldview.py` 的拒收统一出口）。
///
/// 降级 kind 取世界域两值：生产面缺 ⇒ `Kind::WorldviewAfWorldProducerMissing`；
/// 陈腐 / 形状不符 ⇒ `Kind::WorldviewAfReject`（`01-契约与错误面.md`:265）。
pub fn load(path: &Path, sink: &mut dyn Sink) -> Result<View, Error> {
    let view = match parse(path) {
        Ok(view) => view,
        Err(why) => {
            let kind = match why {
                Reject::Missing => Kind::WorldviewAfWorldProducerMissing,
                Reject::Stale | Reject::ShapeMismatch => Kind::WorldviewAfReject,
            };
            let note = format!("af_world 拒收：{}（{why:?}）", path.display());
            sink.degrade(kind, degrade_ctx(), &note);
            return Err(Error::AfWorldReject {
                path: path.to_path_buf(),
                why,
            });
        }
    };
    Ok(view)
}

/// 接线诊断三态：诊断不是失败面（本函数不返回 `Err`）。
///
/// 产物缺（或不可读）⇒ [`State::Missing`]；产物存在但不可用（`version` 不符或
/// 形状不合契约）⇒ [`State::Stale`]；可用 ⇒ [`State::Ok`]。
pub fn diagnose(path: &Path) -> State {
    match parse(path) {
        Ok(_) => State::Ok,
        Err(Reject::Missing) => State::Missing,
        Err(Reject::Stale | Reject::ShapeMismatch) => State::Stale,
    }
}

/// 降级账上用的推理 ctx（af_world 消费侧位点）。
///
/// 本模块零 LLM 请求：`Ctx` 的 kind / domain 只是账上 ctx 文本的标签位
/// （`kernel::schema::port` 的 ctx 渲染形），不代表此处发过出站请求。
pub(crate) fn degrade_ctx() -> Ctx<'static> {
    Ctx {
        kind: Model::WorldlayersPatch,
        domain: Domain::Decon,
        run_dir: None,
    }
}

/// af_world 文件缝的落盘形（六键契约；消费侧私有解析形）。
///
/// - L1 `kernel::schema::schema_af::Input` 的字段面**尚未登记**（现为空
///   结构体），故本件在**消费侧**落这一份私有解析形；待 L1 补登记后改引 L1 类型，
///   本件删除。
/// - `world_rules` 取事实串列表（访问器返回型逐字是 `&[String]`）；生产侧若落规则
///   对象面（`{content, derives_from, domain, confidence}`），该产物会被判为
///   `ShapeMismatch`。差异的裁定口径同上（L1 字段面登记）。
/// - `world_baseline` 的域值取事实串列表（生产侧落盘直键面：`域 → 事实串`）。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Artifact {
    /// 契约版本（与 [`SCHEMA_VERSION`] 不符即 `Stale`）。
    version: i64,
    /// 生产面标识（非空串）。
    producer: String,
    /// 世界类面（键值混合）；本件只取 `era` 标签。
    world_class: BTreeMap<String, serde_json::Value>,
    /// 世界规则面：事实串列表。
    world_rules: Vec<String>,
    /// 基线面：域键 → 事实串列表。
    world_baseline: BTreeMap<String, Vec<String>>,
    /// 世界链面。
    world_chain: String,
}

/// 读产物并解析成视图（纯解析，不落账；失败面是拒收三支）。
fn parse(path: &Path) -> Result<View, Reject> {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return Err(Reject::Missing);
    };
    let Ok(mut payload) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Err(Reject::ShapeMismatch);
    };
    // 剥外包装（仅 `_fp` / `_gen` 两键，指纹校验归生产侧；参照实现
    // `worldsim/worldview.py` 的 `_parse`）。剥完仍按六键闭合闸解析。
    if let Some(map) = payload.as_object_mut() {
        map.remove("_fp");
        map.remove("_gen");
    }
    let Ok(artifact) = serde_json::from_value::<Artifact>(payload) else {
        return Err(Reject::ShapeMismatch);
    };
    if artifact.version != SCHEMA_VERSION {
        return Err(Reject::Stale);
    }
    if artifact.producer.is_empty() {
        return Err(Reject::ShapeMismatch);
    }
    // era 缺失即未知（「没有就是没有」），不是形状错误：时代面不落 era 键，
    // 视图照常给出。文件形状本身不合六键契约才拒收。
    let era = artifact.world_class.get(ERA_KEY).and_then(|v| v.as_str());
    let world_geo = artifact
        .world_baseline
        .get(GEO_DOMAIN)
        .cloned()
        .unwrap_or_default();
    let world_econ = artifact
        .world_baseline
        .get(ECON_DOMAIN)
        .cloned()
        .unwrap_or_default();
    let mut world_era = BTreeMap::new();
    if let Some(era) = era {
        world_era.insert(ERA_KEY.to_string(), era.to_string());
    }
    world_era.insert(CHAIN_KEY.to_string(), artifact.world_chain);
    for (domain, facts) in &artifact.world_baseline {
        world_era.insert(domain.clone(), facts.join("\n"));
    }
    Ok(View {
        world_rules: artifact.world_rules,
        world_geo,
        world_econ,
        world_era,
    })
}
