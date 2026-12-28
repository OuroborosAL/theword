# 世界推演（`worldsim`）项目架构与全量缺口补齐总报告（2026-12-26）

> **职责定位（我方长期负责）**：位于整条管线的**中游核心**——接收开局设定与角色档案，按确定性时钟与回合机制驱动世界自主演化，输出不可变的 canonical 世界产物（`material_pack.json`、`world_baseline.json`、`agent_eval.json`、`events.jsonl`、`atoms.jsonl`、`edges.jsonl`、`state.json`），供下游**小说生成**（已移交他方）或**画面层**（后续启用）只读消费。

---

## 一、项目介绍

- **输入**：`run_dir` 下的开局装配件（`places.yaml`、`cards.yaml`、`light_obs.yaml`、`af_world.yaml`）与 `configs/`（`strata.toml`、`inference.toml`）。
- **核心能力**：
  1. **确定性底座**：统一契约类型与原子写（`kernel_schema`）、双钟/天光/分流 PRNG/空间几何/调度队列（`kernel_engine`）、原子事件日志/边表/状态仓/检查点/素材包导出（`kernel_store`）。
  2. **世界规则与机制**：天气、经济、视线/观察面、角色代理状态、一致性检查、判定缓存（`judge_cache.jsonl`）与降级账（`world_mech`）。
  3. **回合引擎与装配**：单写者装配 `World::new`、固定五步序回合推进 `turn` / `engine`（`world_asm`）。
  4. **建卡基线与角色心智演化**：`narrative_sim::worldmodel`（建卡期 6 域常态基线）、`narrative_sim::{agent_state(只读瞬态快照), drives, planning, intents}`（目标涌现与候选行动评估，零双写）、`narrative_agent::{construction, persona, persona_templates, personality_evolution, psyche_conf}`（荣格 `jung.*` 三键成长演化）。
- **唯一对外输出契约**（只读边界，下游严禁反写）：
  - `material_pack.json`（含真实 `edges`）
  - `world_baseline.json`（建卡常态基线，原子落盘）
  - `agent_eval.json`（角色驱力 / 涌现目标 / 候选行动评估，原子落盘与续跑复用）
  - `events.jsonl` / `atoms.jsonl` / `edges.jsonl`（由 `kernel_store` 原子追加）
  - `state.json`（世界与角色状态唯一真源）
  - `audit/cost.jsonl`（累计差分增量成本账）与 `audit/degrade.jsonl`（追加式降级账）

---

## 二、架构图

```mermaid
flowchart TB
    CFG["输入设定\nplaces.yaml / cards.yaml / light_obs.yaml / af_world.yaml"] --> WS_PIPE["组合根: app::worldsim_pipe\nplan_for_turn / load_agent_eval / finalize_worldsim_artifacts"]
    RUNTIME["共享运行时: app::wiring\nAsker + rep::Guard + Gate + build_world_with_registry"] --> WS_PIPE

    subgraph L1["共享契约层 (kernel_schema, 12/12)"]
        KS["consts / model(跨午夜24h不变式) / value / error / fsio\nport / chat_json / cache / frame / tuning\nmaterial_pack / schema_actor"]
    end

    subgraph L2["确定性核心 (kernel_engine, 7/7)"]
        KE["clock / daylight / rng / rng_book(Registry防重)\nschedule / space / timeenv(基准只读)"]
    end

    subgraph L3["存储真源 (kernel_store, 7/7)"]
        KST["state / eventlog / atomlog(edges只读导出) / checkpoint\ndiagnostics / fsio / pack_export"]
    end

    subgraph L4["世界机制与装配 (world_mech + world_asm)"]
        WM["agents / economy(settle) / weather / sight / worldview\nconsistency / audit / judge / llmcache / obsface / config / degrade"]
        WA["world(clock+cfg分区, place_count, reputation, FNV-1a snapshot_dir)\nturn / engine(五步序, 因果边, 真实cost累计差分)"]
    end

    subgraph L5["世界初始化与心智演化"]
        WMOD["narrative_sim::worldmodel (建卡常态基线)"]
        COG["narrative_sim::{agent_state(只读快照), drives, planning, intents}"]
        PERS["narrative_agent::{construction, persona, persona_templates,\npersonality_evolution(仅 jung.* 3键), psyche_conf}"]
    end

    WS_PIPE --> WA
    WA --> WM
    WM --> L2
    WM --> L3
    L2 --> L1
    L3 --> L1
    WS_PIPE --> WMOD
    WS_PIPE --> COG
    WS_PIPE --> PERS

    KST --> OUT["唯一只读导出边界\nmaterial_pack(含edges) + world_baseline + agent_eval\nevents / atoms / edges / state.json"]
    OUT --> SG["下游: 小说生成 (已移交他方)"]
    OUT --> FV["下游: face_bevy (暂缓)"]
```

---

## 三、全量缺口补齐总表（两轮累计，全部落地）

| 优先级 | 缺口 / 缺陷 | 根因位置 | 修复方案与现状 |
|---|---|---|---|
| **P0 (架构解耦)** | **`app` 默认硬依赖上游 `psychepipe`** | `app/Cargo.toml`, `cli.rs`, `config.rs`, `main.rs`, `tests/{config,project_error_root}.rs` | 已改为可选、默认关闭的 Cargo feature `decon = ["dep:psychepipe"]`；`worldsim` 默认依赖树与构建/测试已彻底与 `psychepipe` 物理隔离（`cargo tree -p app --depth 1` 零 `psychepipe`），且不再要求 `decon.toml` / `DECON_CORPUS_ROOT` |
| **P0 (新发现)** | **`save_checkpoint` 未注册 `clock` 分区，`resume()` 回合号恒归零** | `world_asm/src/world.rs` | 在 `build_components` 注册 `clock_partition()`（持久化 `hour`/`turn`/`day`），并由端到端测试捕捉并闭环验证 |
| **P0 (新发现)** | **`cost.jsonl` 差分基准只读最后一行且错误相减 `round`** | `world_asm/src/engine.rs:852` | 改为汇总全部历史增量行还原累计基准，并保持 `round` 为当前真实回合号 |
| **P1** | 收尾产物丢弃（`baseline`/`evals` 未落盘） | `app/src/worldsim_pipe.rs` | 新增 `world_baseline.json`、`agent_eval.json` 原子落盘与 `finalize_worldsim_artifacts` |
| **P1** | `chain()` / `resume()` 单角写死 `"推进回合"` | `app/src/worldsim_pipe.rs`, `main.rs` | 新增 `plan_for_turn` 轮转全部角色卡并优先消费 `agent_eval.json` 涌现目标 |
| **P1** | `resume()` 缺少写回检查点与刷新导出物 | `app/src/main.rs`, `world.rs` | 新增 `World::turn()`；`resume()` 续跑后落新检查点并调用 `finalize_worldsim_artifacts` |
| **P1** | `resume()` 截断 `audit/degrade.jsonl` 历史 | `world_asm/src/world.rs:1166` | `bind_ledger` 改为追加写（`OpenOptions::create + append`） |
| **P1** | `apply_checkpoint_cfg` 丢失 `rng` / `schedule` / `economy` / `roster` | `world_asm/src/world.rs` | 按档/状态仓完整重建上述 4 项 |
| **P1** | 经济系统未在回合 `settle` 中驱动 | `world_asm/src/engine.rs`, `world.rs` | 新增 `World::settle_economy`，在 `settle` 步调用 `world_mech::economy::Deps::settle` 并记入 `settle_notes` |
| **P1** | 跨午夜 `Turn.hour_after` 校验口径冲突 | `kernel_schema/src/model.rs:587` | `validate_turn_record` 放行 24h 取模跨午夜推进（`hours_advanced >= 0` 且两小时均在 `[0,24)`），保留异常值拒收测试并新增跨午夜单测 |
| **P1** | `resume()` 空间网格宽度恒为 1 | `world_asm/src/world.rs` | `place_count` 随 `cfg` 分区持久化，恢复时重建 `Space` 后再重建 `Weather` |
| **P1** | `build_world` 种子防重局部失效 | `app/src/wiring.rs` | 保留原 `build_world` 签名兼容，新增 `build_world_with_registry` 并由 `main.rs::chain` 传入调用方持有的 `Registry` |
| **P2** | 因果边 `edges.jsonl` 未写入/未导出 | `kernel_store/src/atomlog.rs`, `engine.rs`, `wiring.rs` | 新增 `atomlog::Log::edges(&self)`；`engine.rs` 记录 `event/<eid>/aid` 并将 `plan.cause_id()` 落入 `event.dependencies` 与 `edges.jsonl`（`Bond::Causes`）；`export_material_pack` 真实导出 `edges` |
| **P2** | `judge::Ctx.reputation` 写死 `0.0` | `world_asm/src/world.rs`, `engine.rs` | 新增 `World::agent_reputation` 从状态仓 `agent/<name>/reputation` 读取有限值 |
| **P2** | `chain()` 缺 `--seed` 且未复用 `agent_eval.json` | `app/src/cli.rs`, `main.rs`, `worldsim_pipe.rs` | `Command::Chain` 新增 `--seed`（默认 0）；新增 `load_agent_eval` 并在 `chain`/`resume` 启动时读取既有目标 |
| **P2** | `snapshot_dir` 同 basename 碰撞风险 | `world_asm/src/world.rs` | 暴露单一定义点 `pub fn snapshot_dir`，附加 `run_dir` 全路径 64-bit FNV-1a 摘要（`resume.rs` 直接复用） |
| **P2** | `audit/cost.jsonl` 与 `Turn` 字段长期全零 | `world_asm/src/engine.rs` | 真实回填 `plan_digest`、`components_ran`、`llm_slots`/`llm_slots_denied`、`hours_advanced`/`hour_after` 及 `world.cost_mut()` |
| **P3** | `project_error_root.rs` 过期 `novel` 注释与测试名 | `app/tests/project_error_root.rs` | 更新为现存 8 处实现与 `root_trait_covers_the_eight_impls` |

---

## 四、验证结果与诚实边界

- **静态门禁（全部 EXIT 0）**：
  - `tools check-dependency-direction --manifest-path Cargo.toml`：`RC_DEP=0`
  - `tools check-adapter-readonly`：`RC_RO=0`（`FS_WRITE_NAMED_EXCEPTIONS = 6` 行号已精确对齐）
- **5 个纯 `worldsim` crate 全量测试（不依赖 `psychepipe`，全部通过）**：
  - `kernel_schema` + `kernel_engine` + `kernel_store` + `world_mech` + `world_asm`：**`491 passed, 0 failed, 0 ignored`**（含 `kernel_schema` 3/3 与 `world_asm` 4/4 compile-fail doc-tests）
- **`app` 与 `world_asm` 闭环复跑（全部通过）**：
  - `cargo test -p world_asm --test resume`：**`3 passed, 0 failed`**（含二次 `save_checkpoint -> resume` 验证 `clock_partition` 持久化 `turn == 4`）。
  - 上游 `crates/psychepipe` 恢复编译后，`cargo test -p app --test wiring`：**`10 passed, 0 failed`**（含 `causal_edge_checkpoint_resume_and_cost_roundtrip` 端到端闭环验证：因果边 `edges.jsonl` 写读与 `material_pack.json` 导出、`clock_partition` 持久化、`degrade.jsonl` 追加保留、`cost.jsonl` 累计差分与 `round` 真实保持、跨世界 `Registry` 防重、FNV-1a `snapshot_dir` 防碰撞、`load_agent_eval` 复用）。
  - 加上首轮已全绿的 `app` 其余测试套件（`config` 3、`exit_code` 4、`flint_lifecycle` 8+1 ignored、`project_error_root` 4、`shutdown` 8），`worldsim` 全部 6 个核心 crate 静态门禁与测试均已全绿。

---

## 五、诚实保留的暂缓 / 待实跑项

| 模块 / 能力 | 当前位置 | 原因 | 后续触发条件 |
|---|---|---|---|
| **战斗系统**（`combat`, `combat_mc`） | `archive/cut_wave4_combat_20261226/` | 按要求暂缓 | 开发战斗阶段时恢复 |
| **战斗规划/微 GOAP**（`combat_plan`, `mini_goap`） | `archive/cut_20261225/` | 按要求暂缓 | 同上 |
| **精神动力学**（`psychodynamics`） | `archive/cut_20261225/` | 硬依赖 `narrative_agent::combat::Rng` | 恢复战斗 `Rng` 或抽取共享随机 trait |
| **画面层**（`face_bevy` + `kernel_engine::face`） | `crates/face_bevy/` + `archive/cut_wave2_20261226/` | 按要求暂缓（未移出工作区） | 启用渲染界面时恢复对接 |
| **`evolve_persona_jung` / `augment_persona_from_psyche` 自动挂环** | `app::worldsim_pipe`（已封装有测试） | 需实跑 LLM 质量校准与上游 `Psyche` 输入 | 硬件/上游窗口到来后启用 |
| **真实 LLM 实跑验收** | — | 当前无 GPU/LLM 硬件窗口 | 硬件窗口到来后跑通 `Chain` / `Resume` 全流程 |
