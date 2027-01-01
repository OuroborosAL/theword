# theword 运行代码审查结论

- 仓库：`C:\World\theword-git`
- 基线：`main` @ `4a8d67b40aab885c4796b8734e915ff45da67fa51edf01a8c8ea06a9f6fd99e3`
- 范围：Rust 运行代码。测试、门禁、bench、example 未作为审查对象。
- 过程：29 簇初审，两轮交叉复核。交叉复核只审别人的报告。
- 源码未改。工作树干净。
- 本文件只收录经过源码复核、且两轮交叉后仍站得住的结论。初审里被推翻的条目单独列出。

## 已用源码核对、建议优先处理

### 1. 新世界时钟不会启动

`World` 装配和恢复都用 `Clock::new(None, START_TURN)`（`crates/world/src/asm/world.rs:630`、`:684`）。引擎每回合调用 `advance(None)`（`crates/world/src/asm/engine.rs:331`）。`Clock::advance` 在 `hour` 为 `None` 时直接返回 `Ok(None)`，不写入小时（`crates/kernel/src/engine/clock.rs:115-117`）。

影响：默认运行里小时一直未知，依赖小时的日程、昼夜和到期事件不会按预期推进。

### 2. 默认世界观加载失败后继续运行

默认脚手架写入 `"world_chain": {}`（`crates/app/src/scaffold.rs:294`）。`worldview` 要求 `world_chain` 是字符串（`crates/world/src/mech/worldview.rs:175`）。装配处用 `.ok()` 丢掉错误（`crates/world/src/asm/world.rs:703`）。

影响：默认 `init` 之后，世界可以在没有世界观、没有气候覆盖的情况下继续跑。`validate` 也可能在这个拒绝之后仍显示成功。

### 3. 回退不会切回过去的世界状态

`rewind_to_turn` 只移动后续检查点并改写 `meta.json`（`crates/app/src/rewind.rs:164-192`）。它不截断 `events.jsonl`、原子流、`state.json` 或 `cost.jsonl`。

影响：回退后恢复，会把旧检查点的时钟叠到更新的事件和状态上。`inspect` / `export` 仍可能看到回退点之后的日志。

### 4. 半开熔断在非熔断错误后会卡住

半开探测开始时设置 `probe_in_flight`（`crates/llm/src/transport/circuit.rs:139`、`:164`）。生成调用若返回不会触发熔断的错误，只把 guard 卸掉，不清理该标志（`crates/llm/src/transport/mod.rs:975-979`）。`Drop` 在 `armed == false` 时直接返回（`circuit.rs:70-78`）。之后 `check` 看到半开且探测仍在进行，会一直返回 503（`circuit.rs:156-162`）。

影响：一次 4xx、重复输出中止或响应过大之后，后续生成可能一直在本地失败，直到进程重启。

### 5. 规划器接受全部经济模式，交易对象不限于同格角色

规划器只用 `Mode::try_from` 检查模式是否属于闭集，并用 `other_agents` 检查目标（`crates/app/src/planner.rs:315-318`）。`other_agents` 是全部其他存活角色，不是同格角色（`crates/world/src/asm/world_brief.rs:15-16`、`:46-47`）。裁决通过后，运行循环把该模式交给 `apply_trade`（`crates/app/src/runner.rs:670-674`）。`work` / `import` 等模式在账本里记为产出（`crates/world/src/mech/economy.rs:1163`）。

影响：模型可以提议增发或销毁类交易，也可以把远处角色当作交易对象。守恒检查不会因此失败，因为产出会同时记入等式两边（`crates/world/src/mech/audit.rs:364-368`）。初审里“增发会打破守恒”的说法不成立。

### 6. 人格演化在默认装配后不会启动

`build_agent` 写入存活、焦虑、攻击、需求和一致性规则，但不写 `agent/{name}/persona`（`crates/world/src/mech/agents.rs:97-131`）。`maybe_evolve_persona` 在读不到该键时直接返回（`crates/app/src/runner.rs:504-506`）。生产路径里 `set_agent_persona` 只在演化成功后调用（`runner.rs:529`）。

影响：`--evolve-persona` 在默认装配世界上不会真正演化人格。

### 7. 启动顺序和就绪判断

在线启动先拉起推理进程并等待 `/health`，然后才取 `.world-lease`（`crates/app/src/main.rs:151-180`）。`await_ready` 只判断 `health()` 是否成功（`crates/app/src/wiring.rs:770-771`）。`Health.loaded` 默认可以是 `false`（`crates/llm/src/transport/mod.rs:350-353`），就绪等待没有检查它。

影响：并发启动时，没拿到租约的进程可能先拉起或影响推理服务。模型尚未装入时，启动仍可能继续。

### 8. 生成超时被抬到至少 600 秒

规划请求把 `timeout` 设为 `None`（`crates/app/src/planner.rs:114`）。未显式给超时时，实际预算是 `timeout_s` 与 `TIMEOUT_FLOOR_S` 的较大值（`crates/llm/src/jsonsafe.rs:887-891`），下限是 600 秒（`crates/kernel/src/schema/tuning.rs:122`）。

影响：配置里的 `timeout_s = 30` 管不住生成调用。

### 9. 截断 JSON 可能把嵌套对象当成完整回复

根值未闭合时，`salvage_truncated_json` 从后往前取最后一个已闭合的嵌套值（`crates/llm/src/parse.rs:134-139`）。`jsonsafe` 把抢救结果当作成功解析，不再重试（`crates/llm/src/jsonsafe.rs:413-442`）。

影响：截断回复里的内层对象可能被当成根回复。若它碰巧符合当前 schema，调用方会把它当成有效结果。

## 交叉复核后应降级或改写的结论

- **失败回复被当成成功并写入缓存：不成立。** `Client` 在 `State::Failed` 时返回错误（`crates/llm/src/client.rs:591-592`、`:632-633`）。`Asker` 只在 `Port::chat_json` 返回 `Ok` 时调用 `record_ok`（`crates/app/src/wiring.rs:161-191`）。多份初审和交叉报告重复了这条，最终结论以源码为准。
- **规划器增发会打破守恒：不成立。** 权限漏洞成立，守恒等式仍平衡。
- **借贷符号导致默认运行守恒误判：问题真实，但默认规划路径到不了银行账户。** 不宜维持 P1。
- **默认只有一次投票时，“同回合复用缓存”被夸大。** 更实际的影响是后续回合复用。
- **新世界小时未设置时，“导出漏掉实时小时”不准确。** 导出冻结的是回合；小时本身仍是未知。
- **线上生成流的超时点不是 `sse.rs` 的普通字节读取。** 首字前是排队预算，首字后是流空闲。
- **规划器解析不会拒绝未知字段。** 只有裁决解析会。
- **恢复选择检查点按代数和回合，不是按文件名取最大。**

## 仍值得修、但影响面小于上面各项

- 失败回合的回滚主要恢复移动和时钟，结算、死亡和反应写入可能留下。
- BDI 把失败裁决当成进展，把部分成功的非移动行动当成停滞；计划缺少完成边。
- 行动者不会把自己的事件写入 `seen_eids`。
- 失败裁决仍可能抬高声望和信任。
- 天气沙尘更新没有进入 `Space`，视野仍按沙尘为 0 计算。
- 缺失环境光时按白天处理。
- `judge.steps` 接受空、残缺、重复或乱序列表。
- 默认消耗和维持费经过数量换算后可能变成 0。
- `inspect` 按 JSON 读取管道分隔的降级日志；事件文件读失败时仍可能返回空时间线。
- `check-run-dir` 对缺失路径返回成功。
- 缓存键未覆盖 `seed`、`reasoning_effort` 等会影响回复的字段。
- HTTP 502 会触发熔断，但上层把它当成可软失败。
- `get` / `post` 的发送和读体各自使用完整预算，健康检查和卸载的实际等待可以接近标称值的两倍。

## 审查过程中的限制

- 内核初审代理使用的旧模型后来不可用，无法原样恢复。内核报告由世界模拟轮次一并复核。
- Clippy 辅助分析仍在下载依赖，没有形成可用结果。本结论依据源码，不依据 Clippy。
- 没有运行测试，也没有启动完整模拟。结论来自运行路径上的源码阅读。

## 报告位置

- 初审：`C:\World\theword-review\initial\`
- 第一轮交叉复核：`C:\World\theword-review\cross\`
- 第二轮交叉复核：`C:\World\theword-review\cross2\`
