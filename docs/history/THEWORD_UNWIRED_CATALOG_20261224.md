# `theword` 全量模块接线总览与双项目台账（2026-12-26 终版同步）

> **最新状态**：已完成 **双项目物理切分（`app::worldsim_pipe` 世界推演 + `app::storygen_pipe` 小说生成）**、重复融合（`revision → polish`、`graphops` 伏笔去重、`rep::Guard` 响应清洗）、归档切割与全量接线。非本项目模块（含 `psychepipe` 复用共享原语、`tasks::psyche`、`overrides` 等）已移交 [THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md)。
>
> **总体 `app` 生产链可达率（11 个核心 crate，实盘 BFS 复核）**：
> - 梳理初始：`51 / 130` 模块，`27,509 / 49,864` 行（**`55.2%`**）
> - 当前终态：`103 / 113` 模块，`44,801 / 46,690` 行（**`96.0%`**，**`+40.8%`**；其中本项目范围内除暂缓战斗/画面外已全部接通）
>
> | Crate | 初始可达率 | 当前可达率 | 当前已接 / 总模块 | 说明 |
> |---|---:|---:|---:|---|
> | `kernel_schema` | 98.9% | **100.0%** | 12 / 12 | 共享契约底座 |
> | `kernel_store` | 85.9% | **100.0%** | 7 / 7 | `worldsim` 持久化 |
> | `world_asm` | 100.0% | **100.0%** | 3 / 3 | `worldsim` 装配与回合引擎 |
> | `narrative_agent` | 0.0% | **100.0%** | 8 / 8 | `worldsim` 人格演化 + `storygen` 张力控制（战斗暂归档） |
> | `narrative_sim` | 28.7% | **100.0%** | 16 / 16 | `worldsim` 基线/心智快照 + `storygen` 记忆/导演/成文 |
> | `novel` | 7.7% | **100.0%** | 20 / 20 | `storygen` 全链（含 `writers_room` 与模板树三件套） |
> | `world_mech` | 94.2% | **99.5%** | 11 / 12 | 仅余 `degrade`（编译期 `impl port::Error`） |
> | `kernel_engine` | 97.9% | **98.1%** | 6 / 7 | 仅余 `timeenv`（基准/单测只读查询面） |
> | `llm_client` | 91.3% | **96.3%** | 6 / 7 | 仅余 `budget`（归 `psychepipe` 使用） |
> | `narrative_core` | 26.9% | **84.1%** | 9 / 12 | 原始 BFS 漏跟 `cognition/*` 子模块，业务实际 100% |
> | `narrative_primitives` | 17.3% | **57.7%** | 5 / 9 | 余 4 件全归 `psychepipe` 使用 |

---

## 一、已接通上线的模块清单（累计新增接通 19 个核心模块）

| 模块 | 行数 | 接入点 | 作用与验证 |
|---|---:|---|---|
| `novel::chapter_gate` | 530 | `app::wiring::audit_chapter` ← `app::main::produce` | 在每章升华后跑字数带 + 六维结构闸（`check`），有 `View` 时真执行 |
| `novel::prose_signals` | 369 | `app::wiring::audit_chapter` ← `app::main::produce` | 纯数学四路 AI 味信号（句长 CV、复读 n-gram、对话占比、标点频率）及 `ai_taste_risk` |
| `novel::progress` | 170 | `app::wiring::{load_chapter_progress, save_chapter_progress}` ← `app::main::produce` | 章节级 `chapters.progress.jsonl` 追加式断点进度；续跑自动跳过已 `Committed` 章节，经 `kernel_store::fsio::write_text` 原子落盘 |
| `novel::drift` | 322 | `app::wiring::drift_kind_of` + `app::main::produce` | 跨章漂移累积账（复用 `of_dim` / `of_category` 单源映射）；章末按严重度排序输出 `directive` 打回指令 |
| `world_mech::llmcache` | 354+ | `app::wiring::Asker::{with_judge_cache, attach_judge_cache}` ← `app::main` | `Chain`/`Resume` 自动挂载 `judge_cache.jsonl`；新增异步安全（不跨 `.await` 持锁）`lookup` / `record_ok` / `record_failed` / `drain_corrupt`，并与 `get_or_call` **融合为同一写路径** |
| `novel::chapter_cast` | 275 | `app::wiring::build_chapter_cast` ← `app::main::produce` | 根据窗口事件与 `view.agents()` 生成登场白名单/坐标简报（注入 `polish_cfg.constraints`）并检测 `absent_principals` |
| `novel::reconcile` | 240 | `app::wiring::reconcile_chapter` ← `app::main::produce` | 逐句用 `narrative_primitives::textnorm::anchor_span` 对齐真实事件：命中生成 `<eid>\t<sentence>`，未命中保留裸句计入 `n_exempt`（零伪造 `eid`） |
| `novel::stylechain` | 378 | `app::wiring::{compile_style_baseline, load_style_profile, check_style_consistency}` ← `app::main::produce` | 支持 `<run_dir>/style_ref.txt` 或首章自动建立基线，后续章节零 LLM 检测文风走样 |
| `novel::dossier` | 544 | `app::wiring::{load_dossier_card, save_dossier_card, world_card_constraints, update_world_card_and_layers}` ← `app::main::produce` | `<run_dir>/dossier.json` 原子持久化（`CardWire`/`EntryWire` DTO 零改 `novel` 类型），写前注入 `card_context`，章末合并更新 |
| `novel::worldlayers` | 412 | `app::wiring::{world_card_constraints, update_world_card_and_layers}` ← `app::main::produce` | 复用同一份 `dossier::Card`（零双写），运行 `five_stage_update` 并输出 `layered_context` |
| `novel::foreshadow` | 505 | `app::wiring::seed_foreshadow_ledger` + `app::main::produce` | 从 `View::unresolved_foreshadows()` 零 LLM 建账，`warnings_for` 注入 `polish_cfg.constraints`，章末调 `update_after_chapter` |
| `novel::constory` | 272 | `app::wiring::run_constory` ← `app::main::produce` | 用真实 `window.events` 构造 `Agenda` 跑五维一致性验收 `five_dims` |
| `novel::acceptance` | 56 | `app::wiring::save_acceptance_report` ← `app::main::produce` | 汇总真实五键 `Report`（`gates`/`constory`/`reconcile`/`prose`/`drift`）并原子落盘 `chapter-NNNN.acceptance.json` |
| `novel::writers_room` | 364 | `app::wiring::review_if_needed` ← `app::main::produce` | 智能门控：仅在文风走样 `Error`/`Critical` 或 `ai_taste_risk >= 0.5` 时触发三官审读与 `revision_instruction` |
| `narrative_sim::story_memory` | 731 | `app::wiring::{load_story_memory, save_story_memory, record_and_recall_memory}` ← `app::main::produce` | 只读派生 `story_memory.json` 侧车（绝不写 `kernel_store::state`），复用 `Store::to_dict`/`from_dict`/`build_packet` |
| `narrative_sim::memscore` | 734 | `app::wiring::record_and_recall_memory` | 预建 BM25 倒排索引供回忆包检索 |
| `narrative_sim::graphops` | 293 | `app::wiring::record_and_recall_memory` | 构建窗口事件图并传入 `story_memory::Store::build_packet` 做 PPR |
| `narrative_sim::retrieval` | 305 | `app::wiring::record_and_recall_memory` | 调用 `route_family(query)` 路由检索族 |
| `narrative_primitives::textnorm` | 228 | `app::wiring::reconcile_chapter` | 使用 `anchor_span` 完成诚实句级锚定 |

**实测结果**：
- `tools check-dependency-direction`：**PASS（EXIT 0）**
- `tools check-adapter-readonly`：**PASS（EXIT 0）**
- `cargo test -p app --no-fail-fast`：**`config` 3/3、`exit_code` 4/4、`flint_lifecycle` 8/8 (+1 ignored)、`polish_entry` 3/3、`project_error_root` 4/4、`shutdown` 8/8、`wiring` 11/11（共 41/41 通过 + 1 ignored，0 warnings）**
  - 新增 `extended_novel_and_memory_pipeline_roundtrip` 覆盖 `chapter_cast` / `stylechain` / `dossier` / `worldlayers` / `reconcile` / `story_memory` / `memscore` / `graphops` / `retrieval` / `acceptance` 完整往返！
  - 注：本次在受限环境下须通过 VS `vcvars64.bat` 注入 MSVC `link.exe` 与 `kernel32.lib` 路径以避开 Git `usr/bin/link.exe` 遮蔽。

---

## 一之二、重复 / 双实现融合核查结论

| 重复/双实现对象 | 核查结论 | 已执行处置 |
|---|---|---|
| `kernel_schema::fsio::is_tmp_name` ↔ `kernel_store::fsio::is_tmp_name` | **真重复**（22 行逐字拷贝） | **已融合**：`kernel_schema::fsio::is_tmp_name` 改 `pub`，`kernel_store::fsio` 直接复用 |
| `world_mech::llmcache::get_or_call` ↔ 新异步 `lookup/record_*` | **可合并** | **已融合**：抽取 `lookup_by_key` / `record_ok_key` / `record_failed_key` 单一读写路径 |
| `app::main` `Chain` / `Resume` 缓存挂载 | **已收敛** | 抽出 `Asker::attach_judge_cache(&mut self, path)`，两处共用同一原位挂载逻辑，保留 `drop(asker)` 关闭序 |
| `world_mech::degrade` / `narrative_core::degrade` / `face_bevy::degrade` | **非重复（受 orphan rule / 分层约束）** | `world_mech::degrade` 是 `impl port::Error for world_mech::Error`；`narrative_core::degrade` 是 `WARN_ALLOWLIST` 内的 `strict/degrade_with`；`face_bevy::degrade` 是 Bevy `NonSendMut` 包装，不能强行跨 crate 合并 |
| `narrative_core::llm` ↔ `llm_client::client` | **非纯重复** | `narrative_core::llm` 是泛型 `P: Port` 门面（供测试注入 `Fake: Port`），而 `llm_client::client` 是具体 HTTP 实现；维持分工 |
| `face_bevy::plugins::obsface_plugin::Row` ↔ `kernel_schema::model::Event` | **类型不兼容** | 前者 `when.turn: u32, death: bool`，后者 `when.turn: i64, death: Option<bool>`，且 `face_bevy/tests/hud.rs` 锁定前者；待后续启用 `face_bevy` 渲染时统一 |
| `kernel_store::fsio` ↔ `kernel_schema::fsio` | **边界转换保留** | `kernel_store::fsio` 负责将 L1 `kernel_schema::error::Error` 转成 `kernel_store::Error::Schema` 并提供 `now_iso8601`（`tests/{fsio_atomic,path_gates,wall_clock}.rs` 锁定） |

---

## 二、剩余未接线模块分类全表

### A. 共享底座 / 内部测试件（**非世界推演/小说断线**）

> 注：原列于本表的 5 个 `psychepipe`（原 `decon_next`）现役复用模块（`llm_client::budget`、`narrative_primitives::{baseline, guard, quote_attr, runtime_utils}`）以及已接入主链的 `narrative_primitives::{temporal, textnorm}`、已归档的 `narrative_core::quote_attr`，均已从本表移除。

| Crate::模块 | 行数 | 类型 | 用途 | 备注 |
|---|---:|---|---|---|
| `kernel_schema::cache` | 56 | pure | 6 占位符 `llmcache\|3\|` 缓存键单源 | 被 `world_mech::llmcache` / `narrative_core::llm` 复用 |
| `kernel_engine::face` | 5 | pure | 画面层取帧窗口再导出 | 已于 Wave 2 归档 |
| `kernel_engine::timeenv` | 41 | pure | 借用式只读钟/相位/天光查询面 | 被 `benches/clock.rs` 与 `tests/{parity,time_authority}.rs` 测 |
| `llm_client::rep` | 212 | pure | 复读熔断与 `<think>` 剥除 | 已于 Wave 3 并入 `app::wiring::Asker::ask` |
| `world_mech::degrade` | 35 | pure | 世界域降级账再导出面 | `impl port::Error` 编译期必备 |
| `narrative_primitives::batchwin` | 186 | pure | 批窗分组与回包行对齐 | 已于 Wave 2 归档 |
| `narrative_primitives::caps` | 84 | pure | 比例帽公式 `proportional` | 已于 Wave 2 归档 |
| `narrative_primitives::ontology` | 104 | pure | 实体类型规范化 `const` 表 | 已于 Wave 2 归档 |
| `narrative_core::guard` | 28 | pure | `narrative_primitives::guard::payload_gate` 薄壳 | 已于 Wave 2 归档 |
| `narrative_core::jsonio` | 91 | IO | 派生产物原子写与坏档隔离 | 已于 Wave 2 归档 |
| `narrative_core::llm` | 211 | LLM | `narrative_core` 内部 `Port` 适配门面 | 被 `tasks::batched` 调用 |
| `narrative_core::minigen_example` | 95 | LLM | 假端口 `Fake` 与最小 11 键事件行 | 已于 Wave 2 归档 |
| `narrative_core::stagereport` | 176 | pure | 阶段记账计数器 | 已于 Wave 2 归档 |

### B. 原「需额外输入契约 / 持久化 / 新 LLM 回合」表（**已清零：20/21 接通或融合，1/21 归档**）

| Crate::模块 | 行数 | 当前状态 | 接入落点 / 条件备注 |
|---|---:|---|---|
| `novel::reconcile` | 240 | ✅ 已接通 | `storygen_pipe::reconcile_chapter`（`anchor_span` 诚实锚定，未命中落 `n_exempt`） |
| `novel::acceptance` | 56 | ✅ 已接通 | `storygen_pipe::save_acceptance_report`（`chapter-NNNN.acceptance.json`） |
| `novel::dossier` | 544 | ✅ 已接通 | `storygen_pipe::{load_dossier_card, save_dossier_card}`（`dossier.json`） |
| `novel::foreshadow` | 505 | ✅ 已接通 | `storygen_pipe::seed_foreshadow_ledger` + `update_after_chapter` |
| `novel::worldlayers` | 412 | ✅ 已接通 | `storygen_pipe::{world_card_constraints, update_world_card_and_layers}`（复用 `dossier::Card`） |
| `novel::constory` | 272 | ✅ 已接通 | `storygen_pipe::run_constory`（五维一致性验收） |
| `novel::revision` | 326 | ✅ 已融合 | 已并入 `novel::polish`（单源 `REVISION_DIRECTIVE` + `guarded_revise` 护栏） |
| `novel::review` | 278 | 🗄️ 已归档 | `archive/cut_20261225/novel/src/review.rs`（已被 `writers_room` 替代） |
| `novel::writers_room` | 364 | ✅ 已接通 | `storygen_pipe::review_if_needed`（用户拍板归回本项目，智能门控触发） |
| `novel::chapter_cast` | 275 | ✅ 已接通 | `storygen_pipe::build_chapter_cast` |
| `novel::arc_rehearsal` | 493 | ✅ 已接通 | `storygen_pipe::{rehearse_arc, load_and_rehearse_arc}`（**仅 `<run_dir>/arc_rehearsal.json` 存在时触发**） |
| `novel::plot_chain` | 465 | ✅ 已接通 | `storygen_pipe::build_template_outline_brief`（**仅 `templates/` 存在时触发**） |
| `novel::template_outline` | 747 | ✅ 已接通 | `storygen_pipe::build_template_outline_brief`（**仅 `templates/` 存在时触发**） |
| `novel::template_runtime` | 381 | ✅ 已接通 | `storygen_pipe::build_template_outline_brief`（**仅 `templates/` 存在时触发**） |
| `novel::stylechain` | 378 | ✅ 已接通 | `storygen_pipe::{compile_style_baseline, load_style_profile, check_style_consistency}`（有 `style_ref.txt` 用范文，无则用首章） |
| `narrative_sim::story_memory` | 731 | ✅ 已接通 | `storygen_pipe::{load_story_memory, save_story_memory, record_and_recall_memory}`（`story_memory.json` 派生侧车） |
| `narrative_sim::memscore` | 734 | ✅ 已接通 | `storygen_pipe::record_and_recall_memory`（BM25 预建索引） |
| `narrative_sim::retrieval` | 305 | ✅ 已接通 | `storygen_pipe::record_and_recall_memory`（`route_family`） |
| `narrative_sim::graphops` | 293 | ✅ 已接通 | `storygen_pipe::record_and_recall_memory`（已去重伏笔方法并新增 `add_edge`） |
| `narrative_sim::worldmodel` | 555 | ✅ 已接通 | `worldsim_pipe::derive_world_baseline`（建卡期 `Model::BaselineDerive`） |
| `narrative_sim::draftkit` | 326 | ✅ 已接通 | `storygen_pipe::build_window_constraints_extra`（`select_camera` + `build_prose_packet`） |
| `narrative_sim::knowledge` | *(已可达)* | ✅ 已接通 | 被 `narrator` 调用 |

### C. 原「认知 / 精神分析 / 角色智能体支线」表（**已完成双项目归位与处置**）

- **`narrative_agent`**：
  - ✅ **已接通（`storygen_pipe`）**：`narrative_control` (156L)、`rules` (255L)、`tension_shape` (151L) — 全书张力曲线与切章点诊断。
  - ✅ **已封装待实跑挂主循环（`worldsim_pipe`）**：`persona` (687L)、`persona_templates` (302L)、`personality_evolution` (393L，仅改 `jung.*` 3 键)、`psyche_conf` (524L)、`construction` (374L) — 已有集成测试覆盖，`evolve_persona_jung` / `augment_persona_from_psyche` 暂未自动挂进 `main.rs::produce` 每回合循环（等实跑窗口校准及上游 `Psyche` 输入）。
  - ⏸️ **暂缓归档（战斗系统）**：`combat` (390L)、`combat_mc` (290L) 在 `archive/cut_wave4_combat_20261226/`；`combat_plan` (50L)、`mini_goap` (179L) 在 `archive/cut_20261225/`。
- **`narrative_sim`**：
  - ✅ **已接通（`worldsim_pipe`，只读快照零双写）**：`agent_state` (170L，仅瞬态快照)、`drives` (322L)、`planning` (335L)、`intents` (234L)。
  - ✅ **已接通（`storygen_pipe`）**：`dialogue` (195L，配 `narrative_primitives::caps`)、`lacan` (169L)。
  - ⏸️ **暂留归档**：`psychodynamics` (169L) 在 `archive/cut_20261225/`（因其硬依赖暂缓的 `narrative_agent::combat::Rng`）。
- **`narrative_core`**：
  - ✅ **已接通（`storygen_pipe`）**：`cognition::{mod, ledger, mode, probability}` (480L)、`tasks::batched` (198L，长章分块修订)、`llm` (211L)。
  - 📤 **已移交非本项目（停止跟踪）**：`tasks::psyche` (266L)、`tasks::overrides` (553L)（见移交报告）。
  - 🗄️ **已归档**：`triggers` (782L) 在 `archive/cut_wave3_20261226/`。

---

## 三、一句话总结

- **离线代码层已全面收口**：`theword` 已拆清为 `app::worldsim_pipe`（世界推演）与 `app::storygen_pipe`（小说生成）两个独立门面，原始 BFS 可达率 **`55.2% → 96.0%`**，原 B 表 **20/21 接通或融合（1 归档）**，本项目范围内除暂缓的战斗/画面（与 `psychodynamics`）外**零未接线模块**。
- **真正还差的条件只剩硬件/输入窗口**：① 真实 LLM 实跑校准 `evolve_persona_jung` 等环节并决定是否挂入自动每回合循环；② 若要激活 `templates/`、`arc_rehearsal.json`、`style_ref.txt` 需提供对应真实文件；③ 等开始做战斗/画面阶段时，从归档目录恢复对应模块即可。

---

## 四、2026-12-25 冲突融合与归档切割结果（已落地验收）

### 4.1 已融合（消除冲突/双实现）
1. **`novel::revision` → `novel::polish`**
   - `compose()` 注入单源常量 `crate::revision::REVISION_DIRECTIVE`（未复制字面量，`gate7_directive_has_a_single_definition` 继续通过）。
   - `polish()` 对每轮非空候稿正文调用 `guarded_revise(&chapter.body, ..., &Policy::default())`（`max_ratio = 1.25`、`remove_cap = 0.90`）；超长/删穿/空/缺锚/异常均不采纳并追加 `append_guard_fix` 重试提示与 `polish.guard` 诊断行（`Identical` 放行评分）。
   - 更新 `novel/tests/polish.rs` 中两个极端短桩夹具并新增 `guardrail_rejects_over_removed_and_too_long_candidates`（`novel::polish` 14/14 PASS，`novel::revision` 14/14 PASS）。
2. **`narrative_sim::graphops` 伏笔账本去重**
   - 新增 `Graph::add_edge(&mut self, edge: Edge) -> Result<(), Error>`，并将唯一外部调用点 `narrative_sim/tests/retrieval.rs:598` 迁至 `add_edge`。
   - 移除重复的 `Foreshadow` / `add_foreshadow` / `open_foreshadows` / `payoff_foreshadow`（伏笔账本唯一真源收归已接线的 `novel::foreshadow`）。

### 4.2 已归档至 `rewrite/archive/cut_20261225/`（共 23 个文件 / 5,199 行，附 `README.md` 恢复清单）
- **`novel`（2 文件）**：`src/review.rs`（278 行）、`tests/review.rs`（247 行）——由已接线的 `novel::writers_room` 替代。
- **`narrative_agent`（6 文件）**：`src/{narrative_control,rules,tension_shape,combat_plan,mini_goap}.rs`（791 行）、`tests/mini_goap.rs`（132 行）。
- **`narrative_sim`（15 文件）**：`src/{agent_state,drives,planning,intents,dialogue,lacan,psychodynamics,draftkit}.rs`（1,920 行）、`tests/{drives,planning,intents,dialogue,lacan,psychodynamics,salience}.rs`（1,831 行）。
- 同步清理：`novel/src/lib.rs`、`narrative_agent/src/lib.rs`、`narrative_sim/src/lib.rs`、`tools/src/check_dependency_direction.rs`、`tools/src/check_adapter_readonly.rs`（移除已归档的 `narrative_sim/src/intents.rs` 两条 `let _ =` 豁免，数组 `16 → 14`），并移除 `crates/narrative_sim/Cargo.toml` 中因归档 `psychodynamics.rs` 而产生的无用依赖 `narrative_agent`（彻底解耦 `narrative_sim → narrative_agent`）。

### 4.3 契约冻结保留（诚实边界）
- **`narrative_agent::{combat, combat_mc}` + `tests/combat.rs`** 暂留于 `crates/narrative_agent/`：因为 `crates/app/tests/project_error_root.rs:135` 显式断言 `narrative_agent::combat_mc::Error` 为项目错误根契约，且 `combat_mc` 依赖 `combat`。后续若确认放宽该契约测试，可一键归档。

### 4.4 最新 `app` 可达率（11 核心 crate）
| Crate | 可达模块 | 可达行数 / 总行数 | 可达率 | 变化 |
|---|---:|---:|---:|---|
| `kernel_schema` | 12/12 | 5,306 / 5,306 | 100.0% | — |
| `kernel_store` | 7/7 | 3,578 / 3,578 | 100.0% | — |
| `world_asm` | 3/3 | 2,494 / 2,494 | 100.0% | — |
| `world_mech` | 11/12 | 6,687 / 6,722 | 99.5% | — |
| `kernel_engine` | 6/8 | 2,103 / 2,149 | 97.9% | — |
| `llm_client` | 5/7 | 3,909 / 4,280 | 91.3% | — |
| `narrative_sim` | 8/9 | 3,834 / 4,389 | **87.4%** | **+26.3%**（仅余 `worldmodel`） |
| `novel` | 16/20 | 5,435 / 7,521 | **72.3%** | **+7.1%**（`revision` 已接入） |
| `narrative_primitives` | 3/11 | 997 / 3,147 | 31.7% | 共享原语供 `psychepipe` 复用（见第七节剔除） |
| `narrative_core` | 3/18 | 1,071 / 3,986 | 26.9% | 保留 `triggers`/`quote_attr` 等 |
| `narrative_agent` | 0/7 | 0 / 2,960 | 0.0% | 保留画像组 + 契约冻结战斗面 |
| **合计（11 crate）** | **74/114** | **35,414 / 46,532** | **76.1%** | **+5.3%（核心源码净减 2,959 行）** |

### 4.5 门禁与测试结果
- `tools check-dependency-direction --manifest-path Cargo.toml`: **EXIT 0**
- `tools check-adapter-readonly`: **EXIT 0**
- 四包全量测试（`--no-fail-fast`）: **`341` passed, `0` failed, `1` ignored**（`app`: 41+1 ignored、`narrative_agent`: 47、`narrative_sim`: 72、`novel`: 181）

---

## 五、2026-12-26 Wave 2 归档（严守「不挂旁路、暂用不到即归档」）

### 5.1 已归档至 `rewrite/archive/cut_wave2_20261226/`（共 26 个文件 / 4,577 行，附 `README.md` 恢复清单）
- **`kernel_engine`（2 文件）**：`src/face.rs`（5 行）、`tests/face_window.rs`（103 行）
- **`narrative_primitives`（3 文件）**：`src/{batchwin,caps,ontology}.rs`（374 行）
- **`narrative_core`（16 文件）**：`src/{guard,quote_attr,jsonio,stagereport,minigen_example}.rs`（398 行）、`src/cognition/{mod,ledger,mode,probability}.rs`（480 行）、`tests/{guard,quote_attr,jsonio,stagereport,minigen,mode,probability}.rs`（937 行）；并把 `narrative_core/tests/tasks.rs` 的 1 处 `minigen_example::Fake` 切至本地 `Scripted`。
- **`narrative_agent`（5 文件）**：`src/{construction,persona,persona_templates,personality_evolution,psyche_conf}.rs`（2,280 行）。
- **同步清理**：四包 `lib.rs`、`tools/src/check_dependency_direction.rs`（含移除 `SYMBOL_CARRIERS` 中 `window_groups`，数组 `7 → 6`）、`tools/src/check_adapter_readonly.rs`（`SILENT_SWALLOW_NAMED_EXCEPTIONS` `14 → 11`、`FS_WRITE_NAMED_EXCEPTIONS` `6 → 5`）。

### 5.2 最新 `app` 可达率（11 核心 crate）
- **基线 → Wave 1 → Wave 2**：`70.8%` → `76.1%` → **`82.4%`（`74/96` 模块，`35,414/42,995` 行）**
  - `kernel_engine`: **`98.1%`**（`6/7`）
  - `narrative_primitives`: **`36.0%`**（`3/8`，其余 5 件全被 `psychepipe` 使用）
  - `narrative_core`: **`34.5%`**（`3/9`，其余 6 件为契约冻结 `tasks*` + `llm` + `triggers`）
  - `narrative_agent`: **`0.0%`**（`0/2`，仅余契约冻结 `combat` + `combat_mc`）
  - `narrative_sim`: **`87.4%`**（`8/9`，仅余 `worldmodel`）
  - `novel`: **`72.3%`**（`16/20`，其余 4 件受 `arc_rehearsal`/`template_runtime` 契约锁定）

### 5.3 剩余 22 个未经 `app` 直达模块全量归类（7,581 行）
- **跨包/基准真正在用（8 模块 / 2,011 行）**：`llm_client::budget`、`narrative_primitives::{baseline,guard,quote_attr,runtime_utils,temporal}`、`world_mech::degrade`、`kernel_engine::timeenv`（**不动**）。
- **被 `app/tests/project_error_root.rs` 契约锁定（13 模块 / 5,015 行）**：
  - `narrative_agent::{combat, combat_mc}`（680 行，`project_error_root.rs:135`）
  - `narrative_core::{llm, tasks, tasks/{batched,overrides,psyche}, triggers}` + `llm_client::rep`（2,249 行，`project_error_root.rs:130-132`）
  - `novel::{arc_rehearsal, template_runtime, plot_chain, template_outline}`（2,086 行，`project_error_root.rs:145,149`）
- **无契约锁定、待后续评估（1 模块 / 555 行）**：`narrative_sim::worldmodel`

### 5.4 验证结果
- `tools check-dependency-direction --manifest-path Cargo.toml`: **EXIT 0**
- `tools check-adapter-readonly`: **EXIT 0**
- 五包全量测试（`--no-fail-fast`）: **`219 passed, 0 failed, 1 ignored`**（`app`: 41+1 ignored，`kernel_engine`: 69，`narrative_agent`: 13，`narrative_core`: 53，`narrative_primitives`: 43；零编译警告）

---

## 六、2026-12-26 Wave 3 执行结果（已落地验收）

### 6.1 已归档至 `rewrite/archive/cut_wave3_20261226/`
- `narrative_core/src/triggers.rs`（782 行）+ `narrative_core/tests/triggers.rs`（347 行）——全仓零生产 `use` 且无契约锁定。

### 6.2 已融合 / 接入（非旁路）
1. **`llm_client::rep` → `app::wiring::Asker::ask`**
   - 新增 `sanitize_reply_text`（`strip_think` + `Guard::new(Some(REP_WINDOW))` 48 字立即检测，修复默认 1500 字漏检短复读循环）。
   - 在 `Asker::ask` 缓存前与返回前统一清洗思考段；命中复读循环时写失败缓存并返回 `Err(Loud)`（fail-closed，不污染缓存与下游）。
2. **`narrative_core::tasks::batched::revise_chunked` → `app::wiring::run_polish_or_chunked`**
   - `<= 6,000` 字走 `novel::polish`（`Model::PolishRewrite`）；`> 6,000` 字走分块修订（`Model::PolishChunk`，单片 `2,000` 字，失败块逐字节保留原文并落诊断行）。`app::main::produce` 已切换调用。
3. **`narrative_sim::worldmodel::adapt_baseline` → `app::wiring::derive_world_baseline`**
   - 在 `app::main::produce` 首次建卡期推导 `Model::BaselineDerive` 常态基线（与连载期 `novel::worldlayers` 增量 patch 互补）。
4. **`novel::arc_rehearsal` → `app::wiring::{rehearse_arc, load_and_rehearse_arc}`**
   - 仅当 `<run_dir>/arc_rehearsal.json` 存在真实数据时执行 `validate_body → validate_review → finalize` 并落盘 `arc_rehearsal.report.json`（缺失跳过、零假数据）。
5. **顺手清理**：移除 `crates/novel/Cargo.toml` 中已未使用的 `narrative_agent` 依赖（零编译警告）。

### 6.3 最新 `app` 可达率（11 核心 crate）
- **`70.8%` → `76.1%` → `82.4%` → `91.2%`（`83/95` 模块，`38,497/42,213` 行）**
  - `kernel_schema` `100.0%`、`kernel_store` `100.0%`、`world_asm` `100.0%`、`narrative_core` `100.0%`、`narrative_sim` `100.0%`、`world_mech` `99.5%`、`kernel_engine` `98.1%`、`llm_client` `96.3%`、`novel` `78.8%`、`narrative_primitives` `56.4%`（余 4 件全被 `psychepipe` 使用）、`narrative_agent` `0.0%`（余 `combat`/`combat_mc`）。
  - *诚实说明*：`narrative_core::{llm, tasks::overrides, tasks::psyche}` 因 `batched` 内部引用而传递可达，但关于是否保留它们的契约裁决仍待拍板。

### 6.4 仍待用户拍板的 4 处 `project_error_root.rs` 契约
- `novel::{template_runtime, plot_chain, template_outline}`（`project_error_root.rs:149`）
- `narrative_core::tasks::psyche`（`project_error_root.rs:130`）
- `narrative_core::tasks::overrides`（`project_error_root.rs:132`）+ `narrative_core::llm`
- `narrative_agent::{combat, combat_mc}`（`project_error_root.rs:135`）

### 6.5 验证结果
- `tools check-dependency-direction --manifest-path Cargo.toml`: **EXIT 0**
- `tools check-adapter-readonly`: **EXIT 0**
- 五包全量测试（`--no-fail-fast`, 含复测 `app --test wiring` 12/12）: **`484 passed, 0 failed, 2 ignored`**（`app`: 42+1 ignored、`llm_client`: 145+1 ignored、`narrative_core`: 44、`narrative_sim`: 72、`novel`: 181；`cargo check -p novel --all-targets` 0 警告）

---

## 七、2026-12-26 归属口径校正（`decon_next` → `psychepipe`）

1. **目录事实**：`crates/decon_next/` **已不存在**；现役解构链为 `crates/psychepipe/`，且由 `app` 的 `Command::Decon` 直接调用（`app/src/main.rs:295-351`、`app/src/config.rs:84-364`）。
2. **应从「世界推演/小说未接线清单」剔除的 5 个 `psychepipe` 复用模块（1,367 行）**：
   - `llm_client::budget`（159L）← `psychepipe/src/p4_domain.rs`
   - `narrative_primitives::baseline`（97L）← `psychepipe/src/p4_domain.rs`
   - `narrative_primitives::guard`（161L）← `psychepipe/src/p5_domain.rs`
   - `narrative_primitives::quote_attr`（624L）← `psychepipe/src/model.rs`
   - `narrative_primitives::runtime_utils`（326L）← `psychepipe/src/p4_domain.rs`
3. **另 2 个非业务断线基础件（76 行）**：
   - `world_mech::degrade`（35L）：`impl kernel_schema::port::Error for world_mech::Error`（编译期必备）
   - `kernel_engine::timeenv`（41L）：`kernel_engine/benches/clock.rs` 与测试使用
4. **剔除上述 7 个非世界推演断线模块后的真实口径**：
   - 世界推演 + 小说主链：**`83 / 88` 模块（`38,497 / 40,770` 行 = `94.4%`）**；
   - **真正未接入且不属于 `psychepipe` 的模块仅剩 5 个（2,273 行）**：
     - `narrative_agent::{combat, combat_mc}`（680L，契约锁定于 `project_error_root.rs:135`）
     - `novel::{template_runtime, plot_chain, template_outline}`（1,593L，契约锁定于 `project_error_root.rs:149`）
   - *(诚实备注：`narrative_core::tasks::overrides` 的 553L 仅因 `batched.rs` 引用了 `MODEL` 常量、以及 `tasks::psyche` 的 266L 仅因同处 `tasks/mod.rs` 而在 BFS 里传递可达；二者业务函数本身并未被 `app::main` 调用。)*

---

## 八、2026-12-26 Wave 4 战斗模块暂归档（`archive/cut_wave4_combat_20261226/`）
- 按用户拍板（「战斗肯定要做的你可以暂时归档」），归档 `narrative_agent/{src/combat.rs, src/combat_mc.rs, tests/combat.rs}`，同步注释 `app/tests/project_error_root.rs:135` 并移除 `check_dependency_direction.rs` S5 行。
- **验证**：`check-dependency-direction` **EXIT 0**、`check-adapter-readonly` **EXIT 0**、`narrative_agent` **4/4 PASS**（保留空壳 `Cargo.toml`，有 `narrative_core`/`rayon` 2 条未用依赖提示，待恢复战斗系统时直接使用）、`project_error_root` **4/4 PASS**。
- **最新世界推演 + 小说主链可达率**（剔除 5 个 `psychepipe` 共享模块 + `degrade` + `timeenv`）：**`83 / 86` 模块（`38,497 / 40,090` 行 = `96.0%`）**；全仓仅剩 `novel::{template_runtime, plot_chain, template_outline}`（1,593L）待最终拍板。

---

## 九、2026-12-26 最终边界收口（移交项停止跟踪）
- **停止跟踪（非 `theword` 本项目范围）**：人格核验双轨（`narrative_core::tasks::psyche`、`novel::writers_room`）、说话人归属两件套（`narrative_primitives::quote_attr`、`narrative_core::tasks::overrides`）以及 `psychepipe` 复用共享模块（`llm_client::budget`、`narrative_primitives::{baseline, guard, runtime_utils}`；`temporal` 为跨链共享）已全部移出本跟踪表，统一整理至移交报告 [THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md)（未删除任何现役源码文件）。
- **确认留归 `theword` 本项目**：`novel::{template_runtime, plot_chain, template_outline}`（1,593L）——用户拍板与回合涌现不冲突，属本项目组成部分，保留在 `crates/novel/`。
- **暂归档待后续开发**：战斗系统 `narrative_agent::{combat, combat_mc}`（`archive/cut_wave4_combat_20261226/`）。
- **收口结论**：`theword` 范围内模块盘点、融合、归档与跟踪清理至此全部收口；后续仅待实跑窗口或开始接入模板树/战斗系统时继续推进。

---

## 十、2026-12-26 方案 1 执行完成 + `writers_room` 归回本项目
- **归属更新**：`novel/src/writers_room.rs`（编剧室三官审稿）已按用户拍板从 [THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md) 移回 `theword` 本项目负责。
- **方案 1 恢复并接入主链（6 组 / 14 模块 / 3,409 行）**：
  1. `novel::{template_runtime, plot_chain, template_outline}`（1,593L）→ `app::wiring::build_template_outline_brief`（`templates/` 存在时启用，缺失安全返回 `None`）。
  2. `narrative_agent::{narrative_control, rules, tension_shape}`（562L）→ `app::wiring::analyze_tension_arc`（`app::main::produce` 章末收集 `Pulse` 诊断切章点与曲线形状）。
  3. `narrative_sim::draftkit`（326L）→ `app::wiring::build_window_constraints_extra`（`select_camera` + `build_prose_packet` 带指纹镜头素材包）。
  4. `narrative_sim::lacan`（169L）→ `app::wiring::build_window_constraints_extra`（提取三界意象核补入写作约束）。
  5. `narrative_sim::dialogue` + `narrative_primitives::caps`（279L）→ `app::wiring::build_window_constraints_extra`（追踪 `Axis::Speech` 对话轮次与比例帽）。
  6. `narrative_core::cognition::{mod, ledger, mode, probability}`（480L）→ `app::wiring::record_cognition_turn`（纯内存记录事件行为与闸判定，读取真实 `&cfg.narrative` 模式）。
- **同步清理**：恢复四包 `lib.rs` 声明、`tools/src/check_dependency_direction.rs` 依赖序条目，并在 `app/tests/wiring.rs` 新增 `wave5_option1_wiring_roundtrip`。
- **最新可达率（11 核心 crate）**：原始 BFS **`94 / 104`（`41,460 / 43,349` 行 = `95.6%`）**；其中 `kernel_schema` / `kernel_store` / `world_asm` / `narrative_agent` / `narrative_sim` / `novel` 均达 **`100.0%`**，`world_mech` `99.5%`，`kernel_engine` `98.1%`，`llm_client` `96.3%`；计入 `cognition/mod.rs` 直调子模块后，**本项目范围内（除暂缓的战斗与画面）未接线模块已归零**。
- **验证结果**：`check-dependency-direction` **EXIT 0**、`check-adapter-readonly` **EXIT 0**、六包全量测试 **`447 passed, 0 failed, 1 ignored`**（`app`: 43+1 ignored、`narrative_agent`: 21、`narrative_core`: 58、`narrative_primitives`: 47、`narrative_sim`: 97、`novel`: 181）。*(注：`narrative_agent/Cargo.toml` 保留了暂归档战斗系统用的 `narrative_core`/`rayon` 两条未用依赖提示。)*

---

## 十一、2026-12-26 双项目物理切分（`worldsim` ⇄ `storygen`）与最后一批接线完成

```mermaid
flowchart LR
    subgraph SHARED["共享运行时 (app::wiring / kernel_schema / llm_client)"]
        W["Asker + rep::Guard + Gate + 推理生命周期"]
    end
    subgraph P1["项目 1: 世界推演 (app::worldsim_pipe)"]
        WS["world_asm + world_mech + kernel_engine + kernel_store"]
        WM["worldmodel (建卡基线)"]
        AG["agent_state(只读快照) + drives + planning + intents"]
        PE["persona* + personality_evolution(仅 jung.* 3键) + psyche_conf + construction"]
    end
    CONTRACT["唯一只读边界: material_pack + events.jsonl + state.json"]
    subgraph P2["项目 2: 小说生成 (app::storygen_pipe)"]
        AD["adapter_worldsim + director + narrator + draftkit + dialogue + caps + lacan"]
        NV["novel 全 20 模块 (含 writers_room + template* + arc_rehearsal + polish+revision)"]
        CTRL["narrative_control + tension_shape + rules + cognition/* + batched"]
    end
    SHARED --> P1
    SHARED --> P2
    P1 --> CONTRACT --> P2
```

- **物理拆分门面**：
  - `crates/app/src/worldsim_pipe.rs`（项目 1：`build_world`、`export_material_pack`、`derive_world_baseline`、`project_agent_eval`、`evolve_persona_jung`、`augment_persona_from_psyche`、`persona_axis_templates`）
  - `crates/app/src/storygen_pipe.rs`（项目 2：`build_template_outline_brief`、`build_window_constraints_extra`、`record_cognition_turn`、`analyze_tension_arc`、`rehearse_arc`、`load_and_rehearse_arc` 及全套 `novel` / `story_memory` / `writers_room` 再导出）
  - `crates/app/src/wiring.rs`（保留共享运行时与 `run_polish`/`decon_ledger`，并 `pub use` 双向兼容旧调用路径）
- **本轮恢复并接通（9 源码模块 + 3 集成测试）**：
  - `narrative_sim::{agent_state(只读瞬态快照), drives, planning, intents}`（**零双写**，由 `worldsim_pipe::project_agent_eval` 驱动）
  - `narrative_agent::{construction, persona, persona_templates, personality_evolution, psyche_conf}`（由 `worldsim_pipe` 驱动，仅演化 `jung.*` 三键）
  - *诚实留档*：`narrative_sim::psychodynamics` 暂留 `archive/cut_20261225/`（因其硬依赖暂缓的 `narrative_agent::combat::Rng`）；战斗（`combat`/`combat_mc`/`combat_plan`/`mini_goap`）与画面（`face_bevy`/`kernel_engine::face`）按要求暂缓。
- **最终可达率（11 核心 crate）**：原始 BFS **`103 / 113`（`44,801 / 46,690` 行 = `96.0%`）**
  - **`100.0%` 满贯（6 个 crate）**：`kernel_schema`、`kernel_store`、`world_asm`、`narrative_agent`（8/8）、`narrative_sim`（16/16）、`novel`（20/20）
  - **`world_mech` `99.5%`**、`kernel_engine` `98.1%`、`llm_client` `96.3%`、`narrative_core`（实际业务 100%，BFS 仅漏 `cognition/*` 子模块）、`narrative_primitives` `57.7%`（余 4 件全归 `psychepipe`）
- **验证结果**：`check-dependency-direction` **EXIT 0**、`check-adapter-readonly` **EXIT 0**、三包全量测试 **`225 passed, 0 failed, 1 ignored`**（`app`: 44+1 ignored / `wiring` **14/14**、`narrative_agent`: 55、`narrative_sim`: 126）。
