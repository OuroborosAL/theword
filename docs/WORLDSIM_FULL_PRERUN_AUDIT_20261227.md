# Worldsim 全栈实跑前 4 路总审查报告（2026-12-27）

- **目标仓库**：`OuroborosAL/theword.git`（基线 `main @ 1a4cb4e` → Round 2 **`e515f90`** → Round 3 瘦身与收口已推送 **`main @ 7a8a59c`**，隔离克隆 [theword_check](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/scratch/theword_check)）
- **审查范围**：6 个 crate 全量源码（**100% 生产代码通读**）+ 根配置 + `cargo clippy -- -W clippy::all` + `cargo fmt --check`
- **4 路持久化 `self` 子代理**：
  - **Kernel Auditor**（`kernel` + `support`）：31 源码文件 / 11,502 行 + `support` 80 行
  - **World Auditor**（`world::{mech, asm}`）：18 源码文件 / 10,773 行
  - **Mind & LLM Auditor**（`mind` + `llm`）：28 源码文件 / 10,720 行
  - **App Trunk Auditor**（`app` + 根配置）：8 源码 + bench + 7 测试文件

---

## 一、全局判决（Verdict）

> [!TIP]
> **GO（离线全绿 + 死代码瘦身完成，可随时接入真实 LLM/GPU 压测窗口）**：Round 2 已并行闭环 **全部 11 项独立 P0 致命缺陷**与 P1/P2/clippy/fmt（`e515f90`），Round 3 进一步完成 **`-2,173` / `+51`（净 `-2,122` 行）死常量与孤岛模块裁剪** + 零 IO 内存索引切换 + `W-21` 标签修复，并已推送 **`OuroborosAL/theword.git` `main @ 7a8a59c`**。
>
> **统一验证真值（`7a8a59c`）**：
> - `cargo fmt --all -- --check`：**EXIT 0（零差异）**
> - `cargo clippy --workspace --all-targets -- -W clippy::all`：**EXIT 0（0 errors, 0 warnings）**
> - 全仓测试（`cargo test --workspace --no-fail-fast`）：**`783 passed; 0 failed; 2 ignored`**（较 Round 2 `814` 减少的 `31` 项为随已删死模块一并裁除的孤岛单测）
>   - `kernel`：`335 passed`（含 3 doc-tests）, `0 failed`, `0 ignored`
>   - `world`：`161 passed`（含 4 doc-tests）, `0 failed`, `0 ignored`
>   - `mind`：`93 passed`, `0 failed`, `0 ignored`
>   - `llm`：`152 passed`, `0 failed`, `1 ignored`
>   - `app`：`42 passed`, `0 failed`, `1 ignored`（其中 `wiring` 15/15 全绿）
>   - `support`：`0 tests`（仅 dev-only 辅助 crate）
>
> *(注：统一验证中发现的唯一断言不一致 `app/tests/wiring.rs:749` `settle_notes.contains("mem=1")` 源于 `W-18` 移除 `engine::perceive` 每回合重复全量扫流 `events.jsonl`；已更新该测试直接验证 `s2.settle_notes.starts_with("settle hours=")` 与 `world.recall_agent_memory("乙", 5)`，既保性能又保私有记忆闭环断言。)*

*(下方保留 Round 1 基线检出统计以便溯源：)*

| 严重级 | Kernel (`K`) | World (`W`) | Mind & LLM (`M`/`L`) | App Trunk (`A`) | 合计（去重前） |
|---|---:|---:|---:|---:|---:|
| **P0（必挂/丢数据）** | 2 | 4 | 3 | 4 *(含 A-01≡M-01)* | **12 条（11 独立项）** |
| **P1（高危逻辑/契约/压测）** | 11 | 9 | 8 | 8 | **36** |
| **P2（性能/重复/静默/硬编码）** | 9 | 12 | 12 | 11 | **44** |
| **P3（死代码/孤岛/过期文档）** | 4 | 3 | 3 | 6 | **16** |

> 附：基线 `cargo clippy --workspace --all-targets -- -W clippy::all` 检出 **15 条警告**；`cargo fmt --all -- --check` 检出 `app/src/{lib,pipeline,planner,wiring}.rs` 格式差异。

---

## 二、11 项 P0 实跑致命缺陷（必须先修）

| # | ID | 位置 | 缺陷实证 | 修复动作 |
|---|---|---|---|---|
| 1 | **M-01 / A-01** | `mind/src/sim/worldmodel.rs:397,542-555` → `app/src/pipeline.rs:289` | `adapt_baseline` 同步用 `Waker::noop()` 忙等 `MAX_POLLS=1024` 轮 `port.ask()`，真实 HTTP 请求必返回 `Pending → None`，**每次实跑静默退回 `NEUTRAL`**。 | 改为 `pub async fn adapt_baseline`，`derive_world_baseline` 与 `finalize_worldsim_artifacts` 全链路 `.await`。 |
| 2 | **L-01** | `llm/src/jsonsafe.rs:398-441` & `transport.rs:1250` | `strip_think` 与 `rep::Guard` 未进 `jsonsafe`/`read_sse`：`<think>...</think>{...}` 会破坏解析并误截取思考段内 `{`；复读死循环会烧满上下文/90s 超时。 | `jsonsafe` 解析前先 `strip_think`；`read_sse` 内增量运行 `rep::Guard` 早停。 |
| 3 | **L-02** | `llm/src/transport.rs:351-394` | `Throttle::acquire` 持有异步 `MutexGuard` 跨 `sleep().await`，且睡前就推进 `next_request_at`，取消会永久右移速率窗口。 | 锁内仅算 `wait` 与预约，释放锁后 `sleep`，加 drop guard 回滚取消。 |
| 4 | **A-02** | `app/src/main.rs:144` & `roundlock.rs:21` | `.world-lease` TTL 仅 60s，`renew_round_lock` **全仓零调用**，长跑必失锁被抢占。 | 后台按 `TTL/3` 周期续约 + 每回合续约，失锁立即触发 `cancel_handle()` 中止。 |
| 5 | **A-03** | `app/src/wiring.rs:743` & `pipeline.rs:56-61` | **双重 `anxiety` 错配**：`agents.rs` 写 `f64`，`wiring.rs` 按 `as_str()` 读恒 `None`；`pipeline.rs` 匹配 `"high"/"medium"`，真实枚举是 `"无"/"现实"/"神经症"/"道德"`，心智评估恒卡 `0.2`。 | `build_agent_rows` 按比例把 `f64` 映射为 `Anxiety` 枚举；`project_agent_eval` 穷尽匹配真实变体。 |
| 6 | **A-04** | `app/src/wiring.rs:150,263` & `planner.rs:116` | `Reply::text()` 保留原始含 ```` ```json ```` 围栏文本，`Asker::ask` 与 `planner` 均未调 `strip_fence`，真实 LLM 返回围栏 JSON 必回退并污染 `judge_cache.jsonl`。 | `sanitize_reply_text` 增调 `strip_fence`（优先 `reply.obj()`），`parse_proposal` 兜底剥离围栏。 |
| 7 | **W-01** | `world/src/mech/economy.rs:267-311` | `replay_from_ledger_texts` **忽略 `mode`**，一律按 `src:-1, dst:+1` 回放；`Borrow` 变成免费发钱且无负债，`RepayLoan` 变成**加债**。 | 抽共享 `tx_signs(mode, src_acct, dst_acct)` 供 `transact` 与回放复用，失败显式记账。 |
| 8 | **W-02** | `world/src/mech/economy.rs:267-311` | `replay_from_ledger_texts` 清空余额但**从未重建 `self.keys` 幂等集**，续跑后同回合交易可被重复入账。 | 回放改收 `&[Event]`（含 `when.turn`）完整重建 `self.keys`。 |
| 9 | **W-03** | `world/src/asm/world.rs:1373` & `audit.rs:265` | `check_conservation(0, hi)` 是半开区间 `(0, hi]`，**开局资产与第 1 回合结算（`turn == 0`）全部被跳过**！ | 增闭区间对账入口覆盖 `turn == 0`，且失败时在 `main.rs` 显式报错（strict 下非 0 退出）。 |
| 10 | **W-04** | `world/src/mech/economy.rs:581-598` | `transact` **先写 `events.jsonl` 再算 `apply(src/dst)`**，若 `dst` 溢出或写镜像失败会造成不可逆半提交。 | `write_ledger` 前先做双侧 `checked_add` 纯预检。 |
| 11 | **K-01 & K-02** | `kernel/src/store/atomlog.rs:746-795,270-280` | `K-01`：`restore_archive` 删分片却**不重写主文件、不更新水位线、不校验边**（重启必丢数据）；`K-02`：`Stream::append_inner` 非原子读-写-加 `aid` 竞态（并发必出重复 `aid` 毁流）。 | `K-01` 先校验合并重写并更新水位再删分片；`K-02` 整段加 `Mutex` 与 `checked_add(1)`。 |

---

## 三、关键 P1 高危缺陷摘要（Round 2 同步修复）

- **Kernel (`K-03..K-13`)**：`checkpoint::save` 硬编码 `(0,0)` 指纹；`atomlog::scan_lenient` 未验 `aid` 单调且将空行判坏；`atomlog::iter` 遇错不终止；`atoms.txn` 缺 `sync_data`；`daylight::wrap_hour` 微小负数变 `24.0`；`clock::static_key` 存在 `Box::leak`；`space::Kind::deserialize` 拒收 `Corpse (3)`；`Snapshot::validate` 漏校 `entries`；`Layer` 反序列化漏校尺寸；`eventlog::rebuild` 拒收尾随空行。
- **World (`W-05..W-13`)**：`location` vs `cell` 空间键错配（`steal` 与 `consistency` 事实校验永久失效）；`rel/{actor}/{other}/trust` vs `relation/{src}/{dst}` 键错配且**信任方向写反**；`climate_override` 返回值被丢弃；`resume` 后 `world.cost` 归零导致 `cost.jsonl` 持续输出 0；`T4.3/T4.4` 提交后失败状态机错乱且 `Aborted` 丢 `rec.eids`；`event_queue` 未进检查点；`default_sight_params` 与 `tuning.rs` 矛盾（`8` vs `60`、`u16::MAX` vs `225`）；`recall_agent_memory` 误把亲历记忆挤出；`tick_needs` 低阈回钳使自然枯竭死亡不可达（需核对单测契约）。
- **Mind & LLM (`M-02`, `L-03..L-08`)**：`temporal.rs:257` 含**裸 NUL 字节 `0x00`**（文件被视作二进制）；`read_body`/`read_sse` 零字节上限（`BodyTooLarge` 0 生产者）；`read_sse` 每次空 delta 重置排队超时且无总截止；HTTP `429` 未映射重试；`Budget::Decon` / `decon_budget` 残留多发 3 次 `/v1/tokenize/*` RPC 并 `eprintln!`；`read_sse` 每 chunk 最多重复 JSON 解析 6 次；`jsonsafe` 抢救路径跳 `schema_expects_object`。
- **App Trunk (`A-05..A-12`)**：`deterministic_fallback` 匹配 `"寻"` 而**全部 4 个 `Aim` 都以 `"寻求"` 开头**（fallback 每回合盲跑烧 6h）；`health_rx` 从未读取；`prior_evals` 在多回合 `chain` 中永不刷新；`move_agent` + `advance(travel_h)` 在 `run_round` 前执行无回滚；`perf_probe.rs` 缺 `agents` 配置段且未排序算 p95；`main.rs` 静默丢弃 `ledger`；`roundlock` 过期锁接管存在 TOCTOU；`Command::Resume` 缺 `--config-dir` 与 `--turns`。

---

## 四、重要跨仓/孤岛与死代码盘点（诚实边界）

1. **误用常量（Cross-Crate Note #1）**：`app/src/wiring.rs:696` 用 `LEDGER_TAIL_CAP (5000)` 作为 `atomlog::Log::open` 内存上限（应为 `MAX_ATOMS_IN_MEMORY = 200_000`）。
2. **`kernel::schema::tuning.rs` 死常量**：**279 个中 176 个全仓零调用**（原 `FACE_BEVY_*` / `NOVEL_*` / `DECON_*` / `NARRATIVE_*` 残留）。
3. **`mind::primitives` 大面积孤岛**：`baseline`、`caps`、`textnorm`、`textsets` 为全零外部调用孤岛；`models.rs` 仅 `Psyche` 被引用；`temporal.rs` 仅 `narrative_time` 被 `worldmodel` 调用。
4. **`mind::persona` 待实跑挂环**：`personality_evolution`、`psyche_conf`、`persona_templates` 已被 `app::pipeline` 封装但未在 `main.rs` 主循环调用（等待实跑窗口验证后挂入）。
5. **待用户决策（本轮暂不盲删）**：是否同步裁除 `mind::primitives` 的 4 个零调用孤岛模块及 `tuning.rs` 的 176 个死常量？本轮 Round 2 优先修完所有 **P0/P1 + 安全 P2/Clippy/Fmt 缺陷**，保留上述库面 API 避免误删外部契约；如需进一步极致瘦身可在 Round 3 一键裁除。

---

## 五、Round 2 已落地修复映射表（`e515f90`，复用同一批 4 个 `self` 子代理）

| 子代理 | 已落地修复范围 | 实测结果 |
|---|---|---|
| **Kernel Auditor** | `K-01..K-10`, `K-12..K-18`, `K-20`, `K-21`（去 `as` 强转、Windows rename 重试）、`K-26` 文档修正、`support/Cargo.toml` 继承 workspace lints、`eventlog::Log::events_by_eids` 只读索引助手、`archive.rs` 重开回归断言 | `kernel` **335/335**（含 3 doc-tests），`clippy` **0 警告** |
| **World Auditor** | `W-01..W-10`, `W-12..W-17`, `W-18`（O(1) `cost_baseline` + 移除 `engine.rs` 冗余 `recall_agent_memory` 全流扫描）、`W-19`, `W-20`, `W-23`, `W-25`, `W-27` 过期注释、4 条 `clippy` 警告、新增 `crates/world/tests/audit_round2.rs`（5 项回归测试） | `world` **161/161**（含 4 doc-tests），`clippy` **0 警告** |
| **Mind & LLM Auditor** | `M-01`（`pub async fn adapt_baseline` + 剥围栏）、`M-02`（去 `temporal.rs:257` NUL 字节）、`M-04`、`L-01..L-14`, `L-16`, `L-18`, `L-20`, `L-21/L-22`（CJK `rep::Guard`、`429`、`BodyTooLarge`、取消安全测试）、全部 `clippy` 警告 | `mind` **124/124**、`llm` **152/152**（1 ignored），`clippy` **0 警告** |
| **App Trunk Auditor** | `A-01`（`async derive_world_baseline` / `finalize_worldsim_artifacts`）、`A-02..A-17`, `A-20`, `A-21`, `A-23`, `A-25..A-27`、Cross-Crate Note #1（`MAX_ATOMS_IN_MEMORY`）、3 条 `clippy` 警告、`Command::Resume` 补充 `--config-dir`/`--turns`、`round2_regression_guards` 及 `wiring.rs:749` `W-18` 断言对齐 | `app` **42/42**（1 ignored，`wiring` 15/15），`clippy` **0 警告** |

## 六、Round 3 已落地瘦身与收口（`7a8a59c`，14 文件 `+51 / -2173`）

| 子代理 | 已落地动作 | 精简/实测结果 |
|---|---|---|
| **Kernel Auditor** | 全仓 grep 核验后删除 `crates/kernel/src/schema/tuning.rs` 189 个零引用死常量（含空分组注释）；保留 `CONTROL_*` assert 与 `consts.rs::WHEN_KEYS` | `tuning.rs`: `1,051L → 397L`（`-654L`），`279 → 90` 常量；`kernel` **335/335**，`clippy` **0 警告** |
| **Mind Auditor** | 全仓 grep 核验后删除 `primitives/{baseline,caps,textnorm,textsets}.rs` 4 个孤岛模块、`models.rs` 14 个死类型、`temporal.rs` 死函数及不再需要的 `sha2` 依赖（`Cargo.toml` + `Cargo.lock`）；完整保留 `mind::persona` | `primitives/`: `1,792L → 330L`（净删 `-1,462L`，连同测试/文档/依赖共 `-1,482L`）；`mind` **93/93**，`clippy` **0 警告** |
| **World Auditor** | `propagate_rumor` 与 `recall_agent_memory` 切至零 IO 内存索引 `eventlog::Log::events_by_eids`；修正 `W-21`（`record_degrade` 标签 `Model::JudgeAgency → Model::WorldlayersPatch`）并补回归断言；核实登记 `W-24`/`W-11` 契约 | `world` **161/161**（`audit_round2` 5/5），`clippy` **0 警告** |

## 七、诚实边界（待实跑窗口或规格拍板）

- **待实跑窗口校准后挂环**：`mind::persona::{personality_evolution, psyche_conf, persona_templates}` 已完整保留并封装于 `app::pipeline`，待真实 LLM 输出校准后接入 `main.rs` 主循环。
- **契约约束保留（不盲改）**：
  - `W-24`：`kernel::schema::fsio::safe_dir` 强制要求 CWD 相对路径，因此 `world::asm::world::snapshot_dir` 维持相对布局（已补注“`chain` 与 `resume` 须在同一 CWD 执行”不变量）。
  - `W-11`：`mech::agents::tick_needs` 低侧回钳系对齐规格 `越阈即生成目标并泄压（回阈）`；自然衰亡当前依赖判定 `drive_delta` 或显式状态写入。
- **保留未拆**：`world.rs`（~2.2k 行）暂不拆分子模块，避免压测前无收益大改；`consts.rs::WHEN_KEYS` 作为公共 schema 契约常量保留。
