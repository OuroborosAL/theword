//! 客户端闭集复核：`llm_client` 的第 2 号模块（零 IO、零状态、零账本、零模块级 `static`）。
//!
//! 闭集口径：`Site` 是 L1 `kernel_schema::consts::Model` 的**投影别名**——同一闭集只在
//! L1 定义一次，本模块不复制第二份位点变体表（§4.0 闭集唯一）。**不调用**
//! `kernel_schema::wire_closed_set!`：该宏路径不在 `LLM_CLIENT_ALLOWED_KERNEL_SCHEMA_CALLS`
//! 六项白名单内，写出即让依赖方向门禁非 0。
//!
//! 零词表：本模块**不持任何词条清单**——schema 的字段名与取值都从 schema 文本里借来，
//! 不在本模块另抄一份。
//!
//! 零模块级 `static`：注册表是**装配期构造的 owned 表**，由 `app::wiring` 注入持有者。

use std::collections::{BTreeMap, HashMap};

use kernel_schema::consts::Model;
use serde::Deserialize;

/// 位点闭集：与 L1 `Model`（41 变体）同一集合的投影别名。
///
/// 不复制第二份位点变体表（§4.0 闭集唯一：同一闭集只在 L1 定义一次，消费侧 `use`）。
/// 本别名不进 crate 根的 12 名再导出清单，消费方走 `llm_client::grammar::Site`。
pub type Site = Model;

/// 闭集违规的类型化出声（三变体闭集，`specs-merged.md:1994`）。
///
/// 违规是类型化变体，不是消息串；调用点（`jsonsafe::chat_json`）把它转成 `Loud`。
/// 本模块**不用** `Loud`，也**不建第二个错误枚举**。
///
/// 路径面是**自有 `String`**（不是 `&'static str`）：schema 文本在生产中来自请求侧
/// `Request::schema_json`（运行期 `String`），若路径面钉死 `&'static str`，调用点就只能
/// 把运行期文本 `Box::leak` 成 `'static`（长跑进程按调用次数线性泄漏、永不回收）。
/// 自有 `String` 让「运行期 schema ⇒ 复核 ⇒ 出声」整条路零提升。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Violation {
    /// 缺 `required` 里的某个键；载荷是缺的那个键名。
    MissingRequired(String),
    /// 取值不在 schema 的 `enum` 里；载荷是约束路径与实到取值。
    NotInEnum {
        /// 约束路径（schema 里的属性名）。
        path: String,
        /// 实到取值（字符串取原样；非字符串取其 JSON 文本）。
        got: String,
    },
    /// 数组长度超过 schema 的 `maxItems`；载荷是约束路径、实到长度与上限。
    TooManyItems {
        /// 约束路径（schema 里的属性名）。
        path: String,
        /// 实到长度。
        n: usize,
        /// 上限（schema 的 `maxItems`）。
        cap: usize,
    },
}

/// schema 只读视图：客户端二次复核所需的最小面（`required` / `enum` / `maxItems` 三项）。
///
/// **不持第二份 schema 真源**：真源是 `Registry::schema_for` 返回的 schema 文本或请求侧的
/// `Request::schema_json`；本视图只从那份文本**摘出**复核覆盖的三项约束（字段名、枚举
/// 取值、路径），不保留整份 schema 文本、也不另立 schema 校验器。
///
/// 字段面总纲未固定（总纲只给类型名），本件按最小面落定：三条约束各一张表
/// ——`required` 是必填键名表、`enums` 是「路径 → 允许取值」表、`max_items` 是
/// 「路径 → 长度上限」表。三张表的元素都是**自有 `String`**（不借 schema 文本）：
/// 这样视图可从运行期文本构造，调用点无需把 schema 提升为 `'static`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Schema {
    /// `required`：必填键名表（次序即 schema 里的次序，缺键时按此序出声）。
    required: Vec<String>,
    /// `enum`：属性路径 → 允许取值表。
    enums: Vec<(String, Vec<String>)>,
    /// `maxItems`：属性路径 → 长度上限。
    max_items: Vec<(String, usize)>,
}

impl Schema {
    /// 从 schema JSON 文本构造只读视图；文本不是可解析的 JSON 对象 ⇒ `None`。
    ///
    /// 只取复核所需的三项（`required` / 每个属性的 `enum` / 每个属性的 `maxItems`），
    /// 其余键（`type` / `description` / `additionalProperties` …）一律忽略。原样键名与
    /// 枚举取值的次序保留（`properties` 按 `BTreeMap` 序，确定性）。
    ///
    /// 入参是 `&str`（不收 `&'static str`）：装配期注入的 schema 字面与请求侧的运行期
    /// 文本走同一条构造路径，调用点不提升、不泄漏。摘出的三项复制成 `String`，与文本的
    /// 生命周期无关。
    pub fn from_json(text: &str) -> Option<Schema> {
        let doc: Doc<'_> = serde_json::from_str(text).ok()?;
        let mut enums = Vec::new();
        let mut max_items = Vec::new();
        for (name, field) in doc.properties {
            if !field.choices.is_empty() {
                let choices = field.choices.iter().map(|c| (*c).to_string()).collect();
                enums.push((name.to_string(), choices));
            }
            if let Some(cap) = field.max_items {
                max_items.push((name.to_string(), cap));
            }
        }
        Some(Schema {
            required: doc
                .required
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
            enums,
            max_items,
        })
    }

    /// 载荷不是 JSON 对象时的出声面：视图本身没有必填键 ⇒ 不出声。
    fn missing(&self) -> Result<(), Violation> {
        match self.required.first() {
            Some(name) => Err(Violation::MissingRequired(name.clone())),
            None => Ok(()),
        }
    }
}

/// 客户端闭集复核：对 schema 的 `required` / `enum` / `maxItems` 做显式复核
/// （`specs-merged.md:1994`）。
///
/// 入参面：schema **文本**（运行期可构造，不提升、不 `Box::leak`）+ 载荷**值**。复核覆盖
/// 的只有三项约束，**不是**文法约束解码、也不是通用 JSON Schema 校验器。
///
/// schema 文本不是可解析的 JSON 对象 ⇒ **无可复核的约束** ⇒ `Ok(())`：复核面不承担
/// schema 合法性的判定（请求侧的 schema 合法性在发请求前已查过）。
pub fn check_closed(schema: &str, obj: &serde_json::Value) -> Result<(), Violation> {
    let Some(view) = Schema::from_json(schema) else {
        return Ok(());
    };
    let Some(map) = obj.as_object() else {
        return view.missing();
    };
    for name in &view.required {
        if !map.contains_key(name.as_str()) {
            return Err(Violation::MissingRequired(name.clone()));
        }
    }
    for (path, allowed) in &view.enums {
        let Some(found) = map.get(path.as_str()) else {
            continue;
        };
        let got = found
            .as_str()
            .map_or_else(|| found.to_string(), |text| text.to_string());
        if !allowed.iter().any(|allowed| allowed == &got) {
            return Err(Violation::NotInEnum {
                path: path.clone(),
                got,
            });
        }
    }
    for (path, cap) in &view.max_items {
        let Some(found) = map.get(path.as_str()) else {
            continue;
        };
        let Some(items) = found.as_array() else {
            continue;
        };
        if items.len() > *cap {
            return Err(Violation::TooManyItems {
                path: path.clone(),
                n: items.len(),
                cap: *cap,
            });
        }
    }
    Ok(())
}

/// 结构化输出 schema 注册表：装配期构造的 owned 表，由 `app::wiring` 注入。
///
/// **非模块级全局**：本 crate 零模块级 `static`，表由持有者持有。
#[derive(Clone, Debug)]
pub struct Registry {
    /// 位点 → schema 文本（真源在装配期注入的表里，不在本模块内联字面）。
    map: HashMap<Site, &'static str>,
}

impl Registry {
    /// 装配期构造：调用方（`app::wiring`）把各相的 schema 字面注入本表。
    ///
    /// 同一位点重复登记时后者覆盖前者（装配期自检口径，不是运行期语义）。
    #[must_use]
    pub fn new(entries: &[(Site, &'static str)]) -> Registry {
        let mut map = HashMap::with_capacity(entries.len());
        for (site, schema) in entries {
            map.insert(*site, *schema);
        }
        Registry { map }
    }

    /// 取某位点的 schema；未登记 ⇒ `None`。
    pub fn schema_for(&self, site: Site) -> Option<&'static str> {
        match site {
            Site::JudgeClassify => self.map.get(&Site::JudgeClassify).copied(),
            Site::JudgeCause => self.map.get(&Site::JudgeCause).copied(),
            Site::JudgeConsequences => self.map.get(&Site::JudgeConsequences).copied(),
            Site::JudgeAgency => self.map.get(&Site::JudgeAgency).copied(),
            Site::NarratorChapter => self.map.get(&Site::NarratorChapter).copied(),
            Site::PolishRewrite => self.map.get(&Site::PolishRewrite).copied(),
            Site::PolishPairwise => self.map.get(&Site::PolishPairwise).copied(),
            Site::ChaptersReflection => self.map.get(&Site::ChaptersReflection).copied(),
            Site::ReconcileJudge => self.map.get(&Site::ReconcileJudge).copied(),
            Site::ReconcileCoverage => self.map.get(&Site::ReconcileCoverage).copied(),
            Site::ReconcileCove => self.map.get(&Site::ReconcileCove).copied(),
            Site::ConstructionJudge => self.map.get(&Site::ConstructionJudge).copied(),
            Site::ConstructionProfileConsistency => {
                self.map.get(&Site::ConstructionProfileConsistency).copied()
            }
            Site::ConstructionRelationDynamics => {
                self.map.get(&Site::ConstructionRelationDynamics).copied()
            }
            Site::ConstructionInsight => self.map.get(&Site::ConstructionInsight).copied(),
            Site::ConstructionIdentityBatch => {
                self.map.get(&Site::ConstructionIdentityBatch).copied()
            }
            Site::ConstructionIdentitySingle => {
                self.map.get(&Site::ConstructionIdentitySingle).copied()
            }
            Site::ConstructionPsychoanalyticScreen => self
                .map
                .get(&Site::ConstructionPsychoanalyticScreen)
                .copied(),
            Site::ConstructionAgentTurnSelect => {
                self.map.get(&Site::ConstructionAgentTurnSelect).copied()
            }
            Site::ConstoryDimension => self.map.get(&Site::ConstoryDimension).copied(),
            Site::ForeshadowPropose => self.map.get(&Site::ForeshadowPropose).copied(),
            Site::ForeshadowProposeFromEvents => {
                self.map.get(&Site::ForeshadowProposeFromEvents).copied()
            }
            Site::ForeshadowUpdate => self.map.get(&Site::ForeshadowUpdate).copied(),
            Site::DossierPatch => self.map.get(&Site::DossierPatch).copied(),
            Site::WorldlayersPatch => self.map.get(&Site::WorldlayersPatch).copied(),
            Site::PersonalityReflect => self.map.get(&Site::PersonalityReflect).copied(),
            Site::KnowledgeCompress => self.map.get(&Site::KnowledgeCompress).copied(),
            Site::KnowledgeDetectBlanks => self.map.get(&Site::KnowledgeDetectBlanks).copied(),
            Site::KnowledgeFill => self.map.get(&Site::KnowledgeFill).copied(),
            Site::LacanPrimaryImage => self.map.get(&Site::LacanPrimaryImage).copied(),
            Site::StateBranchReport => self.map.get(&Site::StateBranchReport).copied(),
            Site::CombatNarrate => self.map.get(&Site::CombatNarrate).copied(),
            Site::GraphopsSummarizeHierarchy => {
                self.map.get(&Site::GraphopsSummarizeHierarchy).copied()
            }
            Site::TriggerShape => self.map.get(&Site::TriggerShape).copied(),
            Site::QuoteSpeaker => self.map.get(&Site::QuoteSpeaker).copied(),
            Site::PolishChunk => self.map.get(&Site::PolishChunk).copied(),
            Site::BaselineDerive => self.map.get(&Site::BaselineDerive).copied(),
            Site::PersonaPatch => self.map.get(&Site::PersonaPatch).copied(),
            Site::ReviewLink => self.map.get(&Site::ReviewLink).copied(),
            Site::ReviewRelation => self.map.get(&Site::ReviewRelation).copied(),
            Site::ReviewDefense => self.map.get(&Site::ReviewDefense).copied(),
        }
    }
}

/// schema 文本的解析面（内部件）：只取复核所需的三项，其余键一律忽略。
#[derive(Deserialize)]
struct Doc<'a> {
    /// `required`：必填键名表。
    #[serde(default, borrow)]
    required: Vec<&'a str>,
    /// `properties`：属性名 → 该属性的约束。
    #[serde(default, borrow)]
    properties: BTreeMap<&'a str, Field<'a>>,
}

/// 单个属性的约束（内部件）。
#[derive(Deserialize)]
struct Field<'a> {
    /// `enum`：允许取值表。
    #[serde(default, rename = "enum", borrow)]
    choices: Vec<&'a str>,
    /// `maxItems`：长度上限。
    #[serde(default, rename = "maxItems")]
    max_items: Option<usize>,
}
