//! 小说构造与验收（L6）：模板树与运行时、剧情链、弧线预演、按章名单、章节闸、伏笔账、
//! 现实原则对账、跨章漂移、五维一致性、文风闭环、编剧室裁决、AI 味信号、九道闸修订、
//! 复核、世界卡、设定分层、升华出口、最小样例、验收汇总面。
//!
//! 写调用面恒为空：`novel` 只产出派生产物的值，落盘去向由组合根 `app::wiring` 决定
//! （`02-crate与目标文件.md:354`）。

#![forbid(unsafe_code)]
#![warn(unreachable_pub)]
#![warn(missing_debug_implementations)]
#![warn(missing_docs)]

/// crate 级错误面：`Error` 七变体的唯一定义处（本 crate 的最底模块）。
pub mod error;

// S7 构造子层（`00-实施总纲.md:458`）：弧线预演与按章激活先落地；其余模块按
// `specs/novel.md` §2 的实现顺序逐片追加，本文件只追加声明行，不动既有行。
/// 弧线预演：整弧的节拍预演与产出。
pub mod arc_rehearsal;
/// 按章激活名单：哪一章该让谁上场。
pub mod chapter_cast;

// 本片追加（`specs/novel.md` §2 表第 7/8 行）：
/// 章节规则闸：`check` / `commit` / `precheck_plan` / `capacity_check` / `six_dim_check`。
pub mod chapter_gate;
/// 伏笔账：开卷提议 → 逐章更新 → 写作前警告 → 大纲对账。
pub mod foreshadow;

// 本片追加（`specs/novel.md` §2 表的模板树三件）：
/// 剧情模板树与拼接三法则、心理需求派生、枢纽断言与连接段简报。
pub mod plot_chain;
/// 大纲模板树：精神分析状态快照、模板闸、真数据打分、链选型与章节槽位填充。
pub mod template_outline;
/// 模板库运行时：三节模板的读取、最近原型匹配与精神分析闸裁决。
pub mod template_runtime;

// 本片追加（`specs/novel.md` §2 表第 9/10 行，S8 文本/验收子层）：
/// ConStory 五维一致性验收：`five_dims` 闸面入口。
pub mod constory;
/// 现实原则对账：逐句来源锚 + 覆盖率 + 幻觉率 + 得分。
pub mod reconcile;

// 本片追加（`specs/novel.md` §2 表第 15/16 行，S8 文本/验收子层）：
/// 人工复核通道：事件链 / 关系三元 / 防御重大性三处复核。
pub mod review;
/// 九道闸修订：`guarded_revise` 是「LLM 有权改写正文」的唯一场合，所有改写默认不被信任。
pub mod revision;

// 本片追加（`specs/novel.md` §2 表第 21 行，S9 升华出口）：
/// 升华出口：`novel` 的唯一公开总入口（五源组装 → LLM 修润 → 双闸 → 最多 2 次打回）。
pub mod polish;

// 本片追加（`specs/novel.md` §2 表第 17/18 行，S8 文本/验收子层）：
/// 世界卡维护：三桶状态卡、patch 五语义合并、章节定稿后出 patch、写前注入的人读摘要。
pub mod dossier;
/// 世界设定分层：三层视图、分层上下文、单条设定改动校验、五段式更新。
pub mod worldlayers;

// 本片追加（`specs/novel.md` §2 表第 11/12 行，S8 文风闭环的规则面）：
/// 去 AI 味规则信号：四路纯公式信号 + 一个综合输出名，零词表。
pub mod prose_signals;
/// 文风闭环：抽取 → 编译剖面 → 走样检测三步，纯机械、零 LLM、零词表。
pub mod stylechain;

// 本片追加（`specs/novel.md` §2 表第 13/14 行，S8 文本/验收子层）：
/// 跨章漂移账：`Ledger` 的 `observe` / `ranked` / `directive`，漂移类型取
/// `narrative_primitives::textsets::Kind`（novel 侧不另立漂移类型闭集）。
pub mod drift;
/// 编剧室式裁决：事实官 / 人格官 / 文风官三角色，意见 id 由角色与问题内容派生。
pub mod writers_room;

// 本片追加（`specs/novel.md` §2 表第 19/20 行，S8 文本/验收子层）：
/// 小说验收汇总面：闸名 → 结论的单一汇总体。
pub mod acceptance;
/// 章节级进度持久化与断点续写：append-only 的 canonical JSONL 进度行。
pub mod progress;

// 显式白名单（逐名列出，禁通配再导出）：逐字照 `specs/novel.md:161-164`
// （`09-能力-小说与解构链.md:235-260`）。`chapter_gate::Outcome` 与 `polish::Outcome` 同名，
// 故 `polish` 侧以 `as Polished` 取别名区分，crate 根的 `Outcome` 指向 `chapter_gate::Outcome`
// （`specs/novel.md:169`「同名别名规则」）；消费方（`app`）经 crate 根路径引用
// （`novel::Polished` / `novel::Verdict`），不写 polish 模块全路径。
//
// 追加一条（`specs/novel.md` §1.8 F16 的落定：关系条目键的形状由本 crate 内**一个共享常量**
// 单源持有，落点取 crate 根可见的一处常量，故归入本白名单）：`REL_KEY_SEP` 是该常量的
// crate 根路径，定义点见 [`dossier::REL_KEY_SEP`]。它是 crate 内三处消费面
// （`dossier` / `worldlayers` / `chapter_gate`）共享的同一份字面，不各写第二份。
pub use chapter_gate::{Outcome, Plan, Result, Why};
pub use dossier::REL_KEY_SEP;
pub use error::Error;
pub use polish::{Outcome as Polished, Verdict};
