//! 闸维度与漂移类型的闭集（零词表）。
//!
//! 零词表：维度名与漂移名的单源就是下面两个 `enum`（`08:1816`、`:1787`），不另立第二份
//! 字符串清单——「词表件名 / 字符串清单常量」类名字在本 crate 内零命中
//! （`11-验收判据.md:226`、`02-crate与目标文件.md:533`）。落盘词面逐条写死在各闭集自己的
//! `as_str` / `TryFrom` 臂里，与变体名一一对应。

use serde::{Deserialize, Serialize};

/// 六维闭集：变体名与落盘串一一对应，串名由 [`Dim::as_str`] 给出。
///
/// 变体序即门序（`08-能力-底座与叙事侧.md:1786-1790`）：`Location` / `Knowledge` /
/// `Timeline` / `Relation` / `Item` / `Continuity`。本类型不带 serde 派生（规格 §3
/// `textsets.rs` 的 derive 面逐字如此）。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Dim {
    /// 地点维；落盘串 `location`。
    Location,
    /// 知识维；落盘串 `knowledge`。
    Knowledge,
    /// 时间线维；落盘串 `timeline`。
    Timeline,
    /// 关系维；落盘串 `relation`。
    Relation,
    /// 物品维；落盘串 `item`。
    Item,
    /// 连续性维；落盘串 `continuity`。
    Continuity,
}

impl Dim {
    /// 六项，变体序即门序。
    ///
    /// 计数不另写：`ALL.len()` 就是维数（`08-能力-底座与叙事侧.md:1788`）。
    pub const ALL: &'static [Dim] = &[
        Dim::Location,
        Dim::Knowledge,
        Dim::Timeline,
        Dim::Relation,
        Dim::Item,
        Dim::Continuity,
    ];

    /// 落盘串（与变体名一一对应）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Dim::Location => "location",
            Dim::Knowledge => "knowledge",
            Dim::Timeline => "timeline",
            Dim::Relation => "relation",
            Dim::Item => "item",
            Dim::Continuity => "continuity",
        }
    }
}

impl TryFrom<&str> for Dim {
    /// 错误型是单元 `()`（`08-能力-底座与叙事侧.md:1798-1801` 逐字），
    /// 不是本 crate 的错误面（本 crate 无 crate 级错误根）。
    type Error = ();

    /// 落盘串 → 维度变体；表外串即 `Err(())`（`Dim::try_from("unknown-dim")` 必须失败）。
    fn try_from(s: &str) -> Result<Self, Self::Error> {
        match s {
            "location" => Ok(Dim::Location),
            "knowledge" => Ok(Dim::Knowledge),
            "timeline" => Ok(Dim::Timeline),
            "relation" => Ok(Dim::Relation),
            "item" => Ok(Dim::Item),
            "continuity" => Ok(Dim::Continuity),
            _ => Err(()),
        }
    }
}

/// 跨章漂移的类型闭集：变体即漂移种类，`Entry.kind` 的字段类型。
///
/// 变体序即账序（`08-能力-底座与叙事侧.md:1806-1811`）：`LocationDrift` /
/// `KnowledgeDrift` / `TimelineDrift` / `RelationDrift` / `ItemDrift` /
/// `ContinuityDrift`。落盘词面是变体名的 snake_case，与 `Dim` 同形
/// （变体名与落盘串一一对应，`08:1787`、`:1803`）——serde 派生带
/// `#[serde(rename = "…")]` 逐变体写死，序列化面即 snake_case。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Kind {
    /// 人物地点漂移；落盘串 `location_drift`。
    #[serde(rename = "location_drift")]
    LocationDrift,
    /// 认知漂移；落盘串 `knowledge_drift`。
    #[serde(rename = "knowledge_drift")]
    KnowledgeDrift,
    /// 时间线漂移；落盘串 `timeline_drift`。
    #[serde(rename = "timeline_drift")]
    TimelineDrift,
    /// 关系漂移；落盘串 `relation_drift`。
    #[serde(rename = "relation_drift")]
    RelationDrift,
    /// 事实不一致累积（物品维漂移）；落盘串 `item_drift`。
    #[serde(rename = "item_drift")]
    ItemDrift,
    /// 连续性漂移；落盘串 `continuity_drift`。
    #[serde(rename = "continuity_drift")]
    ContinuityDrift,
}

impl Kind {
    /// 六项，变体序即账序。
    ///
    /// 计数不另写：`ALL.len()` 就是漂移类数（`08-能力-底座与叙事侧.md:1809`）。
    pub const ALL: &'static [Kind] = &[
        Kind::LocationDrift,
        Kind::KnowledgeDrift,
        Kind::TimelineDrift,
        Kind::RelationDrift,
        Kind::ItemDrift,
        Kind::ContinuityDrift,
    ];

    /// 落盘串（与变体名一一对应，snake_case）。
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::LocationDrift => "location_drift",
            Kind::KnowledgeDrift => "knowledge_drift",
            Kind::TimelineDrift => "timeline_drift",
            Kind::RelationDrift => "relation_drift",
            Kind::ItemDrift => "item_drift",
            Kind::ContinuityDrift => "continuity_drift",
        }
    }
}

#[cfg(test)]
mod tests {
    #![expect(clippy::unwrap_used, reason = "测试")]

    use support::assert_matches;

    use super::{Dim, Kind};

    #[test]
    fn dim_all_is_six_in_gate_order() {
        assert_eq!(Dim::ALL.len(), 6);
        assert_eq!(
            Dim::ALL.to_vec(),
            vec![
                Dim::Location,
                Dim::Knowledge,
                Dim::Timeline,
                Dim::Relation,
                Dim::Item,
                Dim::Continuity,
            ]
        );
    }

    #[test]
    fn kind_all_is_six_in_ledger_order() {
        assert_eq!(Kind::ALL.len(), 6);
        assert_eq!(
            Kind::ALL.to_vec(),
            vec![
                Kind::LocationDrift,
                Kind::KnowledgeDrift,
                Kind::TimelineDrift,
                Kind::RelationDrift,
                Kind::ItemDrift,
                Kind::ContinuityDrift,
            ]
        );
    }

    #[test]
    fn dim_wire_round_trips() {
        let wires: Vec<&'static str> = Dim::ALL.iter().map(|dim| dim.as_str()).collect();
        assert_eq!(
            wires,
            vec![
                "location",
                "knowledge",
                "timeline",
                "relation",
                "item",
                "continuity",
            ]
        );
        for dim in Dim::ALL {
            assert_eq!(Dim::try_from(dim.as_str()).unwrap(), *dim);
        }
    }

    #[test]
    fn kind_wire_round_trips() {
        let wires: Vec<&'static str> = Kind::ALL.iter().map(|kind| kind.as_str()).collect();
        assert_eq!(
            wires,
            vec![
                "location_drift",
                "knowledge_drift",
                "timeline_drift",
                "relation_drift",
                "item_drift",
                "continuity_drift",
            ]
        );
        for kind in Kind::ALL {
            let json = serde_json::to_string(kind).unwrap();
            assert_eq!(json, format!("\"{}\"", kind.as_str()));
            let back: Kind = serde_json::from_str(&json).unwrap();
            assert_eq!(back, *kind);
        }
    }

    #[test]
    fn dim_rejects_unknown_wire() {
        assert_matches!(Dim::try_from("unknown-dim"), Err(()));
    }

    #[test]
    fn kind_serializes_as_snake_case() {
        let json = serde_json::to_string(&Kind::LocationDrift).unwrap();
        assert_eq!(json, "\"location_drift\"");
        let back: Kind = serde_json::from_str("\"continuity_drift\"").unwrap();
        assert_eq!(back, Kind::ContinuityDrift);
    }
}
