# theword — World-Simulation Stack

Pure `worldsim` workspace organized as **4 cohesive domain modules + 1 thin trunk (`app`)**:

```text
          app  (薄主干：CLI / 规划 / 编排 / 外部端口)
      ┌────┼────┬────┐
   world  mind  llm  │
      └────┼────┴────┘
         kernel  (底座内核：契约 / 引擎 / 存储)
```

## Layout

- `crates/kernel/` — **底座内核大模组**（`31` 文件 · `12,592` LOC）
  - `src/schema/` — 共享契约底座（闭集宏 `wire_closed_set!`、数据模型、错误根、原子 IO 与 `safe_dir_under`、端口 trait、素材包十三闸、`tuning.rs` 90 活跃常量）
  - `src/engine/` — 确定性内核（逻辑钟、纯函数历法 `calendar`、天光曲线、6 流 PRNG、运行期动态 `Space` 与寻路、跨多日 `(day, hour)` 调度队列）
  - `src/store/` — 流式零 `fs::read` 三流件与状态真源（批提交 `state.json`、滚动裁剪与水位检查点、只读 `open_readonly`、`export_pack_with_day`）
- `crates/world/` — **世界推演大模组**（`23` 文件 · `14,587` LOC）
  - `src/mech/` — 机制层（角色、复式经济与声誉衰减、`EnvCtx` 判定、缓存、审计、`place_cells` 一致性哨兵、天气暴露与视距折减、世界观、观察面）
  - `src/asm/` — 装配与固定五步回合引擎（拆分为 `world.rs` + `world_{brief,items,social,economy,memory}.rs`、`turn.rs`、`engine.rs`）
- `crates/mind/` — **角色心智与设定大模组**（`22` 文件 · `6,957` LOC）
  - `src/primitives/` — 精简核心原语（`Freud`/`Jung`/`Psyche` 与时间原语）
  - `src/adapter/` — 世界观只读适配层（`material_pack` → 只读 `View`）
  - `src/persona/` — 画像与人格演化（全部 5 处出站绑定闭集 JSON Schema、`psyche_from_value`）
  - `src/sim/` — 心智推演（分层加权记忆 `memory.rs`、跨回合 `BdiSnapshot` `bdi.rs`、创伤传染 `drives.rs`、规划、意图、async 常态基线）
- `crates/llm/` — **推理传输大模组**（`12` 文件 · `6,675` LOC：schema 绑定客户端、`transport/{mod,http,throttle,circuit,sse}.rs`、进程内 HTTP 客户端、`PriorityGate`、3 态 `CircuitBreaker`、`cassette.rs` 确定性录制回放、增量复读早停）
- `crates/app/` — **唯一薄主干（Trunk）**（`14` 文件 · `8,715` LOC：`main.rs`、`commands.rs`、`runner.rs`、`cli`、`config`、`roundlock`、`planner`、`pipeline`、`wiring`、`metrics`、`scaffold`、`inspect`、`rewind`；9 个子命令：`init` / `validate` / `chain` / `resume` / `rewind` / `inject` / `inspect` / `export` / `check-run-dir`）。
- `crates/support/` — 测试断言支撑（dev-only，`63` LOC）。

## Documentation & Handoff

- **当前交接书（入口 / 现状 / 开工顺序，先读）**：[`docs/HANDOVER.md`](docs/HANDOVER.md)，含 2027-01-01 目录归拢、同步构建与无窗验证记录。
- **项目规则与开工引导（以后开任务先读）**：[`docs/GOLDEN_RULES.md`](docs/GOLDEN_RULES.md)
- **模组与模块拆分（每天只攻一个模块）**：[`docs/MODULES.md`](docs/MODULES.md)
- **子代理名册（每次从已有分类里挑选）**：[`docs/AGENTS.md`](docs/AGENTS.md)
- **2026-12-31 项目现状**：[`docs/reports/20261231/MASTER.md`](docs/reports/20261231/MASTER.md)
- **项目交接书（重装/接手必读）**：[`docs/HANDOFF_20261229.md`](docs/HANDOFF_20261229.md)
- **Bones Windows 编译环境**：[`docs/BONES_WINDOWS_TOOLCHAIN.md`](docs/BONES_WINDOWS_TOOLCHAIN.md)。当前用 MSYS2 Clang 23.1.8；LLVM 官方发布 x64 Windows 的 23.1.8 或更新包后，验证通过再换成官方编译器。
- **交互式动态架构蓝图（浏览器直接打开）**：[`docs/worldsim_architecture_map.html`](docs/worldsim_architecture_map.html)。首页「00 · 系统全景」给出推演、运行产物、Bones 画面层与玩家之间的现状和预期；01–04 是 theword 内部的分层蓝图、回合时序、依赖矩阵与模块台账。
- **实跑前 4 路总审查报告**：[`docs/WORLDSIM_FULL_PRERUN_AUDIT_20261227.md`](docs/WORLDSIM_FULL_PRERUN_AUDIT_20261227.md)
- **架构缺口分析与 Phase 1–4 闭环记录**：[`docs/WORLDSIM_ARCHITECTURE_GAP_ANALYSIS_20261227.md`](docs/WORLDSIM_ARCHITECTURE_GAP_ANALYSIS_20261227.md)
- **历史审计与拆分档案**：`docs/history/`

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -W clippy::all
cargo test --workspace --no-fail-fast
```

Baseline (`feba824`): **`983 passed; 0 failed; 2 ignored`**.

## Scope

`novel` (`storygen`), `decon_next` / `psychepipe` (sibling repo [OuroborosAL/decon](https://github.com/OuroborosAL/decon)), `face_bevy`, deferred combat modules (`combat*`, `mini_goap`, `psychodynamics`), and upstream gate tooling (`tools`) are excluded.

## Picture

The old Bevy picture crate is archived and no longer in this tree. The observer window in [`view/`](view/README.md) is shelved together with local LLM inference and is not being advanced. The active playable entry is the Soulslike walk game in [`view/walk/`](view/walk/README.md).

```powershell
# 先要有一个模拟局目录：runs/ 的示例输出已在 2027-01-01 清理中从工作区删除，
# 可 `git checkout HEAD -- runs` 恢复，或用 crates/app 重新生成：
node view/sync-run.mjs .\runs\demo
# then, from the Bones checkout:
# node tools/bones check theword_view.main
```
