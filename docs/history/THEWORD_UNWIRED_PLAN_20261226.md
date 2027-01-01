# `theword` 剩余 40 个未接线模块离网执行计划（2026-12-26）

> **前提约束**：当前无 GPU/LLM 实跑窗口。本计划**全部阶段均可在离线环境完成**（纯逻辑接线 + Mock `Port` / `Ask` 契约测试 + 门禁校验），实跑窗口到来后仅需验证 Prompt 质量与端到端长跑表现。
>
> **严禁触碰边界**：`crates/psychepipe/`、`flint_engine/`、`C:\Users\12257\Documents\models\`、`_work/` 及六个封存目录。注：实盘核查 `crates/decon_next/` 已不存在，现役解构链为 `crates/psychepipe/`。

---

## 一、现状盘点真值（11 核心 crate）

- **当前可达率**：`74 / 114` 模块，**`35,414 / 46,532` 行（`76.1%`）**。
- **剩余未接线**：**`40` 个模块，共 `11,118` 行**。按真实依赖关系分为 5 组（`8 + 5 + 16 + 9 + 2 = 40`，`2,011 + 2,641 + 5,009 + 777 + 680 = 11,118`）：

| 分组 | 模块数 | 行数 | 定性 | 离线策略 |
|---|---:|---:|---|---|
| **A. 跨包/基准真正在用** | 8 | 2,011 | 被 `psychepipe` / `kernel_schema` / `bench` 实际调用 | **不动、不误判为死代码**（补注说明） |
| **B. 零 LLM 可直连闭环** | 5 | 2,641 | 纯函数或 `&dyn Ask` 可降级 | **Phase 1：直接接入 `app::wiring` + 单测** |
| **C. Mock 端口可接线 / 实跑调优** | 16 | 5,009 | 含 `rep`、`cognition*`、`tasks/*`、`triggers`、`persona*` | **Phase 2–3：先接入口/旁路与 Mock 契约测，不污染主状态** |
| **D. 真零调用候选归档** | 9 | 777 | 全仓零生产 `use` 调用（含薄壳与样例） | **Phase 0：归档至 `archive/cut_wave2/`** |
| **E. 契约冻结待决** | 2 | 680 | `combat` + `combat_mc`（被 `project_error_root.rs:135` 锁定） | **需用户拍板保留或放宽契约** |

---

## 二、分阶段离线执行路线图

```mermaid
flowchart LR
    P0["Phase 0: 清理 D 组\n归档 9 个零调用模块 (-777L)"] --> P1["Phase 1: 接 B 组 + 轻量纯逻辑\nworldmodel / arc_rehearsal / template* / rep / cognition (+3,333L)"]
    P1 --> P2["Phase 2: 接 C 组 LLM 修订链\ntasks/{batched,overrides,psyche} + llm + triggers (Mock Port)"]
    P2 --> P3["Phase 3: 接 C 组画像演化旁路\nnarrative_agent 画像 5 件 → persona_sidecar.json"]
    P3 --> HW["等待实跑窗口\n只做 Prompt / 数值 / 长跑验收"]
```

### Phase 0 — 归档 D 组 9 个真零调用模块（`-777` 行，风险最低）

目标：迁入 `rewrite/archive/cut_wave2/<crate>/`，附 `README.md` 恢复清单，同步更新各 `lib.rs` 与 `tools/src/check_dependency_direction.rs`。

| 模块 | 行数 | 归档依据 |
|---|---:|---|
| `kernel_engine::face` | 5 | 仅 3 行 `pub use` 转发壳，全仓零调用 |
| `narrative_primitives::batchwin` | 186 | 全仓零调用（连 `psychepipe` 均未使用） |
| `narrative_primitives::caps` | 84 | 全仓零调用 |
| `narrative_primitives::ontology` | 104 | 全仓零调用 |
| `narrative_core::guard` | 28 | 仅转调 `narrative_primitives::guard` 的薄壳（`psychepipe` 已直连后者） |
| `narrative_core::quote_attr` | 8 | 仅再导出 `narrative_primitives::quote_attr` 的兼容壳（`psychepipe` 已直连后者） |
| `narrative_core::jsonio` | 91 | 零生产调用（仅 `stagereport.rs` 引用；且内含 `isolate_corrupt` 会撞只读写扫描） |
| `narrative_core::stagereport` | 176 | 全仓零调用 |
| `narrative_core::minigen_example` | 95 | 样例模块，全仓零调用 |

> **前置核验**：执行前对这 9 个文件跑一遍 `check-dependency-direction` + `check-adapter-readonly` + 所在包单测，确认 `psychepipe` 无隐式引用。

---

### Phase 1 — 接入 B 组 + `llm_client::rep` + `narrative_core::cognition*`（`+3,333` 行，零硬件依赖）

可达率将由 **`76.1%` → `84.7%`（`84 / 105`，`38,747 / 45,755` 行）**。

1. **`llm_client::rep`（212L）→ 响应清洗护栏**
   - 接入点：`app::wiring::Asker` 或 `llm_client` 响应出口，调用 `strip_think` 与 `Guard::check`。
   - 离线验收：构造含 `<think>...</think>` 与死循环重复文本的 Mock 应答，验证清洗与重复检出。
2. **`narrative_sim::worldmodel`（555L）→ 装配期常态基线推导**
   - 接入点：`app::wiring` 中 `produce()` 前段新增 `derive_world_baseline(era, location, asker, sink)`，将结果作为可选上下文注入后续章前约束/世界卡初始化。
   - 安全性：`Ask` 缺席、坏 JSON 或越集均走内部降级中性值 `0.5`，**绝不返回 `Err` 阻塞启动**。
   - 离线验收：Mock `Ask` 正常返回与缺键降级各 1 例。
3. **`novel::arc_rehearsal`（493L）→ 多章预演校验门禁**
   - 接入点：`app::wiring` 提供 `rehearse_arc(chapters, characters, ...) -> Result<..., novel::arc_rehearsal::Error>`，在 `produce()` 多章定稿后运行 `validate_body` / `validate_review` / `finalize`。
   - 顺带巩固已被 `project_error_root.rs:145` 锁定的契约错误面。
   - 离线验收：连续章号通过 + 断章/重名拒绝单测。
4. **`novel::{template_runtime, plot_chain, template_outline}`（381 + 465 + 747 = 1,593L）→ 可选模板大纲预检**
   - 接入点：在 `app::wiring` 增加 `build_template_outline(pack_json, template_dir)`（仅当模板目录存在时触发，无目录时显式跳过不报错，不造假模板）。
   - 离线验收：夹具目录走通 `template_runtime::load → plot_chain → template_outline::build_outline`。
5. **`narrative_core::cognition{,/ledger,/mode,/probability}`（34 + 73 + 42 + 331 = 480L）→ 只读行为概率旁路台账**
   - 接入点：`produce()` 每章汇总事件判定时追加记录至 `cognition::Ledger`（内存态 + 可选只读快照），不反向篡改 `world_asm` 推进逻辑。
   - 离线验收：验证 `record → tally → query_action_probability` 统计输出与 `Mode::current()` 一致性。

---

### Phase 2 — 接入 C 组核心修订/判定链（`+2,037` 行，Mock `Port` 先写死接线）

涉及：`narrative_core::{llm, tasks, tasks/batched, tasks/overrides, tasks/psyche, triggers}`。

> **关键约束**：`app/tests/project_error_root.rs:130-132` 锁定了 `tasks::{psyche,batched,overrides}::Error`；`narrative_core::triggers` 目前唯一真实生产调用在 `tasks/overrides.rs`（`psychepipe` 中仅注释提及，无 `use`）。

1. **分块修订降级路（`tasks::batched::revise_chunked` + `narrative_core::llm`）**：
   - 在 `app::wiring` 的章节升华流程中，当 `chapter.body` 超过单次上下文阈值时路由至 `revise_chunked`（单块失败自动保留原文），与 `novel::polish` 形成**短章整修 / 长章分块**分工。
   - 契约检查：保持 `Model::PolishChunk` 与 `Model::PolishRewrite` 双位点分离，不混用提示词。
2. **人格重审与任务覆盖（`tasks::psyche::run` + `tasks::overrides` + `triggers`）**：
   - 新增 `app::wiring::run_psyche_check` 作为可选章后复核钩子，默认旁路记录诊断行（不直接覆写主状态）；`triggers` 仅随 `overrides` 保留并补集成测试。
3. **离线验收**：全链路使用本地 Mock `Port` 验证分块保留原文、失败分类、位点隔离、`triggers` 规则命中与 `Ledger` 记录。

---

### Phase 3 — 接入 C 组画像演化旁路（`+2,280` 行，防污染主状态）

涉及：`narrative_agent::{construction, persona, persona_templates, personality_evolution, psyche_conf}`（复用 L1 `kernel_schema::material_pack::Persona`，不与 `world_asm` 双写）。

1. **只读旁路落盘**：在 `app::wiring` 增加 `evolve_persona_sidecar(personas, chapter_events, port, out_path)`，把 `psyche_conf::augment → construction::judge → personality_evolution::evolve` 的结果写入独立 **`persona_sidecar.json`**（类似 `story_memory.json`），**在未经过真实 LLM 实跑校准前，绝不自动回写 `world_asm` 主状态仓 `state.json`**。
2. **复用校验**：确认 `persona_templates` 仅提供只读行为模板；确认 `app/src/wiring.rs` 中 `Ledger::new` 出现次数仍 `<= 1`（遵守 `wiring_constructs_only_the_decon_ledger`）。
3. **离线验收**：Mock `Port` 跑通单章演化并校验 `persona_sidecar.json` schema 幂等往返。

---

## 三、明确不动项（A 组真正在用，8 模块 / 2,011 行）

经源码 `use` 实盘扫描，以下模块**不是未接线死代码**，严禁归档：

| 模块 | 行数 | 真实消费方 |
|---|---:|---|
| `llm_client::budget` | 159 | `psychepipe/src/p4_domain.rs:1903`（`pub use chunk_by_chars`） |
| `narrative_primitives::baseline` | 97 | `psychepipe/src/p4_domain.rs:1168`（`derive_normal_baseline`） |
| `narrative_primitives::guard` | 161 | `psychepipe/src/p5_domain.rs:242,244,366`（`clip_input` / `payload_gate`） |
| `narrative_primitives::quote_attr` | 624 | `psychepipe/src/model.rs:671`（`attribute_quotes`） |
| `narrative_primitives::runtime_utils` | 326 | `psychepipe/src/p4_domain.rs:1898`（`map_concurrent`） |
| `narrative_primitives::temporal` | 568 | `psychepipe/src/text.rs:1216`（`narrative_time_ex`） |
| `world_mech::degrade` | 35 | 实现 `impl kernel_schema::port::Error for world_mech::Error` |
| `kernel_engine::timeenv` | 41 | `kernel_engine/benches/clock.rs:13`（`Authority` 只读借用面） |

---

## 四、执行后预期收益

| 阶段 | 动作 | 核心总行数 | 可达模块 | 可达行数 | 可达率 |
|---|---|---:|---:|---:|---:|
| 基线（当前） | 2026-12-25 归档后 | 46,532 | 74 / 114 | 35,414 | **76.1%** |
| Phase 0 | 归档 D 组 9 模块（`-777L`） | 45,755 | 74 / 105 | 35,414 | **77.4%** |
| Phase 1 | 接 B 组 + `rep` + `cognition*`（`+3,333L`） | 45,755 | 84 / 105 | 38,747 | **84.7%** |
| Phase 2–3 | 接 C 组 Mock 入口/旁路（`+4,317L`） | 45,755 | 95 / 105 | 43,064 | **94.1%** |

> 最终未从 `app` 可达的仅剩 **10 个模块 / 2,691 行** = A 组 8 个跨包复用（2,011L）+ E 组 2 个契约冻结战斗模块（680L），**零孤立悬空死代码**。

---

## 五、统一离线验收门禁（每阶段结束后必跑）

1. `cargo run -p tools --bin tools -- check-dependency-direction --manifest-path Cargo.toml` → `EXIT 0`
2. `cargo run -p tools --bin tools -- check-adapter-readonly` → `EXIT 0`
3. 受影响 crate + `app` 执行 `cargo test --no-fail-fast` → 全绿、零新警告
4. 重跑 `exact_bfs.py` 记录实际可达率变化，同步更新 `THEWORD_UNWIRED_CATALOG_20261224.md`

> [!IMPORTANT]
> **需要你拍板的 3 个决策**
> 1. **D 组 9 个零调用模块（`-777L`）**：是否同意在 Phase 0 一并归档到 `archive/cut_wave2/`？
> 2. **E 组战斗模块（`narrative_agent::{combat, combat_mc}`，680L）**：保留（等未来战斗章节使用），还是放宽 `app/tests/project_error_root.rs:135` 一并归档？
> 3. **Phase 3 画像演化（`narrative_agent` 5 件）**：是否按计划先走只读旁路 `persona_sidecar.json`（实跑调优后再决定是否回写 `world_asm` 主状态）？

> 备注：本计划执行时只依赖离线 Rust 编译与 Mock 端口测试，不需要实跑窗口；若希望跨多轮长任务一次性推进 Phase 0–3，可配合使用 `/goal`。
