//! 实体类型本体：编译期 `const` 表 + 规范化函数（零 IO、零状态）。
//!
//! 参照实现的对应形态：`storygen/ontology.py:22-30`（运行期数据文件
//! `data/entity_ontology.json` 的三层结构与默认类型集 `person` / `place` / `organization` /
//! `object` / `time` / `unknown`）、`:32-34`（别名表与 `canon_type`）。目标件把同一张表以
//! `const` 内联（`02-crate与目标文件.md:32`：`const` 不受只读登记表约束；本 crate 零模块级
//! `static`、零运行期读文件）。

/// 实体类型的规范集（编译期常量，非运行期数据文件；本 crate 零 IO）。
///
/// 逐字取参照实现 `storygen/ontology.py:30` 的默认类型集。
pub const ENTITY_TYPES: &[&str] = &[
    "person",
    "place",
    "organization",
    "object",
    "time",
    "unknown",
];

/// 标签 → 规范类型的别名映射（编译期常量）。
pub const ENTITY_TYPE_ALIASES: &[(&str, &str)] = &[
    // 人 → person
    ("人", "person"),
    ("人物", "person"),
    ("角色", "person"),
    ("主角", "person"),
    ("protagonist", "person"),
    // 地 → place
    ("地点", "place"),
    ("场所", "place"),
    ("地名", "place"),
    ("位置", "place"),
    ("location", "place"),
    // 组织 → organization
    ("组织", "organization"),
    ("团体", "organization"),
    ("机构", "organization"),
    ("org", "organization"),
    ("company", "organization"),
    // 物 → object
    ("物品", "object"),
    ("物件", "object"),
    ("道具", "object"),
    ("item", "object"),
    // 时 → time
    ("时间", "time"),
    ("时刻", "time"),
    ("日期", "time"),
    // 未知 → unknown
    ("未知", "unknown"),
];

/// 自由标签 → 规范类型：命中规范类型或别名 → `Some(规范类型)`；未收录 → `None`。
///
/// 未收录的处置由调用方按宽松 / 严格口径决定，本件不给默认类型（缺失纪律：
/// `05-涌现叙事与小说构造.md:232`）。标签首尾空白按参照实现 `storygen/ontology.py:36`
/// 裁掉。
#[must_use]
pub fn canon_type(label: &str) -> Option<&'static str> {
    let label = label.trim();
    ENTITY_TYPES
        .iter()
        .copied()
        .find(|canon| *canon == label)
        .or_else(|| {
            ENTITY_TYPE_ALIASES
                .iter()
                .find(|(alias, _)| *alias == label)
                .map(|(_, canon)| *canon)
        })
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use super::{ENTITY_TYPE_ALIASES, ENTITY_TYPES, canon_type};

    #[test]
    fn every_canonical_type_maps_to_itself() {
        for canon in ENTITY_TYPES {
            assert_eq!(canon_type(canon).unwrap(), *canon);
        }
    }

    #[test]
    fn every_alias_maps_to_its_canonical() {
        for (alias, canon) in ENTITY_TYPE_ALIASES {
            assert_eq!(canon_type(alias).unwrap(), *canon);
        }
    }

    #[test]
    fn unknown_label_has_no_default() {
        assert_eq!(canon_type("not-a-type"), None);
        assert_eq!(canon_type(""), None);
    }

    #[test]
    fn label_is_trimmed_before_lookup() {
        assert_eq!(canon_type("  person  ").unwrap(), "person");
    }
}
