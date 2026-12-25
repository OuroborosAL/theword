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

- `crates/kernel/` — **底座内核大模组**
  - `src/schema/` — 共享契约底座（闭集宏 `wire_closed_set!`、数据模型、错误根、原子 IO、端口 trait、素材包十三闸）
  - `src/engine/` — 确定性内核（逻辑钟与跨午夜进位、天光曲线、6 流 PRNG 与跨世界防重、空间网格与寻路、调度队列）
  - `src/store/` — 流件与状态真源（atoms / edges / events、`Store` 唯一写入口、分区检查点、只读 `edges(&self)` 与素材包导出）
- `crates/world/` — **世界推演大模组**
  - `src/mech/` — 机制层（角色、经济两闸与结算、K 票判定、缓存、审计、一致性哨兵、天气、视线、世界观、观察面）
  - `src/asm/` — 装配与固定五步回合引擎（`World`、`Turn` 状态机、`Engine` 主循环、感知快照、移动、目击、记忆、声誉社交、死亡退环、交易执行）
- `crates/mind/` — **角色心智与设定大模组**
  - `src/primitives/` — 纯原语底座（基线统计、比例帽、时间解析、文本规范化、闭集）
  - `src/adapter/` — 世界观只读适配层（`material_pack` → 只读 `View`、配置与降级转发）
  - `src/persona/` — 画像与人格演化（构建判定、画像模板、荣格四层演化、心理增信）
  - `src/sim/` — 心智推演与建卡基线（瞬态状态、驱力、意图、规划、世界常态基线、导演契约类型）
- `crates/llm/` — **推理传输大模组**（schema 绑定 HTTP 客户端、传输白名单、SSE 解析、JSON 抢救、48 字尾窗复读熔断）
- `crates/app/` — **唯一薄主干（Trunk）**：仅依赖 `kernel` / `world` / `mind` / `llm` 四个大模组，包含 `cli`、`config`、`roundlock`、`planner`、`pipeline`、`wiring`、`main`（子命令：`chain` / `resume` / `check-run-dir`）。
- `crates/support/` — 测试断言支撑（dev-only）。

## Verification

```bash
cargo check --workspace --all-targets
cargo test --workspace --no-fail-fast
```

## Scope

`novel` (`storygen`), `decon_next` / `psychepipe` (sibling repo [OuroborosAL/decon](https://github.com/OuroborosAL/decon)), `face_bevy`, deferred combat modules (`combat*`, `mini_goap`, `psychodynamics`), and upstream gate tooling (`tools`) are excluded.
