//! 人物行为模板库：按画像面的八字段键面索引的行为模板。
//!
//! 三条纪律：
//!
//! 1. **模板是数据，不是闭集**：新增一条模板不改任何 `match`；[`Axis`] 是索引维度闭集
//!    （八字段各自一值），模板条目本身是 [`Template`] 的实例。
//! 2. **模板不携带动作词表**：动作集的唯一闭集是 `mini_goap::Action`
//!    （`02-crate与目标文件.md:562`；`05-涌现叙事与小说构造.md:263`「行动集是类型不是词表……
//!    不存在「谓词字符串 → 动作类别」的第二套分类」）。[`Template`] 没有任何动作 / 谓语字段，
//!    正文只是行为取向的散文提示。
//! 3. **数据面不用模块级 `static`**：本 crate 零只读登记项（`02-crate与目标文件.md:24`、
//!    `:32`），除 `TASK_TABLE` 外全仓零模块级 `static`；模板按 [`catalog`] 每次返回 **owned**
//!    向量（`const` 不受该条约束，但模板正文是 `String`，只能由函数产出）。

use crate::persona::persona::Persona;

/// 模板索引维度：画像面的八字段键面（6 必填 + 2 可选）。
///
/// 键面逐字取 `01-契约与错误面.md:394`；[`Axis::key`] 给出反序列化时用的带点原键
/// （与 L1 `Persona` 的 `#[serde(rename)]` 同源，不另造键名）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// `freud.id`（必填）。
    FreudId,
    /// `freud.core_conflict`（必填）。
    FreudCoreConflict,
    /// `freud.defenses`（必填）。
    FreudDefenses,
    /// `jung.archetype`（必填）。
    JungArchetype,
    /// `jung.individuation_stage`（必填）。
    JungIndividuationStage,
    /// `consistency_rules`（必填）。
    ConsistencyRules,
    /// `freud.superego`（可选）。
    FreudSuperego,
    /// `jung.shadow`（可选）。
    JungShadow,
}

impl Axis {
    /// 八条索引维度的全部取值（变体序 = 键面表的行序）。
    pub const ALL: [Axis; 8] = [
        Axis::FreudId,
        Axis::FreudCoreConflict,
        Axis::FreudDefenses,
        Axis::JungArchetype,
        Axis::JungIndividuationStage,
        Axis::ConsistencyRules,
        Axis::FreudSuperego,
        Axis::JungShadow,
    ];

    /// 该维度的画像键名（带点原键，只用于索引与展示，不参与闭集判别）。
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::FreudId => "freud.id",
            Self::FreudCoreConflict => "freud.core_conflict",
            Self::FreudDefenses => "freud.defenses",
            Self::JungArchetype => "jung.archetype",
            Self::JungIndividuationStage => "jung.individuation_stage",
            Self::ConsistencyRules => "consistency_rules",
            Self::FreudSuperego => "freud.superego",
            Self::JungShadow => "jung.shadow",
        }
    }

    /// 该维度在画像面上是否有取值（可选维度缺省即「无取值」）。
    ///
    /// 必填维度的取值面由 [`Persona`] 的非 `Option` 字段保证（空串仍算「有字段、无内容」，
    /// 按 `is_empty` 判空，不按 `Option`）。
    #[must_use]
    pub fn value_of(self, persona: &Persona) -> Option<&str> {
        match self {
            Self::FreudId => non_empty(&persona.freud_id),
            Self::FreudCoreConflict => non_empty(&persona.freud_core_conflict),
            Self::FreudDefenses => persona.freud_defenses.first().map(String::as_str),
            Self::JungArchetype => non_empty(&persona.jung_archetype),
            Self::JungIndividuationStage => non_empty(&persona.jung_individuation_stage),
            Self::ConsistencyRules => persona.consistency_rules.first().map(String::as_str),
            Self::FreudSuperego => persona.freud_superego.as_deref(),
            Self::JungShadow => persona.jung_shadow.as_deref(),
        }
    }
}

/// 空串按「无取值」处理（画像面允许空串，语义上等同于未填）。
fn non_empty(text: &str) -> Option<&str> {
    if text.trim().is_empty() {
        None
    } else {
        Some(text)
    }
}

/// 一条人物行为模板：索引维度 + 行为取向提示。
///
/// **没有动作字段**：动作集只在 `mini_goap::Action`（`02-crate与目标文件.md:562`），
/// 本类型不得携带「谓词字符串 → 动作类别」的第二套分类
/// （`05-涌现叙事与小说构造.md:263`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Template {
    /// 索引维度（画像八字段键面之一）。
    pub axis: Axis,
    /// 行为取向提示（散文，不含动作类别枚举）。
    pub guidance: String,
}

impl Template {
    /// 新模板：索引维度 + 取向提示。
    #[must_use]
    pub fn new(axis: Axis, guidance: impl Into<String>) -> Self {
        Self {
            axis,
            guidance: guidance.into(),
        }
    }
}

/// 模板库全量：每次返回 owned 向量（数据面不落模块级 `static`）。
///
/// 模板是数据不是闭集：往表里加条目只改本函数，不改任何 `match`。
#[must_use]
pub fn catalog() -> Vec<Template> {
    vec![
        Template::new(
            Axis::FreudId,
            "驱力取向保守：先争取当下能拿到的满足，回避需要延迟满足的安排。",
        ),
        Template::new(
            Axis::FreudId,
            "驱力取向外放：主动寻求外部供给，供给不足时立刻改换对象。",
        ),
        Template::new(
            Axis::FreudCoreConflict,
            "冲突表现：在索取与自守之间来回摆动，关键处回避表态。",
        ),
        Template::new(
            Axis::FreudCoreConflict,
            "冲突表现：把冲突转向内部，以自责代替对外争执。",
        ),
        Template::new(
            Axis::FreudDefenses,
            "防御优先：以理智化拆解情绪，把感受讲成套话。",
        ),
        Template::new(
            Axis::FreudDefenses,
            "防御优先：以投射解释他人动机，把自己的意图读进对方。",
        ),
        Template::new(
            Axis::JungArchetype,
            "原型取向：孤儿原型下的自立倾向，不主动依附既有秩序。",
        ),
        Template::new(
            Axis::JungArchetype,
            "原型取向：照顾者原型下的兜底倾向，先补他人的缺口。",
        ),
        Template::new(
            Axis::JungIndividuationStage,
            "个体化早期：人格面具与真实取向的落差尚未被自觉察。",
        ),
        Template::new(
            Axis::JungIndividuationStage,
            "个体化中段：开始承认阴影面的存在，但仍回避公开承认。",
        ),
        Template::new(
            Axis::ConsistencyRules,
            "一致性：被问及与规则冲突的往事时缩短回答，不展开细节。",
        ),
        Template::new(
            Axis::ConsistencyRules,
            "一致性：规则被触碰时先改变话题，第二次触碰才正面回应。",
        ),
        Template::new(
            Axis::FreudSuperego,
            "超我松弛：内在禁令不明显，越界后少有自责。",
        ),
        Template::new(
            Axis::FreudSuperego,
            "超我严苛：以极高的内在标准要求自己，越界后长时间自责。",
        ),
        Template::new(
            Axis::JungShadow,
            "阴影未整合：把不被承认的冲动归因于他人，自己始终清白。",
        ),
        Template::new(
            Axis::JungShadow,
            "阴影已部分整合：在私下承认自己的冲动，公开场合仍否认。",
        ),
    ]
}

/// 按索引维度取模板子集（顺序与 [`catalog`] 一致）。
#[must_use]
pub fn for_axis(axis: Axis) -> Vec<Template> {
    catalog()
        .into_iter()
        .filter(|template| template.axis == axis)
        .collect()
}

/// 按画像面取「已取值的维度」上的模板子集。
///
/// 可选维度缺省（`freud.superego` / `jung.shadow` 为 `None`）时该维度不入选；
/// 必填维度空串同样不入选（[`Axis::value_of`] 的空串口径）。
#[must_use]
pub fn for_persona(persona: &Persona) -> Vec<Template> {
    let present: Vec<Axis> = Axis::ALL
        .into_iter()
        .filter(|axis| axis.value_of(persona).is_some())
        .collect();
    catalog()
        .into_iter()
        .filter(|template| present.contains(&template.axis))
        .collect()
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use super::{Axis, Template, catalog, for_axis, for_persona};
    use crate::persona::persona::Persona;

    /// 画像夹具：六必填齐、两可选缺省。
    fn persona() -> Persona {
        Persona {
            freud_id: String::from("林"),
            freud_core_conflict: String::from("索取与自守"),
            freud_defenses: vec![String::from("理智化")],
            jung_archetype: String::from("孤儿"),
            jung_individuation_stage: String::from("分离"),
            consistency_rules: vec![String::from("不轻信承诺")],
            freud_superego: None,
            jung_shadow: None,
        }
    }

    #[test]
    fn axis_keys_match_persona_serde_keys() {
        // 索引维度与 L1 `Persona` 的序列化键同源（八键逐字相等）。
        // 注意：键集对比须用两可选键**在场**的画像——skip 契约下缺省键不序列化，
        // 但 Axis 域是全 8 键空间（可选键缺省不等于不是合法画像键）。
        let mut full = persona();
        full.freud_superego = Some(String::from("禁忌感"));
        full.jung_shadow = Some(String::from("报复心"));
        let value = serde_json::to_value(&full).unwrap();
        let map = value.as_object().unwrap();
        for axis in Axis::ALL {
            assert!(map.contains_key(axis.key()), "画像面缺键 {}", axis.key());
        }
        assert_eq!(Axis::ALL.len(), map.len());
        // 八条维度两两不同。
        for (index, left) in Axis::ALL.iter().enumerate() {
            for right in Axis::ALL.iter().skip(index + 1) {
                assert_ne!(left.key(), right.key());
            }
        }
    }

    #[test]
    fn every_axis_has_at_least_one_template() {
        let all = catalog();
        let total: usize = Axis::ALL
            .into_iter()
            .map(|axis| {
                let subset = for_axis(axis);
                assert!(!subset.is_empty(), "维度 {} 没有模板", axis.key());
                assert!(subset.iter().all(|t| t.axis == axis));
                subset.len()
            })
            .sum();
        assert_eq!(total, all.len(), "八个维度的模板之和应等于全量");
    }

    #[test]
    fn optional_axes_are_skipped_when_absent() {
        let with_optional = Persona {
            freud_superego: Some(String::from("严苛")),
            ..persona()
        };
        let base = for_persona(&persona());
        let richer = for_persona(&with_optional);
        assert!(richer.len() > base.len(), "可选维度有值时模板应更多");
        assert!(
            base.iter().all(|t| t.axis != Axis::FreudSuperego),
            "缺省的可选维度不应入选"
        );
    }

    #[test]
    fn templates_carry_no_action_vocabulary() {
        // 穷尽解构：`Template` 若多出一个动作 / 谓语字段，本行即编译失败——
        // 这是「模板不得携带动作词表」的编译期判据（`05-涌现叙事与小说构造.md:263`）。
        // 动作集的唯一闭集是 `mini_goap::Action`，本模块不复制第二套分类。
        for template in catalog() {
            let Template { axis: _, guidance } = template;
            assert!(guidance.chars().count() > 4, "模板正文为空或过短");
        }
    }
}
