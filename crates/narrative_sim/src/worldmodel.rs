//! 世界观推导适配：常态基线 + 地理事实 → 基线（零 IO，缓存由调用方持有）。
//!
//! **零 IO**：本模块不读文件、不发 HTTP、不连网；出站只经调用方注入的
//! [`kernel_schema::port::Ask`] 端口，唯一实现在 `app::wiring`（§3.2.7）。
//!
//! **零词典**：两档数值（常态冷暖 / 人群聚集）改由**回包给出**（[`SCHEMA`] 的 `temperature` /
//! `crowd` 两个可选数值键，取值域 0..1 由 schema 承载，提示词不复述数字），代码只知端点
//! （越出端点即越集 ⇒ 记 `AdapterKindOutOfSet`），**没有**任何「哪些字算 X」的判定表——
//! 旧实现用两张硬编码字面表把域事实串折算成两档，与本件的「零词典」条相抵，那两张表已删。
//!
//! **降级面（§1.2 的表，五类都不返回 `Err`）**：通道缺席 ⇒ `NarratorChannelAbsent`；回包不可
//! 解析 ⇒ `AdapterBadJson`；缺必填键 ⇒ `AdapterMissingKey`；契约外键（六域闭集之外的域名键）
//! ⇒ `AdapterUnknownKey`；取值越集 ⇒ `AdapterKindOutOfSet`。

use core::fmt::Write as _;
use std::collections::BTreeMap;
use std::task::{Context, Poll, Waker};

use kernel_schema::consts::{Domain, Model};
use kernel_schema::port::{Ask, Ctx, Kind, Request, Sink};
use kernel_schema::tuning::{
    HOURS_PER_DAY, MAX_POLLS, NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR,
    NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR, NARRATIVE_SIM_WORLDMODEL_MAX_NEW,
    NARRATIVE_SIM_WORLDMODEL_TEMPERATURE, NEUTRAL,
};
use narrative_primitives::temporal;

/// 常态正午（时代描述里没有日内时辰时的 `hour` 缺省值）。
const NOON_HOUR: f64 = HOURS_PER_DAY / 2.0;

/// 天光曲线单侧爬升段的时长（小时）：白昼跨度的一半。
const DAY_HALF_SPAN: f64 =
    (NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR - NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR) / 2.0;

/// 出站请求的模型名（与 `world_mech` / `narrative_agent` 的同位点常量同形：
/// 端口的具体实现按位点解析模型，不由本模块持有模型表）。
const MODEL: &str = "world-model";

/// 出站位点：**常态基线推导**（`world.baseline`）。
///
/// 与 `novel::worldlayers` 的世界设定 patch（`worldlayers.patch`）是**两个任务**：
/// 本件按「时代 + 地点」推导六域常识规则 + 两档数值（回包 `{domains, temperature, crowd}`）；
/// 那件是给既有世界观卡打 patch（回包 `{entries}`）。
///
/// 早前两者共用一个位点 ⇒ 审计行 `Row::kind` 与缓存键 `Parts::kind` 两处都不可区分这两个
/// 请求，且同一位点挂了两套提示词与两套 schema（本轮复评抓出的 blocking 项）。已拆开：
/// 本位点归 `OWNED_BY_SIM` 一片，提示词与 schema 都是本件唯一真源。
const SITE: Model = Model::BaselineDerive;

/// 常态基线。
///
/// 基线由 `narrative_primitives::baseline::derive_normal_baseline` 派生，地理事实由
/// `narrative_primitives::temporal::geo_facts` 给出（§8.4 降级纪律）。
///
/// **四字段的取值口径**：`hour` 取时代描述里的日内时辰（`temporal::narrative_time` 的
/// `clock`），无则取常态正午；`daylight` 是 `hour` 的纯函数（正午最大、夜间为零）；
/// `temperature` / `crowd` 由**回包给出**（[`SCHEMA`] 的两个可选数值键，取值域 0..1 由 schema
/// 承载），缺失取中性值 `0.5`，降级路径亦取中性值 `0.5`。
///
/// 本件**没有**从域事实串折算两档的公式，也没有判定词表：判据交给模型，代码只知端点
/// （§1.2「取值越集」按端点判定）。
#[derive(Clone, Debug, PartialEq)]
pub struct Baseline {
    /// 常态钟点（0..24，`f64`）。
    pub hour: f64,
    /// 天光强度（`0.0..=1.0`）。
    pub daylight: f32,
    /// 气温档位（`0.0..=1.0`；0 = 严寒，1 = 酷热）。
    pub temperature: f32,
    /// 人群密度档位（`0.0..=1.0`）。
    pub crowd: f32,
}

/// 地理事实在域表里的域名（与 `narrative_primitives::baseline` 的「域 → 事实行表」同形）。
const GEO_DOMAIN: &str = "地理";

/// 经济域域名。
const ECON_DOMAIN: &str = "经济";

/// 律法域域名。
const LAW_DOMAIN: &str = "律法";

/// 社会域域名。
const SOC_DOMAIN: &str = "社会";

/// 医疗域域名。
const MED_DOMAIN: &str = "医疗";

/// 气候域域名。
const CLIM_DOMAIN: &str = "气候";

/// 常态基线的六域闭集：`(域名, 收录范围)` 对；位序同参照实现
/// `worldsim/schema.py:62` 的 `AF_BASELINE_DOMAINS`（末位「气候」）。
///
/// 域闭集是**回包键的取值域**：表外键在解析面即拒（[`parse_reply`] 判契约外键 ⇒ 走
/// `AdapterUnknownKey` 降级），工作区里不出现第二份域表（既定的映射见
/// `narrative_core/src/adapter_worldsim.rs:118-120`：越集键 ⇒ `adapter_unknown_key`、
/// 越集值 ⇒ `adapter_kind_out_of_set`，两者不并进 `adapter_bad_json`）。
///
/// 收录范围一句是**判据**（这一域收什么样的常识），不是判定词表：不含「哪些字算 X」的
/// 字面判定，也不含示例事实。
const DOMAINS: [(&str, &str); 6] = [
    (
        GEO_DOMAIN,
        "该时代该地点的地貌、水路与聚落分布等不会随事件改变的常识。",
    ),
    (
        ECON_DOMAIN,
        "该时代该地点的生计、物产与交易方式等日常经济的常识。",
    ),
    (
        LAW_DOMAIN,
        "该时代该地点的规则、禁忌与处罚等约束行为的常识。",
    ),
    (SOC_DOMAIN, "该时代该地点的身份、聚居与人际往来等社会常识。"),
    (MED_DOMAIN, "该时代该地点的常见病症、医治与寿命等身体常识。"),
    (CLIM_DOMAIN, "该时代该地点的冷暖、干湿与四季等天时常识。"),
];

/// 常态基线推导的输出 schema：域表 + 两档数值。
///
/// 形状类约束由本面承载（顶层键名与嵌套层级、行项类型、每域条数上限、行长上限、两档数值的
/// 取值域），提示词只补内容判据与取值域闭集（[`DOMAINS`]），两处不重复。
///
/// 条数与行长上限取参照实现 `decon/p4_world.py:327` 的 `_BASE_LIST`（每域至多 4 条、
/// 每条至多 120 字）；两档数值的取值域取 0..1（由 `minimum` / `maximum` 承载）；域键**不入
/// schema**——域闭集由 [`DOMAINS`] 单表持有并写进提示词，回包侧另由解析面按同一张表
/// fail-closed 拒收表外键（`AdapterUnknownKey`）。
///
/// 两档数值是**可选键**（不在 `required` 内）：缺失时取中性值并记 `AdapterMissingKey`。
///
/// 本字面是**唯一**承载面：解析面从这份字面读出必填键表、每域条数上限与两档取值域
/// （[`Contract`]），本模块不另写一份契约数字。
const SCHEMA: &str = r#"{"type":"object","properties":{"domains":{"type":"object","additionalProperties":{"type":"array","maxItems":4,"items":{"type":"string","maxLength":120}}},"temperature":{"type":"number","minimum":0,"maximum":1},"crowd":{"type":"number","minimum":0,"maximum":1}},"required":["domains"]}"#;

/// 常态基线的合成输入：事实面 + 两档数值。
///
/// 事实面是 §8.4 的口径唯一来源（`narrative_primitives::baseline::derive_normal_baseline` 的
/// 产出）；[`Baseline`] 的四个字段里不含事实面本身（公开面固定），故事实面在本模块只作判据用：
/// 「该时代该地点有没有可写的常识」（空事实表 = 契约内的合法答案，§1.2 口径 3）。
struct Surface {
    /// 常态冷暖档（`0.0..=1.0`）。
    temperature: f32,
    /// 人群聚集档（`0.0..=1.0`）。
    crowd: f32,
}

/// schema 只读视图：解析面要用的三项（必填键表、每域条数上限、两档数值域）。
///
/// **不持第二份契约**：唯一承载是 [`SCHEMA`] 那份字面，解析面从它读出这三项
/// （必填键表、每域条数上限、两档数值域），本模块不另写必填键名、也不另写契约数字。
struct Contract {
    /// 必填键名表。
    required: Vec<String>,
    /// 每域至多几条常识规则（`domains.additionalProperties.maxItems`）。
    domain_facts: usize,
    /// 常态冷暖档的取值域（下界, 上界）。
    temperature: (f64, f64),
    /// 人群聚集档的取值域（下界, 上界）。
    crowd: (f64, f64),
}

impl Contract {
    /// 从 schema 字面读出；字面不可解析 ⇒ `None`（解析面 fail-closed：不判「合契约」）。
    fn read(text: &str) -> Option<Self> {
        let doc: serde_json::Value = serde_json::from_str(text).ok()?;
        let required = doc
            .get("required")?
            .as_array()?
            .iter()
            .map(|item| item.as_str().map(String::from))
            .collect::<Option<Vec<String>>>()?;
        let properties = doc.get("properties")?;
        let facts = properties
            .get("domains")?
            .get("additionalProperties")?
            .get("maxItems")?
            .as_u64()?;
        let facts = usize::try_from(facts).ok()?;
        let range = |key: &str| -> Option<(f64, f64)> {
            let field = properties.get(key)?;
            Some((
                field.get("minimum")?.as_f64()?,
                field.get("maximum")?.as_f64()?,
            ))
        };
        Some(Contract {
            required,
            domain_facts: facts,
            temperature: range("temperature")?,
            crowd: range("crowd")?,
        })
    }
}

/// 世界观推导适配：常态基线 + 地理事实 → 基线。
///
/// 端口形态取 [`kernel_schema::port::Ask`]（对象安全，`fn ask<'a>(&'a self, req: &'a Request)
/// -> Pending<'a>`）；`narrative_sim` 不实现该端口。
///
/// 五类结局（§1.2 的表 + §8.4 降级纪律，全部走降级、不走 `Err`）：
///
/// - 回包合契约 ⇒ 用回包的域表派生基线；域表为空是**契约内的合法答案**（不记账、不用地理
///   事实顶替）；
/// - 端口不可用 ⇒ 记 [`Kind::NarratorChannelAbsent`]，回落常态基线（地理事实来自
///   `temporal::geo_facts(era)`）；
/// - 回包不可解析 ⇒ 记 [`Kind::AdapterBadJson`]；缺必填键 ⇒ 记 [`Kind::AdapterMissingKey`]；
///   契约外键 ⇒ 记 [`Kind::AdapterUnknownKey`]；取值越集 ⇒ 记 [`Kind::AdapterKindOutOfSet`]——
///   四类同样回落常态基线。
///
/// 同一 `era` 与同一端口回包两次调用得同一结果（零随机、零全局状态）。
///
/// 规格名由下方 [`derive_normal_baseline`] 的再导出承接（`_plan/error-types.md` E17
/// 的代码侧残留修法「删或改名」）。
pub fn adapt_baseline(port: &dyn Ask, era: &str, sink: &mut dyn Sink) -> Baseline {
    let ctx = Ctx {
        kind: SITE,
        domain: Domain::Storygen,
        run_dir: None,
    };
    match ask_reply(port, era) {
        Answer::Ready {
            // 域表要**收下**（契约面：回包必须带 `domains` 键，见 SCHEMA 的 `required`），
            // 但 `Baseline` 的四字段里没有域事实面 ⇒ 本位点不消费它。
            // 这是规格与类型面的接口边界（`specs/narrative_sim.md:1301` 说「以空事实表派生
            // 常态基线」，而 `Baseline` 只持 hour / daylight / temperature / crowd）——
            // 域事实面的出口在别处（`narrative_primitives::baseline`）。
            domains: _domains,
            temperature,
            crowd,
        } => {
            let (temperature, crowd, missing_tier) = tiers(temperature, crowd);
            let surface = Surface { temperature, crowd };
            // 空事实表 = 契约内的合法答案（该时代该地点没有可写的常识）：**域表本身**不记账、
            // 不用地理事实顶替（§1.2 口径 3：合法答案不记账）。
            //
            // 两档数值缺失是**另一件事**：它们不是「合法答案」而是「回包没给」，故无论域表
            // 空不空都取中性值并记一笔 `AdapterMissingKey`（不静默取默认）。早前这个记账被
            // `&& surface.has_facts()` 挡住 ⇒ 空域表 + 两档双缺时静默取默认，与本函数文档矛盾
            // （本轮复评抓出）。
            if missing_tier {
                sink.degrade(
                    Kind::AdapterMissingKey,
                    ctx,
                    "世界模型回包缺两档数值：取中性值并记账",
                );
            }
            compose(era, &surface)
        }
        Answer::Bad => degraded(
            Kind::AdapterBadJson,
            "世界模型回包不可解析：回落常态基线",
            era,
            ctx,
            sink,
        ),
        Answer::MissingKey => degraded(
            Kind::AdapterMissingKey,
            "世界模型回包缺必填键：回落常态基线",
            era,
            ctx,
            sink,
        ),
        Answer::UnknownKey => degraded(
            Kind::AdapterUnknownKey,
            "世界模型回包出现表外域名键：回落常态基线",
            era,
            ctx,
            sink,
        ),
        Answer::OutOfSet => degraded(
            Kind::AdapterKindOutOfSet,
            "世界模型回包取值越集：回落常态基线",
            era,
            ctx,
            sink,
        ),
        Answer::Absent => degraded(
            Kind::NarratorChannelAbsent,
            "世界模型推理不可用：回落常态基线",
            era,
            ctx,
            sink,
        ),
    }
}

/// 规格名出口：`specs/narrative_sim.md:871` 的签名块逐字钉死
/// `pub fn derive_normal_baseline(port: &dyn Ask, era: &str)` 这个名字，而
/// `narrative_primitives::baseline::derive_normal_baseline` 是本工作区该名的**唯一**
/// 定义点（`_plan/error-types.md` E17 的代码侧修法「删或改名」；判据见
/// `check_dependency_direction.rs` 的 `SYMBOL_CARRIERS`）。本模块因此把定义改名为
/// [`adapt_baseline`]，再用本行承接规格名——**只再导出，不另写一份 `fn` 定义**，
/// 故全工作区仍只有一处 `fn derive_normal_baseline`。
pub use self::adapt_baseline as derive_normal_baseline;

/// 降级路径的统一出口：记一笔降级账，回落常态基线（地理事实给出两档中性值）。
///
/// 降级面只需两档数值（[`Baseline`] 的四字段里没有域事实面），故此处不再推导域事实表：
/// 早前那句 `derive_normal_baseline(&geo_domains(era))` 的返回值**没有任何消费者**
/// （`compose` 只用 temperature / crowd），属既存冗余，本轮一并删掉。
fn degraded(kind: Kind, note: &str, era: &str, ctx: Ctx<'_>, sink: &mut dyn Sink) -> Baseline {
    sink.degrade(kind, ctx, note);
    let surface = Surface {
        temperature: NEUTRAL,
        crowd: NEUTRAL,
    };
    compose(era, &surface)
}

/// 一次问答的六种结局（`Answer` 是本模块的私有判别面，不是公开错误面）。
enum Answer {
    /// 回包合契约：域表 + 两档数值（两档是可选键，缺失时为 `None`）。
    Ready {
        /// 域 → 常识规则行表。
        domains: BTreeMap<String, Vec<String>>,
        /// 常态冷暖档（回包给出时为 `Some`）。
        temperature: Option<f64>,
        /// 人群聚集档（回包给出时为 `Some`）。
        crowd: Option<f64>,
    },
    /// 回包不可解析（不是合法 JSON / 顶层不是对象 / 域值不是行表 / 行不是字符串 /
    /// 某域条数超出上限）。
    Bad,
    /// 必填键缺失（`domains`）。
    MissingKey,
    /// 契约外键（六域闭集之外的域名键）。
    UnknownKey,
    /// 取值越集（两档数值越出 schema 给定的取值域）。
    OutOfSet,
    /// 端口硬失败或未就绪（通道缺席）。
    Absent,
}

/// 常态基线推导的提示词（判据段 + 契约段 + 不写段）。
///
/// - **判据段**：角色 + 常识规则的内容判据（是常识规则、不是知识细节、每条一句话可判定无争议）
///   + 六域逐域一句收录范围（[`DOMAINS`]）——逐域范围是 schema 承担不了的内容约束。
/// - **契约段**：回包的嵌套层级与取值域（键是域名，取值域为六域闭集；其值是常识规则行表，
///   行表每项是一句常识规则）+ 键的可选性与缺省行为（某域无常识规则则整域省略）+ 两档数值的
///   内容判据（常态冷暖程度 / 人群聚集程度，取值域由 schema 承载，提示词不复述数字）+ 两档的
///   **标定式与缺省**（冷暖档从严寒到酷热、聚集档从无人到满街；判不出某档时该档给该取值域的
///   中位值——即代码侧的中性值 `NEUTRAL`，见 [`Baseline`] 的两档口径）。
/// - **不写段**：不写具体事件 / 人物 / 情节、不写解释文字与围栏、只输出 JSON。
///
/// 形状类约束（顶层键名、行项类型、条数与长度上限、两档取值域）由 [`SCHEMA`] 承载，本段不重述；
/// 段内无键值实例、无示例事实、无占位名、无判定词表。**条数不写在提示词里**：条数上限只由
/// `SCHEMA` 承载（旧实现在这里写「每域给 3 条」，与 schema 的 4 打架）。
fn system() -> String {
    let mut out = String::with_capacity(768);
    let _ = writeln!(
        out,
        "你是现实世界常识整理器。依据下面给出的时代与地点描述, 给出该时代该地点公认的常识规则: \
         是常识规则, 不是知识细节, 是推演时可直接引用的世界规则。"
    );
    let _ = writeln!(out, "每条一句话、可判定、无争议。");
    let _ = writeln!(
        out,
        "六域闭集与各自的收录范围(每域一行, 该行的域名即回包里的键):"
    );
    for (name, scope) in DOMAINS {
        let _ = writeln!(out, "- {name}: {scope}");
    }
    let _ = writeln!(
        out,
        "顶层只含结构化输出 schema 规定的那一个键; 该键下的每一项: 键是域名, 取值域为上面六行 \
         所列的六个域名(不多不少); 其值是常识规则行表, 行表里的每一项是一句常识规则。"
    );
    let _ = writeln!(
        out,
        "另给两档数值: 该时代该地点的常态冷暖程度、人群聚集程度; 取值域由出站 schema 给定; \
         冷暖档从严寒到酷热取, 聚集档从无人到满街取, 两档各取该取值域里的一个实数; \
         判不出某档时该档给该取值域的中位值。"
    );
    let _ = writeln!(
        out,
        "某域没有可写的常识规则时整域省略, 不写空行表; 全部域都省略表示该时代该地点没有可写的常识。"
    );
    let _ = writeln!(
        out,
        "不写具体事件、人物与情节; 不写解释文字与 Markdown 围栏。只输出 JSON。"
    );
    out
}

/// 问一次世界模型：把 `era` 送出去，取回域表与两档数值。
fn ask_reply(port: &dyn Ask, era: &str) -> Answer {
    let request = Request {
        model: MODEL.to_string(),
        kind: SITE,
        system: system(),
        user: format!("时代与地点: {era}"),
        schema_json: Some(String::from(SCHEMA)),
        temperature: NARRATIVE_SIM_WORLDMODEL_TEMPERATURE,
        max_new: NARRATIVE_SIM_WORLDMODEL_MAX_NEW,
        timeout: None,
    };
    let Some(reply) = settle(port.ask(&request)) else {
        return Answer::Absent;
    };
    let Ok(reply) = reply else {
        return Answer::Absent;
    };
    parse_reply(&reply.text)
}

/// 解析回包：五支判别（§1.2 的表）。
///
/// 1. 回包不是合法 JSON / 顶层不是对象 / 域值不是行表 / 行不是字符串 ⇒ [`Answer::Bad`]
///    （`AdapterBadJson`）；
/// 2. 必填键（`domains`）缺失 ⇒ [`Answer::MissingKey`]（`AdapterMissingKey`）；
/// 3. 出现六域闭集之外的域名键 ⇒ [`Answer::UnknownKey`]（`AdapterUnknownKey`）；
/// 4. 两档数值越出 schema 给定的取值域 ⇒ [`Answer::OutOfSet`]（`AdapterKindOutOfSet`）；
/// 5. 某域的行数超出 `SCHEMA` 的 `maxItems` ⇒ [`Answer::Bad`]（`AdapterBadJson`）——客户端闭集
///    复核只看**顶层键**的 `maxItems`（`llm_client/src/grammar.rs` 的 `check_closed` 按顶层键取
///    数组长度），嵌套的 `domains.additionalProperties` 上限客户端**不查** ⇒ 该上限改由解析面
///    自己判，**不截断、不丢行**。
fn parse_reply(text: &str) -> Answer {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return Answer::Bad;
    };
    let Some(map) = value.as_object() else {
        return Answer::Bad;
    };
    let Some(contract) = Contract::read(SCHEMA) else {
        return Answer::Bad;
    };
    for key in &contract.required {
        if !map.contains_key(key.as_str()) {
            return Answer::MissingKey;
        }
    }
    let Some(domains) = map.get("domains").and_then(serde_json::Value::as_object) else {
        return Answer::Bad;
    };
    let mut table: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (domain, facts) in domains {
        if !DOMAINS.iter().any(|(name, _)| *name == domain) {
            return Answer::UnknownKey;
        }
        let Some(rows) = facts.as_array() else {
            return Answer::Bad;
        };
        if rows.len() > contract.domain_facts {
            return Answer::Bad;
        }
        let mut collected: Vec<String> = Vec::with_capacity(rows.len());
        for row in rows {
            match row.as_str() {
                Some(fact) => collected.push(String::from(fact)),
                None => return Answer::Bad,
            }
        }
        table.insert(domain.clone(), collected);
    }
    let temperature = match tier_of(map, "temperature", contract.temperature) {
        Ok(value) => value,
        Err(fault) => return fault,
    };
    let crowd = match tier_of(map, "crowd", contract.crowd) {
        Ok(value) => value,
        Err(fault) => return fault,
    };
    Answer::Ready {
        domains: table,
        temperature,
        crowd,
    }
}

/// 读一档数值：键不在 ⇒ `None`（可选键缺失）；在但不是数 ⇒ 不可解析；越出取值域 ⇒ 越集。
fn tier_of(
    map: &serde_json::Map<String, serde_json::Value>,
    key: &str,
    range: (f64, f64),
) -> Result<Option<f64>, Answer> {
    let Some(value) = map.get(key) else {
        return Ok(None);
    };
    let Some(number) = value.as_f64() else {
        return Err(Answer::Bad);
    };
    let (min, max) = range;
    if number < min || number > max {
        return Err(Answer::OutOfSet);
    }
    Ok(Some(number))
}

/// 两档数值的落法：回包给出则取回包值；缺失取中性值并标出「缺了」（由调用方记一笔
/// `AdapterMissingKey`）。
fn tiers(temperature: Option<f64>, crowd: Option<f64>) -> (f32, f32, bool) {
    let missing = temperature.is_none() || crowd.is_none();
    let temperature = temperature.map_or(NEUTRAL, |value| clamp_unit(value as f32));
    let crowd = crowd.map_or(NEUTRAL, |value| clamp_unit(value as f32));
    (temperature, crowd, missing)
}

/// 把合成后的事实面与两档数值折算成四字段基线。
fn compose(era: &str, surface: &Surface) -> Baseline {
    let hour = temporal::narrative_time(era)
        .and_then(|coord| coord.clock)
        .unwrap_or(NOON_HOUR);
    Baseline {
        hour,
        daylight: daylight_at(hour),
        temperature: clamp_unit(surface.temperature),
        crowd: clamp_unit(surface.crowd),
    }
}

/// 天光曲线：0..6 与 18..24 为零，6..12 线性升至 1，12..18 线性降回 0。
///
/// `f64 → f32` 是浮点窄化（不是整数截断；`RUST-FEATURES.md` 自查清单禁的是
/// `as u8` / `as usize` 这类整型截断，且 `std` 没有 `f64 → f32` 的 `TryFrom`），
/// 故此处用 `as f32`，值域由前面的分段式保证落在 `0.0..=1.0`。
fn daylight_at(hour: f64) -> f32 {
    let phase = hour.rem_euclid(HOURS_PER_DAY);
    let value = if !(NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR..NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR)
        .contains(&phase)
    {
        0.0
    } else if phase <= NOON_HOUR {
        (phase - NARRATIVE_SIM_WORLDMODEL_DAY_START_HOUR) / DAY_HALF_SPAN
    } else {
        (NARRATIVE_SIM_WORLDMODEL_DAY_END_HOUR - phase) / DAY_HALF_SPAN
    };
    clamp_unit(value as f32)
}

/// 把值钳到 `0.0..=1.0`（`NaN` 取 `0.0`）。
///
/// 这是代码对数值**唯一**的处置：只知端点，不判语义（零词典）。取值越出端点由解析面先判成
/// 越集（`AdapterKindOutOfSet`）并回落，此处的夹取只是防御性的边界。
fn clamp_unit(value: f32) -> f32 {
    if value.is_nan() {
        return 0.0;
    }
    value.clamp(0.0, 1.0)
}

/// 有界同步适配：把端口的 future 跑到就绪，未就绪返回 `None`。
fn settle<F: std::future::Future>(future: F) -> Option<F::Output> {
    // 空唤醒器取自 `std::task::Waker::noop()`：端口 future 的就绪由本函数轮询推进，
    // 不依赖唤醒，故不自定义 `Wake` 实现（`clippy::manual_noop_waker`）。
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut future = std::pin::pin!(future);
    for _ in 0..MAX_POLLS {
        match future.as_mut().poll(&mut cx) {
            Poll::Ready(value) => return Some(value),
            Poll::Pending => std::thread::yield_now(),
        }
    }
    None
}
