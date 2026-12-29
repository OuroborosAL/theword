//! 生产侧闭集与契约常量。

use serde::{Deserialize, Serialize};

/// 闭集生成宏：输入是一张 (变体名, 落盘串) 表，输出变体 + `#[serde(rename)]` + `ALL` +
/// 读侧诊断切片 `WIRE` + `const fn as_str` + `TryFrom<&str>`。
///
/// 这张表是唯一输入——手写字面从「N 个 rename + N 个 match 臂 + N 个 ALL 元素」降到
/// N 行；落盘串也不得在闭集外另抄一份（`WIRE` 与 `TryFrom` 都由同一张表展开）。
///
/// 展开点须在作用域内可见 `serde::Serialize` 与 `serde::Deserialize`（`derive` 与
/// `#[serde(rename)]` 都按展开点的名字解析）。
#[macro_export]
macro_rules! wire_closed_set {
    ($name:ident { $($variant:ident => $wire:literal),+ $(,)? }) => {
        #[doc = concat!("闭集 [`", stringify!($name), "`]：落盘串即契约，表外串在 `TryFrom` 期即拒。")]
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
        pub enum $name {
            $(
                #[doc = concat!("落盘串 `", $wire, "`。")]
                #[serde(rename = $wire)]
                $variant,
            )+
        }

        impl $name {
            /// 变体序 = 表序；`ALL.len()` 就是变体数，计数不另写。
            pub const ALL: &'static [$name] = &[$($name::$variant),+];

            /// 读侧诊断切片：与变体表同源（同一张表展开），不是第二份手写字面。
            pub const WIRE: &'static [&'static str] = &[$($wire),+];

            /// 该变体的落盘串。
            pub const fn as_str(self) -> &'static str {
                match self {
                    $($name::$variant => $wire,)+
                }
            }
        }

        impl TryFrom<&str> for $name {
            type Error = $crate::schema::error::Error;

            fn try_from(s: &str) -> Result<Self, Self::Error> {
                match s {
                    $($wire => Ok($name::$variant),)+
                    _ => Err($crate::schema::error::Error(format!(
                        "unknown {}: {s}", stringify!($name)
                    ))),
                }
            }
        }
    };
}

crate::wire_closed_set!(Type {
    State => "state",
    Event => "event",
    Act => "act",
    Speech => "speech",
    Fact => "fact",
    Turn => "turn",
    TurnAbort => "turn_abort",
});

crate::wire_closed_set!(Bond {
    Causes => "causes",
    Precedes => "precedes",
    About => "about",
    PartOf => "part_of",
});

crate::wire_closed_set!(Axis {
    Act => "act",
    Speech => "speech",
    Death => "death",
    Remove => "remove",
    Ledger => "ledger",
    Finding => "finding",
});

crate::wire_closed_set!(Sort {
    Scalar => "scalar",
    List => "list",
    Bool => "bool",
    Map => "map",
});

crate::wire_closed_set!(Model {
    JudgeClassify => "judge.classify",
    JudgeCause => "judge.cause",
    JudgeConsequences => "judge.consequences",
    JudgeAgency => "judge.agency",
    PlannerPropose => "planner.propose",
    NarratorChapter => "narrator.chapter",
    PolishRewrite => "polish.rewrite",
    PolishPairwise => "polish.pairwise",
    ChaptersReflection => "chapters.reflection",
    ReconcileJudge => "reconcile.judge",
    ReconcileCoverage => "reconcile.coverage",
    ReconcileCove => "reconcile.cove",
    ConstructionJudge => "construction.judge",
    ConstructionProfileConsistency => "construction.profile_consistency",
    ConstructionRelationDynamics => "construction.relation_dynamics",
    ConstructionInsight => "construction.insight",
    ConstructionIdentityBatch => "construction.identity_batch",
    ConstructionIdentitySingle => "construction.identity_single",
    ConstructionPsychoanalyticScreen => "construction.psychoanalytic_screen",
    ConstructionAgentTurnSelect => "construction.agent_turn_select",
    ConstoryDimension => "constory.dimension",
    ForeshadowPropose => "foreshadow.propose",
    ForeshadowProposeFromEvents => "foreshadow.propose_from_events",
    ForeshadowUpdate => "foreshadow.update",
    DossierPatch => "dossier.patch",
    WorldlayersPatch => "worldlayers.patch",
    PersonalityReflect => "personality.reflect",
    KnowledgeCompress => "knowledge.compress",
    KnowledgeDetectBlanks => "knowledge.detect_blanks",
    KnowledgeFill => "knowledge.fill",
    LacanPrimaryImage => "lacan.primary_image",
    StateBranchReport => "state.branch_report",
    CombatNarrate => "combat.narrate",
    GraphopsSummarizeHierarchy => "graphops.summarize_hierarchy",
    TriggerShape => "trigger.shape",
    QuoteSpeaker => "quote.speaker",
    PolishChunk => "polish.chunk",
    BaselineDerive => "world.baseline",
    PersonaPatch => "construction.persona_patch",
    ReviewLink => "review.link",
    ReviewRelation => "review.relation",
    ReviewDefense => "review.defense",
});

/// 推理域闭集：两值（总纲 §11.2.2）。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Domain {
    /// 解构域（`decon`）。
    Decon,
    /// 故事生成域（`storygen`）。
    Storygen,
}

/// 读侧诊断切片：由同名闭集派生（不是第二份手写字面），常量名与用途不变。
pub const ATOM_TYPES: &[&str] = Type::WIRE;
/// 边关系诊断切片：由 [`Bond`] 派生。
pub const EDGE_RELS: &[&str] = Bond::WIRE;
/// 事件类诊断切片：由 [`Axis`] 派生。
pub const EVENT_KINDS: &[&str] = Axis::WIRE;
/// 条目类型诊断切片：由 [`Sort`] 派生。
pub const ENTRY_TYPES: &[&str] = Sort::WIRE;

/// `When` 的三键闭集（`turn` / `hour` / `tick`，总纲 §3.2.6）。
pub const WHEN_KEYS: &[&str] = &["turn", "hour", "tick"];

/// 契约版本、日长与夜阈：定义点已迁入 `crate::schema::tuning`（总纲 §4.0「数值可调项单源」）。
///
/// 本处只做**路径再导出**：既有引用路径 `crate::schema::consts::SCHEMA_VERSION` /
/// `crate::schema::consts::HOURS_PER_DAY` / `crate::schema::consts::DARK_LIGHT` 不变，
/// 定义点与文档正文见 [`crate::schema::tuning`]。
pub use crate::schema::tuning::{DARK_LIGHT, HOURS_PER_DAY, SCHEMA_VERSION};

/// 单回合最大前向小时数 = `HOURS_PER_DAY / 2.0`（即 12.0）。
pub const MAX_FORWARD_HOURS: f64 = HOURS_PER_DAY / 2.0;

/// 流名闭集：六项，成员逐条列死（不留自拟空间）。
pub const STREAM_NAMES: [&str; 6] = ["schedule", "economy", "crowd", "weather", "space", "test"];

/// 分区名闭集：十二项，成员逐条列死（checkpoint 的 `partitions` 键 ⊆ 本闭集）。
///
/// `cfg` 是**恢复期配置分区**：世界装配的八段业务配置随断点档走，
/// `world::asm::engine::resume` 经该分区回填配置（无档配置即无从恢复）。
pub const PARTITIONS: &[&str] = &[
    "rng", "space", "objects", "weather", "economy", "agents", "skills", "crowd", "ledger",
    "clock", "memgraph", "cfg",
];

// ---------------------------------------------------------------------------
// 位点归属分区表
// ---------------------------------------------------------------------------
//
// 把 [`Model::ALL`] 划分成**互不相交**的归属片，每片一个归属 crate。
// 本表只声明「该位点的系统提示词与回包契约由哪个 crate 持有」，
// **不持任何提示词或 schema 字面**（提示词字面住在归属 crate 内）。
//
// 它是「一位点一套提示词与回包契约」这条全局不变式的载体：同一位点只有一个归属
// ⇒ 不可能两个 crate 同时为同一位点写互斥契约。
// **新增 `Model` 变体必须同时归类**，否则本表的完备性测试失败
// （跨 crate 版「漏登记即失败」，见 `specs/narrative_core.md` §1.6 D9 / D10）。
//
// 分区判据（唯一口径）：**该位点的系统提示词与回包契约字面实际住在哪个 crate**。
// 消费方（谁发请求、谁读回包）不是判据——同一请求可被多个 crate 发起，
// 但提示词与契约只许有一处定义。

/// 叙事核心自持位点：提示词与契约住在 `narrative_core` 内
/// （`tasks/overrides` 的注册表与 `tasks/psyche` / `tasks/batched` 的 schema 字面）。
pub const OWNED_BY_CORE: &[Model] = &[
    Model::ConstructionAgentTurnSelect,
    Model::ConstructionInsight,
    Model::ConstructionPsychoanalyticScreen,
    Model::GraphopsSummarizeHierarchy,
    Model::KnowledgeDetectBlanks,
    Model::KnowledgeFill,
    Model::PolishChunk,
    Model::PolishPairwise,
    Model::QuoteSpeaker,
    Model::ReconcileCoverage,
    Model::ReconcileCove,
    Model::StateBranchReport,
    Model::TriggerShape,
];

/// 叙事侧自持位点：提示词与契约住在 `narrative_agent` 内
/// （`persona` / `construction` / `personality_evolution` / `psyche_conf` / `combat`）。
pub const OWNED_BY_AGENT: &[Model] = &[
    Model::CombatNarrate,
    Model::ConstructionIdentityBatch,
    Model::ConstructionIdentitySingle,
    Model::ConstructionJudge,
    Model::ConstructionProfileConsistency,
    Model::ConstructionRelationDynamics,
    Model::PersonalityReflect,
    Model::PersonaPatch,
];

/// 叙事模拟侧自持位点：提示词与契约住在 `narrative_sim` 内
/// （`narrator` / `worldmodel`）。
pub const OWNED_BY_SIM: &[Model] = &[Model::BaselineDerive, Model::NarratorChapter];

/// 小说侧自持位点：提示词与契约住在 `novel` 内
/// （`foreshadow` / `constory` / `writers_room` / `review` / `dossier` / `worldlayers` /
/// `polish` / `reconcile`）。
pub const OWNED_BY_NOVEL: &[Model] = &[
    Model::ChaptersReflection,
    Model::ConstoryDimension,
    Model::DossierPatch,
    Model::ForeshadowPropose,
    Model::ForeshadowProposeFromEvents,
    Model::ForeshadowUpdate,
    Model::PolishRewrite,
    Model::ReviewDefense,
    Model::ReviewLink,
    Model::ReviewRelation,
    Model::WorldlayersPatch,
];

/// 推演四步自持位点：真源在 `world::mech::judge`（世界侧禁依赖叙事侧 crate，
/// `02-crate与目标文件.md:163`）。
pub const OWNED_BY_WORLD_MECH: &[Model] = &[
    Model::JudgeAgency,
    Model::JudgeCause,
    Model::JudgeClassify,
    Model::JudgeConsequences,
];

/// 组合根自持位点：提示词与契约住在 `app` 内（`planner`）。
pub const OWNED_BY_APP: &[Model] = &[Model::PlannerPropose];

/// 无生产调用方（位点已定义但无消费方持有其提示词与契约）。
///
/// `KnowledgeCompress` / `LacanPrimaryImage` 落在这里的理由：全仓**没有任何 LLM 调用**用
/// 这两个位点——`mind::sim::knowledge` 与 `story_memory` 只把 `KnowledgeCompress` 当
/// `Ctx.kind` 诊断标签（降级账的上下文三元组，代码自述「规格未给本模块的位点名，故取
/// 本 kind」），`mind::sim::lacan` 是零 LLM 的纯规则模块（模块头自述四件纯规则）。
/// 二者都**无提示词、无回包契约**，故不归任何持有片；将来真接 LLM 时再归类。
pub const OWNED_BY_NONE: &[Model] = &[
    Model::KnowledgeCompress,
    Model::LacanPrimaryImage,
    // `ReconcileJudge`：`novel::reconcile::judge` 的签名里**没有 `Port`**（规格
    // `specs/novel.md:477-481` 的签名面），判官臂结构性缺席 ⇒ 该位点只被当 `Ctx.kind`
    // 降级标签用，全仓无提示词、无回包契约（本轮复评抓出的「空声明」）。
    Model::ReconcileJudge,
];
