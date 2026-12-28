# Worldsim 架构图缺失模块与功能联合研究报告（2026-12-27）

- **基准仓库**：`OuroborosAL/theword.git`（`main @ 7a8a59c`，隔离克隆 [theword_check](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/scratch/theword_check)）
- **对照图纸**：[worldsim_architecture_map.html](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/worldsim_architecture_map.html)（**已同步升级为瑞士栅格四视图蓝图，对齐 `02e22db`**）
- **参与方式**：复用 4 路持久化 `self` 子代理（**纯只读，零代码修改**）：**Kernel Auditor** / **World Auditor** / **Mind & LLM Auditor** / **App Trunk Auditor**
- **严守边界**：仅 pure `worldsim`（排除小说正文生成 `novel`、上游 `decon_next`、`psychepipe`、视觉 `face_bevy` 与暂缓的战斗）。

---

## 一、全局判决（Verdict）

> [!TIP]
> **Round 4 巨石拆分、流式 IO 止损与 50 回合 Soak 验收已全部落地并推送（`OuroborosAL/theword.git` `main @ 02e22db`，25 文件 `+6,672 / -5,073`）！**
> - `cargo fmt --all -- --check`：**EXIT 0（零差异）**
> - `cargo clippy --workspace --all-targets -- -W clippy::all`：**EXIT 0（0 errors, 0 warnings）**
> - 全仓测试：**`851 passed; 0 failed; 2 ignored`**（`kernel 347` / `world 173` / `mind 110` / `llm 165 (1 ignored)` / `app 56 (1 ignored)` / `support 0`；**`102` 源码文件 · `44,299` 行**）
> - **Round 4 成果**：① `world.rs` `3,737L → 1,620L`（-56.7%，拆为 `world_{brief,items,social,economy,memory}.rs`）+ `World::calendar_date()`；② `transport.rs` `2,711L → transport/{mod,throttle,circuit,sse}.rs`；③ `main.rs` `1,601L → 289L`（-81.9%，拆为 `commands.rs` + `runner.rs`）；④ `kernel/src/store` 全目录 `fs::read(` **13 → 0**（复用单缓冲 `stream_lines`，峰值 `O(单行)`）+ `phase4_soak.rs`；⑤ `--cassette-record` / `--cassette-replay`（`CassetteAsk` 零网络复现，双传严格退出码 `2`）+ 50 回合全链路 `stress_soak.rs` + `soak_mind.rs` + `cassette_concurrency.rs`。
> - **剩余刻意保留边界**：`kernel::schema::consts::Model` 旧域闭集变体（保护跨仓枚举契约）、`safe_dir_under` 暂未替换 `world::snapshot_dir` CWD 相对布局（保护旧测试契约）。

> [!NOTE]
> *历史里程碑：`e4dc468`（12→4 归并）→ `e515f90`（Round 2 清 11 P0）→ `7a8a59c`（Round 3 净删 2,122L）→ `17fc869`（Phase 1+2 闭环）→ `655682f`（Phase 3 演化与运维）→ `02e22db`（Round 4 拆巨石 + 流式 IO + 50 回合 Soak）。*

*(下方保留原始 4 路缺口分析与漂移基准供溯源：)*

> [!IMPORTANT]
> **工程底座已达标 GO（`783 passed; 0 failed`、`clippy 0` 警告），但从产品视角看，当前架构仍处于「写口齐全、反馈闭环普遍断裂」的 1.0 骨架期。**
>
> 四路子代理**独立交叉印证**了同一个核心瓶颈：大量状态已经写入 `state.json` / `events.jsonl`（性格、需求、余额、债务、信任、谣言 `whispers`、天候暴露度、计划进度），但**既没有回喂给角色感知与判定器，也没有触发下游物理后果与因果升级**。如果不补上这些回环，真实 LLM 窗口打开后，世界容易退化为「无性格、无记忆仇怨、无环境约束、线性记账」的平淡对话流。

---

## 二、四路交叉印证的 6 大核心断环（最高共识）

| # | 核心断环 | 交叉发现方 | 精确代码实证 | 影响 |
|---|---|---|---|---|
| **1** | **「身体/社交/谣言/规则 → 感知与判定」双盲** | Mind + World | `Perception`（`world.rs:1473-1503`）仅含 12 字段，**缺失 `persona`/`needs`/`anxiety`/`balances`/`debts`/`whispers`/`trust_map`/`faction`/`co_located_agents`**；`judge::Ctx` 缺失地点、光照、天气、记忆、世界规则与需求。 | 角色看不见自己快饿死、欠债、被谁背叛、听过什么谣言，判定器也对黑夜/沙尘暴失明。 |
| **2** | **经济/债务/天气/调度「只记账或空转，无物理后果」** | World + Kernel | `economy.rs:858-908` 缺粮/欠费/欠息**只写文本 note**；`record_debt`（`world.rs:812`）与 `schedule_event`（`world.rs:1060`）**全仓零生产调用**；`weather.dust()` 未同步 `Space`，`dose_rate/decay` 未消费。 | 缺乏真实稀缺、违约催债、暴露伤害与因果升级链。 |
| **3** | **跨回合 BDI 计划、分层记忆与性格演化未闭环** | Mind + App | `pipeline.rs:41-118` 每次重建空 `Plan`/默认 `States`；`recall_agent_memory`（`world.rs:1153-1200`）仅倒序取最近 `≤64` 条事件原文（无重要性/相关性打分、无摘要压实）；`evolve_persona_jung` 在 `main.rs` **零调用**且 `World` 缺 `set_agent_persona()` 写口；`material_pack.json` 中 `psyche`/`reflections`/`trajectory` 恒空（`wiring.rs:903-906`）。 | 跑 500 回合角色性格不成长、旧仇超过 64 条即遗忘、没有跨回合多步计划推进。 |
| **4** | **LLM 结构化约束、限流、熔断与压测指标未全覆盖** | Mind/LLM + App | `mind::persona` 全部 **5 处出站调用 `schema_json: None`**；`jsonsafe` 超长只硬拒不动态裁剪；`with_throttle`、`enable_usage_observation`、TTFT/tok/s 指标与熔断器均未接入生产；`app` 无 `run_report.json` 阶段耗时与涌现度统计。 | 高并发 GPU 压测期易出现无约束 JSON 重试风暴、雪崩排队，且缺乏量化压测报表。 |
| **5** | **长跑存储写放大、无归档/裁剪与跨午夜调度缺陷** | Kernel + App | `schedule::Queue` 仅存日内 `hour: f64`（跨午夜错乱）；`state::Store::write_entry` 单回合重写整份 `state.json` 15–30 次（O(N²) 写放大）；`atomlog::archive_old_atoms` 零调用，`eventlog` 内存无限增长，`checkpoint` 零滚动裁剪；`main.rs` 每回合无条件全量 `save_checkpoint` + `refresh_agent_eval`。 | 百回合/千回合无人值守长跑会遭遇磁盘 I/O 与内存膨胀，多日定时事件必然错乱。 |
| **6** | **「部分设定 → 自动运行 → 观测干预」产品外环缺失** | App + Kernel + World | 仓库根无 `configs/` 模板，`cli.rs` 仅 `chain`/`resume`/`check-run-dir` 3 个命令；缺 `init`（部分设定自动补全）、`validate`（离线预检）、`inspect`（时间线/关系/债务摘要）、`rewind`（接线既有 `rollback_entry`）、`export --verify-only`；`spawn_vram_probe` 读数被丢弃；`Reaction` 队列无连发上限可互相乒乓饿死其他角色。 | 无法开箱从部分设定冷启动，运行期是黑箱，跑偏不可回滚，VRAM 接近上限无告警。 |

---

## 三、分模组缺失模块/功能清单

### 3.1 `crates/kernel`（底座与数据模型）

| 优先级 | 缺口 | 证据 / 现状 | 建议落点 |
|---|---|---|---|
| **P0** | **跨多日绝对时刻调度队列 + 原生序列化** | `engine/schedule.rs:265` 仅存 `[0, 24)` 日内 `hour`，且未实现 `Serialize`；`world.rs` 被迫双写镜像。 | `engine/schedule.rs`（`Timestamp { day, hour }` + `to_state`/`from_state`） |
| **P0** | **长跑存储可扩展三件套** | `state.rs:146` 每次单键写全量重写 `state.json`；`atomlog::archive_old_atoms` 零调用；`eventlog` 无归档；`checkpoint` 无裁剪。 | `store/state.rs`（批量提交）、`store/checkpoint.rs`（`prune_keep`）、`store/eventlog.rs`（分片归档 + `BufReader`） |
| **P0** | **一等公民：具名物品/容器/所有权 & 契约/承诺生命周期** | `economy.rs` 仅同质数量账；`space::Object` 只读冻结无 `owner`/`locked`；`debts` 仅只增 JSON 数组无 `status`/`due_day`。 | `schema/model.rs` + `engine/space.rs` |
| **P1** | **`Space` 运行期动态可变接口** | `engine/space.rs:478-543,692-805` 零写方法，世界无法开门/上锁、点灭灯具、生成尸体、修改 `place_cells`。 | `engine/space.rs`（增改移对象 + 自动 `invalidate()`） |
| **P1** | **显式根锚定 `safe_dir_under`** | `schema/fsio.rs:348-350` 锚死 CWD，跨目录 `resume` 丢快照。 | `schema/fsio.rs` + `store/checkpoint.rs` |
| **P1** | **查询索引与 `open_readonly` 安全读** | `eventlog` 缺按 `turn`/`who`/`where`/`kind` 索引；`atomlog` 缺邻接索引；`state` 缺前缀扫描；缺纯只读打开模式。 | `store/{eventlog,atomlog,state}.rs` |
| **P1** | **`Model` 闭集与 `When.day` 断链** | `consts.rs:88-130` 含 41 个旧 `decon`/`novel` 变体，缺 worldsim 位点；`Snapshot` 无 `day` 致 `state.json`/`material_pack.json` 硬编码 `day: None`。 | `schema/consts.rs` + `store/pack_export.rs` |
| **P1** | **派系实体 / 秘密与结构化信念 / 多维关系边 / 目标状态机** | 现有 `faction` 仅裸串、`rel/*/trust` 仅单维 `f64`、`Edge` 两端是 `aid` 而非实体、`goals` 无状态机。 | `schema/` + `store/state.rs` |
| **P2** | **历法季节 & 地点元信息** | `Clock` 无周/月/季/节日；`Space` 缺室内外/容量/隐蔽度/资源属性；`state` 无观测端只读视图。 | `engine/{clock,daylight,calendar}.rs` |

### 3.2 `crates/world`（推演机制与涌现动力学）

| 优先级 | 缺口 | 证据 / 现状 | 建议落点 |
|---|---|---|---|
| **P0** | **`WorldDirector` 确定性规则触发与因果升级器** | `schedule_event`、`record_debt` 零调用；`settle` 缺粮/欠费只记文本；`Regular` 回合缺 `cause_eid` 串联。 | `world/src/asm/` 新增零 LLM 触发环 |
| **P0** | **`Perception` 与 `judge::Ctx` 全状态投影** | 规划器缺 `needs`/`balances`/`debts`/`whispers`/`trust`/`faction`/`co_located_agents`；`judge` 缺 `location`/`light`/`weather`/`memories`/`world_rules`。 | `world.rs::perceive_snapshot` + `mech/judge.rs` |
| **P1** | **空间拓扑升级 + `place_cells` 注册 + 天气联动** | `build_space`（`world.rs:2032`）为 1D 无墙直线室外，`indoor_mask` 全室外，`consistency.rs` 事实核查空转；`weather.dust()` 未影响 `sight`，`dose_rate/decay` 未累计扣血。 | `world.rs` + `mech/weather.rs` + `mech/consistency.rs` |
| **P1** | **经济稀缺与生产循环** | 无供需价格、`Work` 无自动产出、`boost`/`evidence_threshold`/`pitch_*` 未接线。 | `mech/economy.rs` |
| **P1** | **谣言衰减/失真/辟谣 + 听觉传播** | `propagate_rumor` 原样复制文本；`sight.rs:97-99` `hear_radius` 未实现；无秘密与误传置信度。 | `world.rs` + `mech/sight.rs` |
| **P1** | **差异化社交反馈 + 声誉衰减 + 派系演化** | `update_reputation_and_social` 硬编码常量，未读 `reputation_decay/min/max`，不区分受害者/盟友/旁观者。 | `world.rs` + 新增 `mech/social.rs` |
| **P1** | **部分设定装配校验与默认预设层** | 三份 YAML 缺任一字段即 fail-closed；`af_world` 不合 `view` 契约时静默丢弃 `worldview`；缺跨段自洽检查（如耗粮>0 但零初始粮且零产出）。 | `mech/config.rs` + `world.rs::World::new` |
| **P1** | **自然衰亡路径 & 反应队列防饿死** | `W-11` 回钳阻断纯时间饿死；`enqueue_reaction` 对所有目击者无差别压队且无连发上限。 | `mech/agents.rs` + `world.rs::next_scheduled_turn` |
| **P2** | **死后遗产清算 & 新人/旅人补员** | 死者钱粮债权冻结，人口单调衰减直至世界空转。 | `world.rs::check_and_apply_death` |

### 3.3 `crates/mind` & `crates/llm`（心智建模与推理韧性）

| 优先级 | 缺口 | 证据 / 现状 | 建议落点 |
|---|---|---|---|
| **P0** | **分层记忆与相关性检索** | `recall_agent_memory` 仅取最近 ≤64 条；`whispers` 只写不读；无摘要压实、无 `is_major`/情绪/主体相关性打分。 | `mind/src/sim/memory.rs` + `world.rs` |
| **P0** | **跨回合 BDI 意图与多步计划持久化** | `mind::sim::{drives,intents,planning}` 多数函数（`pick_goal`/`stall_update`/`should_replan`/`cem_plan` 等）0 生产调用，仅瞬态评估。 | `state` 持久化 `plan`/`intents` + `main.rs` 驱动 |
| **P0** | **`mind::persona` 全 5 处出站补齐 JSON Schema** | `construction.rs:147,245`、`persona.rs:310`、`personality_evolution.rs:164`、`psyche_conf.rs:221` 均为 `schema_json: None`。 | 补严格闭集 `schema_json: Some(...)` |
| **P0** | **Prompt 版本化 + 静态前缀 KV 排布 + Token 动态裁剪** | `jsonsafe.rs:240-290` 超长只硬拒；`planner.rs:70-86` 无上限序列化；提示词缺 `PROMPT_VERSION`。 | `app/src/planner.rs` + `world/src/mech/judge.rs` + `llm` |
| **P1** | **性格演化触发器 + `World::set_agent_persona` 写口 + `Psyche` 契约** | `main.rs` 对 `evolve`/`augment`/`templates` 0 调用；`Row.psyche` 为自由 `Value`，缺统一输入契约。 | `world.rs` + `app/src/main.rs` + `pipeline.rs` |
| **P1** | **理论心智（ToM）与情绪应激/创伤/传染偏置** | 无「主观猜测 vs 客观真相」信念槽；无创伤/情绪衰减与同格情绪传染；`drives::{Kind,Verdict}` 与 `judge` 重复。 | `mind/src/sim/` + `world.rs` |
| **P1** | **并发优先级限流 + 熔断器 + 请求级指标** | `with_throttle` / `enable_usage_observation` 0 生产调用；缺 TTFT / tok/s / salvage / `rep_tripped` / `CircuitBreaker`。 | `llm/src/transport.rs` + `app/src/wiring.rs` |
| **P1** | **确定性 `seed` 协议字段 + Record-and-Replay Cassette** | `ChatBody` 无 `seed`；缺有序 SSE 会话录制回放夹具。 | `llm/src/transport.rs` + 测试夹具 |

### 3.4 `crates/app`（薄主干、编排与产品外环）

| 优先级 | 缺口 | 证据 / 现状 | 建议落点 |
|---|---|---|---|
| **P0** | **`app/src/metrics.rs` + `audit/run_report.json`** | `report_ledger` 仅打 stderr；无阶段耗时 p50/p95/p99、回退率/缓存命中率、VRAM 峰值及涌现度量化计数。 | 新增 `app/src/metrics.rs` + `--report-json` |
| **P0** | **`Command::Init`（部分设定脚手架）** | 仓库根无 `configs/` 模板，用户只给部分 YAML 无法一键开跑。 | 新增 `app/src/scaffold.rs` + `cli.rs` |
| **P0** | **`Command::Inspect`（人类可读观测面）** | `cli.rs` 仅 3 命令，运行期/跑后都是 JSONL 黑箱。 | 新增 `app/src/inspect.rs` |
| **P1** | **`Command::Validate` / `--dry-run`** | 改完配置要等拉起服务（最长 600s）才发现 YAML/资产/世界观错误。 | `cli.rs` + `main.rs`（零 LLM 预检） |
| **P1** | **`Command::Rewind` & `Command::Inject`（导演干预）** | `audit::rollback_entry` 与 `atomlog::rollback_to_aid` 零接线；无法回滚分叉或注入 `Class::Director` 事件。 | `cli.rs` + `app/src/inspect.rs` |
| **P1** | **`VRAM` 监控消费 + `--audit-every` / `--checkpoint-every` / `--eval-every`** | `spawn_vram_probe` 读数被丢弃；守恒仅收尾跑一次；每回合无条件全量 checkpoint/export。 | `wiring.rs` + `cli.rs` + `main.rs` |
| **P1** | **启动期/规划期 Ctrl-C 响应 + 时钟回滚 + 故障注入测试** | `spawn_stop` 未包裹 `await_ready`/`propose_action`；失败仅回滚移动未回滚 `travel_h`；缺强杀/截断尾行/锁竞争集成测试。 | `main.rs` + `world.rs` + `app/tests/` |
| **P1** | **`Command::Export --verify-only` + `schema_version`** | `world_baseline.json`/`agent_eval.json` 无版本号；`load_agent_eval` 静默吞错。 | `pipeline.rs` + `cli.rs` |
| **P2** | **`--bootstrap-baseline`（Turn 0 前扩展常识）& 缓存体积治理** | `derive_world_baseline` 仅收尾运行（闭环倒置）；`judge_cache.jsonl` 无限增长无轮转。 | `main.rs` + `pipeline.rs` |

---

## 四、三阶段推荐补齐路线图（按 ROI 排序）

```mermaid
flowchart LR
    P1["Phase 1 · 压测窗口前最小护栏\n(零 LLM / 低风险)"]
    P2["Phase 2 · 实跑涌现质变\n(闭环回喂 + BDI + Schema)"]
    P3["Phase 3 · 长期演化深度\n(社会生态 + 导演干预)"]
    P1 --> P2 --> P3
```

### Phase 1：压测窗口前最小护栏（建议优先落地，全部零 LLM）
1. **`app/src/metrics.rs`（`run_report.json`）** + 接入 `llm::enable_usage_observation`（TTFT/tok/s/salvage/`rep_tripped`）+ `spawn_vram_probe` 通道化；
2. **`kernel::store` 长跑止损**：`state::Store` 批量提交（消除单回合 15–30× 重写）+ `checkpoint` 滚动保留 + `--checkpoint-every` / `--eval-every` / `--audit-every`；
3. **`kernel::engine::schedule::Queue` 跨多日 `(day, hour)` + 原生序列化**，并给 `Reaction` 队列加连发上限防乒乓饿死；
4. **`app::cli` 补齐 `Init` / `Validate` / `Inspect`**（打通「部分设定 → 一键运行 → 可读时间线」第一公里）。

### Phase 2：实跑涌现质变（拿到真实 GPU 反馈的同时放大故事质量）
1. **闭环 `Perception` + `judge::Ctx` 全状态注入**（`needs`/`balances`/`debts`/`whispers`/`trust_map`/`faction`/`co_located_agents`/`light`/`weather`/`world_rules`）；
2. **零 LLM `WorldDirector` 规则触发与因果升级器**（激活 `schedule_event`、`record_debt`、`settle` 缺粮/欠费后果、`weather.dust()` 联动 `sight` 与 `dose` 累积、`cause_eid` 串联、`build_space` 注册 `place_cells`/`indoor`）；
3. **Mind + LLM 生产闭环**：`mind::persona` 5 处出站补 `schema_json`、`PROMPT_VERSION` + KV 静态前缀 + Token 动态裁剪、`CircuitBreaker` + `with_throttle`；持久化 BDI `Plan`/`intent::Book` + 分层相关性记忆检索 + `World::set_agent_persona` + `evolve_persona_jung` 按事件触发。

### Phase 3：长期演化与可干预深度
1. **`Space` 运行期动态可变接口**（门锁/灯具/尸体/道具）+ **具名物品/容器/所有权** + **派系动态组织/外交/背叛** + **谣言失真/辟谣与 ToM 主观信念层**；
2. **`Command::Rewind` / `Inject` / `Export --verify-only`** + `fsio::safe_dir_under`（终结 CWD 快照漂移）+ `Model` 闭集补 worldsim 位点 + `When.day` 全链贯通 + 死后遗产清算/新人入场 + 故障注入矩阵 + Cassette 录制回放。

---

## 五、架构图漂移核对表（[worldsim_architecture_map.html](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/worldsim_architecture_map.html) vs `7a8a59c` 实盘真值）

> [!WARNING]
> **架构图多处数字与描述仍停留在 Round 2/3 之前**，建议在进入下一轮开发前顺手同步修正。

| 维度 | 图中当前值 | `7a8a59c` 实测真值（精确到行） | 关键漂移点 |
|---|---|---|---|
| **工作区总量** | `89 文件 · 33.8k 行` | **`84` 源码文件 · `35,773` 行**（`94` 顶层集成测试文件） | Round 3 删 4 孤岛文件少 5 个；Round 2 修复净增行 |
| **测试总数 & commit** | 混用 `783`/`794`、`7a8a59c`/`e4dc468` | **`7a8a59c` · `783 passed; 0 failed; 2 ignored`** | 图内 Tab 1/2/3 多处自相矛盾 |
| **`crates/kernel`** | `30 文件 · 10,385L` | **`30 文件 · 11,228L · 45 tests`**（`tuning.rs` 已精简 `279→90 / 397L`） | 未标 `events_by_eids`、`append_lock` 与 `Space` 只读边界 |
| **`crates/world`** | `18 文件 · 9,740L · 22 tests`（`world.rs 1,434L`, `engine.rs 831L`） | **`18 文件 · 11,212L · 21 tests`**（`world.rs 2,282L`, `engine.rs 987L`, `turn.rs 538L`, `mod.rs 65L`） | `world.rs` 漂移 `+848L`；`debt`/`whispers`/`climate`/`consistency` 过度乐观标为闭环 |
| **`crates/mind`** | **`25 文件 · 7,127L`（含 `director` 与 4 个已删 `primitives` 孤岛）** | **`20 文件 · 5,545L · 8 tests`**（`primitives` 仅 `3 文件 / 330L`；`sim` `6 文件 / 1,624L` 无 `director.rs`；已删 `sha2`） | **最显著漂移**；`mind_sim` 误标绿色闭环 |
| **`crates/llm`** | `7 文件 · 4,205L · 15 tests` | **`7 文件 · 4,640L · 14 tests`** | 未标 Round 2 增量复读熔断/32MiB/429/`strip_think` |
| **`crates/app`** | `8 文件 · 2,274L · 7 tests`（`main 464L`, `wiring 724L`） | **`8 文件 · 3,085L · 6 tests`**（`main 763L`, `wiring 918L`, `cli+config 462L`, `roundlock 310L`, `planner 248L`, `pipeline 367L`） | `wiring 13/13` 与 `15/15` 自相矛盾；待办清单仍写“仅需 4 件校准” |
| **`crates/support`** | `1 文件 · 60L` | **`1 文件 · 63L · 0 tests`** | 微调 |
