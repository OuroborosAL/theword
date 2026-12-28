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

- `crates/kernel/` — **底座内核大模组**（`31` 文件 · `12,304` LOC）
  - `src/schema/` — 共享契约底座（闭集宏 `wire_closed_set!`、数据模型、错误根、原子 IO 与 `safe_dir_under`、端口 trait、素材包十三闸、`tuning.rs` 90 活跃常量）
  - `src/engine/` — 确定性内核（逻辑钟、纯函数历法 `calendar`、天光曲线、6 流 PRNG、运行期动态 `Space` 与寻路、跨多日 `(day, hour)` 调度队列）
  - `src/store/` — 流式零 `fs::read` 三流件与状态真源（批提交 `state.json`、滚动裁剪与水位检查点、只读 `open_readonly`、`export_pack_with_day`）
- `crates/world/` — **世界推演大模组**（`23` 文件 · `12,878` LOC）
  - `src/mech/` — 机制层（角色、复式经济与声誉衰减、`EnvCtx` 判定、缓存、审计、`place_cells` 一致性哨兵、天气暴露与视距折减、世界观、观察面）
  - `src/asm/` — 装配与固定五步回合引擎（拆分为 `world.rs` + `world_{brief,items,social,economy,memory}.rs`、`turn.rs`、`engine.rs`）
- `crates/mind/` — **角色心智与设定大模组**（`22` 文件 · `6,637` LOC）
  - `src/primitives/` — 精简核心原语（`Freud`/`Jung`/`Psyche` 与时间原语）
  - `src/adapter/` — 世界观只读适配层（`material_pack` → 只读 `View`）
  - `src/persona/` — 画像与人格演化（全部 5 处出站绑定闭集 JSON Schema、`psyche_from_value`）
  - `src/sim/` — 心智推演（分层加权记忆 `memory.rs`、跨回合 `BdiSnapshot` `bdi.rs`、创伤传染 `drives.rs`、规划、意图、async 常态基线）
- `crates/llm/` — **推理传输大模组**（`11` 文件 · `5,804` LOC：schema 绑定客户端、`transport/{mod,throttle,circuit,sse}.rs`、`PriorityGate`、3 态 `CircuitBreaker`、`cassette.rs` 确定性录制回放、增量复读早停）
- `crates/app/` — **唯一薄主干（Trunk）**（`14` 文件 · `6,613` LOC：`main.rs`、`commands.rs`、`runner.rs`、`cli`、`config`、`roundlock`、`planner`、`pipeline`、`wiring`、`metrics`、`scaffold`、`inspect`、`rewind`；9 个子命令：`init` / `validate` / `chain` / `resume` / `rewind` / `inject` / `inspect` / `export` / `check-run-dir`）。
- `crates/support/` — 测试断言支撑（dev-only，`63` LOC）。

## Documentation & Handoff

- **项目交接书（重装/接手必读）**：[`docs/HANDOFF_20261229.md`](docs/HANDOFF_20261229.md)
- **交互式动态架构蓝图（浏览器直接打开）**：[`docs/worldsim_architecture_map.html`](docs/worldsim_architecture_map.html)
- **实跑前 4 路总审查报告**：[`docs/WORLDSIM_FULL_PRERUN_AUDIT_20261227.md`](docs/WORLDSIM_FULL_PRERUN_AUDIT_20261227.md)
- **架构缺口分析与 Phase 1–4 闭环记录**：[`docs/WORLDSIM_ARCHITECTURE_GAP_ANALYSIS_20261227.md`](docs/WORLDSIM_ARCHITECTURE_GAP_ANALYSIS_20261227.md)
- **历史审计与拆分档案**：`docs/history/`

## Verification

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -W clippy::all
cargo test --workspace --no-fail-fast
```

Baseline (`02e22db`): **0 clippy warnings · `851 passed; 0 failed; 2 ignored`**.

## Scope

`novel` (`storygen`), `decon_next` / `psychepipe` (sibling repo [OuroborosAL/decon](https://github.com/OuroborosAL/decon)), `face_bevy`, deferred combat modules (`combat*`, `mini_goap`, `psychodynamics`), and upstream gate tooling (`tools`) are excluded.
