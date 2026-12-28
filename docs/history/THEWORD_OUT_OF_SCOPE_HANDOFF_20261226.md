# 非 `theword` 主链模块移交报告（2026-12-26）

> **用途**：供项目负责人直接转交解构链（`psychepipe`）/ 文本分析 / 人格核验相关维护方。
> **原则**：本报告仅做**盘点与移交说明**，未删除任何现役源码文件；`theword` 跟踪台账已停止跟踪下列非本链模块。
> **仓库根目录**：`C:\Users\12257\Documents\catalog-precision-001-handoff-20261011\story_skeleton_v4\rewrite`

---

## 一、明确移交的现役在位模块

### 1. 人格核验单件（非 `theword` 主链）

*(注：`crates/novel/src/writers_room.rs` 编剧室三官审稿已按用户最新拍板重新归回 `theword` 本项目负责，不再列为移交项。)*

| 模块路径 | 行数 | 当前作用 | 当前调用 / 契约约束 | 移交注意事项 |
|---|---:|---|---|---|
| `crates/narrative_core/src/tasks/psyche.rs` | 266 | 单次结构化三分类核验（事实 / 性格 / 世界规则 + 原文佐证） | `app` 无业务调用；仅 `crates/app/tests/project_error_root.rs:130` 锁定 `tasks::psyche::Error` | 迁出时同步移除或迁移该契约断言 |

### 2. 说话人归属两件套（非 `theword` 主链）

| 模块路径 | 行数 | 当前作用 | 当前调用 / 契约约束 | 移交注意事项 |
|---|---:|---|---|---|
| `crates/narrative_primitives/src/quote_attr.rs` | 624 | **确定性规则引擎**：零 LLM 引语归属与同说话人判定 | `crates/psychepipe/src/model.rs:671` 现役直接调用 | 归属 `psychepipe` 文本解构链 |
| `crates/narrative_core/src/tasks/overrides.rs` | 553 | **LLM 说话人批判**（`attribute_speakers_batch`）+ `OWNED_BY_CORE` 提示词表 | ① `crates/app/tests/project_error_root.rs:132` 锁定 `tasks::overrides::Error`；② `crates/narrative_core/src/tasks/batched.rs` 借用了其中的 `MODEL` 常量 | 迁出时把 `MODEL` 常量抽至 `batched.rs`（或公共常量）并更新契约断言 |

### 3. `psychepipe` 现役复用的其余共享模块（已不在 `theword` 跟踪内）

*(注：`crates/decon_next/` 已不存在，现役解构链为 `crates/psychepipe/`。)*

| 模块路径 | 行数 | 现役消费方 | 备注 |
|---|---:|---|---|
| `crates/llm_client/src/budget.rs` | 159 | `crates/psychepipe/src/p4_domain.rs:1903` | 任务型输出预算 & 按字符切块 |
| `crates/narrative_primitives/src/baseline.rs` | 97 | `crates/psychepipe/src/p4_domain.rs:1168` | 常态基线派生 & 并发宽度 |
| `crates/narrative_primitives/src/guard.rs` | 161 | `crates/psychepipe/src/p5_domain.rs:242,244,366` | 载荷闸 / 输入截断 |
| `crates/narrative_primitives/src/runtime_utils.rs` | 326 | `crates/psychepipe/src/p4_domain.rs:1898` | 保序并发映射 `map_concurrent` |
| `crates/narrative_primitives/src/temporal.rs` | 568 | `crates/psychepipe/src/text.rs:1216` | **跨链共享**：`narrative_sim::worldmodel` 亦 `use narrative_primitives::temporal` |

---

## 二、已归档的相关模块（保留在 `archive/` 未硬删，供接收方按需取回）

若接收方需要参考或找回以下解构 / 认知 / 画像分析 / 兼容壳文件，可从归档目录直接恢复（各目录均附 `README.md` 恢复步骤）：

- **`archive/cut_wave2_20261226/`**：
  - `narrative_core/src/{guard, quote_attr, jsonio, stagereport, minigen_example}.rs` 及对应测试
  - `narrative_agent/src/{construction, persona, persona_templates, personality_evolution, psyche_conf}.rs`
  - `narrative_primitives/src/{batchwin, ontology}.rs`
  *(注：`cognition/*` 与 `caps.rs` 已按方案 1 恢复接入 `theword` 主链。)*
- **`archive/cut_wave3_20261226/`**：
  - `narrative_core/{src, tests}/triggers.rs`（782 行源码 + 347 行测试；全仓零 `use` 调用）

---

## 三、明确留归 `theword` 本项目的范围（不在本次移交内）

- **模板树三件套**：`crates/novel/src/{template_runtime, plot_chain, template_outline}.rs`（1,593 行）——**用户已明确确认属本项目组成部分，与回合涌现不冲突**，保留在 `crates/novel/`。
- **战斗系统（暂归档待做）**：`archive/cut_wave4_combat_20261226/narrative_agent/{src/combat.rs, src/combat_mc.rs, tests/combat.rs}`。
- **世界推演与小说主链**：`kernel_schema`、`kernel_engine`、`kernel_store`、`world_mech`、`world_asm`、`llm_client`（除 `budget`）、`narrative_sim`（含 `worldmodel` / `draftkit` / `dialogue` / `lacan`）、`novel`（含 `writers_room` 与模板树三件套）、`narrative_agent`（`narrative_control` / `rules` / `tension_shape`）、`narrative_core::{adapter_worldsim, config, degrade, llm, tasks::batched, cognition}`、`narrative_primitives::caps`。
