# `theword` 世界模拟项目全量架构梳理与瘦身诊断报告（2026-12-23）

> **只读审计报告**。勘测对象：`C:\Users\12257\Documents\catalog-precision-001-handoff-20261011\story_skeleton_v4\rewrite`（除 `decon_next` 内部实现外其余 16 个 crate）。本次审计**未修改仓库内任何文件**，`decon_next/`、`flint_engine/`、`models/`、`_work/` 均原样保留。

---

## 一、核心结论（一句话 verdict）

**这个项目不是“缺大量模块用不了”，恰恰相反——它是典型的“规格驱动写出来了一整片代码群岛，但主入口 `app` 只接了其中极细的一根主脊柱”：**

- **11 个核心业务/底座 crate（不含 `decon_next`/`app`/`face_bevy`/`colt-cndsl`/`tools`/`support`）共 `130` 个子模块、`49,864` 行源码；从唯一生产入口 `app` 出发实际可达的只有 `51/130` 个模块、`27,509` 行（`55.2%`），其余 `79` 个模块、`22,355` 行（`44.8%`）在 `theword` 生产链中完全没接线**（其中一部分被 `decon_next` 复用，详见第四节）。
- **真正“跑不通 / 假跑”的问题集中在 5 处胶水断口与配置漂移**，而不是缺业务算法（详见第五节 A）。
- **门禁现状**：
  - `tools check-dependency-direction`：**PASS（EXIT 0）**
  - `tools check-adapter-readonly`：**PASS（EXIT 0）**
  - `cargo check --workspace --exclude decon_next --lib --bins`：**PASS（EXIT 0）**（但带 19 条 `*_MAX_NEW` 未使用导入警告 + 1 条 `max_new_for` 死代码警告 + 1 条 `face_bevy` 未使用依赖 `kernel_engine` 警告）
  - `cargo check --workspace --exclude decon_next --all-targets`：**FAIL（EXIT 101）**——**5 个测试文件编译失败**（均为 `max_new` 字段删除后遗留）。

---

## 二、真实运行架构图（现状 X 光）

下图严格按 `app/src/{main,wiring,config,cli,roundlock}.rs` 的真实调用边绘制：**实线为 `app` 生产链真实可达，虚线为未接线/断口/仅外部或测试引用**。

```mermaid
flowchart LR
    subgraph CLI["L7 入口: app (1,516L)"]
        A_MAIN["main.rs (chain / resume / decon / check-run-dir)"]
        A_WIRE["wiring.rs (Asker / Gate / build_world / spawn_inference)"]
        A_CFG["config.rs (读 7 份配置 + 3 个 env)"]
    end

    subgraph LIVE_WORLD["世界模拟主脊柱 (基本接通: 86%-100%)"]
        W_ASM["world_asm (3/3, 100%)"]
        W_MECH["world_mech (10/12, 94.2%)"]
        K_ENG["kernel_engine (6/8, 97.9%)"]
        K_STR["kernel_store (6/8, 85.9%)"]
    end

    subgraph BASE["共享底座"]
        K_SCH["kernel_schema (11/13, 98.9%)"]
        LLM["llm_client (5/7, 91.3%)"]
    end

    subgraph LIVE_NARR["叙事与成文 (仅极细一根线接通!)"]
        NS_LIVE["narrative_sim (4/17, 28.7%): chapters / director / knowledge / narrator"]
        NC_LIVE["narrative_core (3/18, 26.9%): adapter_worldsim / config / degrade"]
        NP_LIVE["narrative_primitives (1/11, 17.3%): models"]
        NV_LIVE["novel (2/21, 7.7%): polish + error"]
    end

    subgraph DEAD_OR_UNWIRED["未接线群岛 (theword 生产链 0% 到达)"]
        PACK_EXP["kernel_store::pack_export (225L, 断口!)"]
        BRIDGE["kernel_store::bridge (329L, 零调用)"]
        W_CACHE["world_mech::llmcache (354L, 仅测试)"]
        NA["narrative_agent (0/12, 3,752L, 0%)"]
        NS_DEAD["narrative_sim 其余 13 模块 (4,538L)"]
        NC_DEAD["narrative_core 其余 15 模块 (2,915L)"]
        NV_DEAD["novel 其余 19 模块 (7,127L)"]
        COLT["colt-cndsl (1,470L, 零引用孤岛)"]
        BEVY["face_bevy (1,818L, 纯 ECS 无渲染!)"]
    end

    subgraph DECON["解构线 (只读边界)"]
        DX["decon_next (27 files, 38.8kL)"]
    end

    A_MAIN --> A_WIRE
    A_MAIN --> A_CFG
    A_WIRE --> W_ASM --> W_MECH
    W_ASM --> K_ENG
    W_ASM --> K_STR
    W_MECH --> K_SCH
    W_MECH --> K_ENG
    W_MECH --> K_STR
    A_WIRE --> LLM --> K_SCH
    A_MAIN --> NS_LIVE
    A_MAIN --> NC_LIVE
    A_WIRE --> NV_LIVE
    NS_LIVE --> NC_LIVE --> NP_LIVE
    NV_LIVE --> NS_LIVE

    W_ASM -. "缺少调用! 导致 material_pack.json 永不生成" .-> PACK_EXP
    A_MAIN -. "总是不存在 -> 静默降级 mechanical_chapter" .-> NC_LIVE
    A_MAIN --> DX
    DX -. "复用部分 shared crate" .-> LLM
    DX -. "复用 quote_attr/temporal/textnorm 等" .-> NP_LIVE
```

---

## 三、全仓 16 个非 `decon_next` Crate 可达性与健康矩阵

> 数据来源：本地脚本实盘扫描 `rewrite/crates/*/src`（不含 `lib.rs`/`main.rs` 本身，排除 `novel::error` 仅因包装错误类型带来的虚假引用）。

| Crate | 分层 | 子模块 | `app` 可达模块 | 可达行数 / 总业务行数 | 可达率 | `decon_next` 是否复用 | 诊断结论 |
|---|---|---:|---:|---:|---:|---|---|
| `world_asm` | L4 世界装配 | 3 | 3/3 | 2,494 / 2,494 | **100.0%** | 否 | 健康，唯一缺少调用 `export_pack` |
| `kernel_schema` | L1 契约 | 13 | 11/13 | 5,317 / 5,378 | **98.9%** | 是（高频） | 健康；含 `schema_af` 空壳、`tuning.rs` 17 个废 `*_MAX_NEW`、2 个坏测试 |
| `kernel_engine` | L2 确定性核心 | 8 | 6/8 | 2,103 / 2,149 | **97.9%** | 否 | 健康；仅 `face`(5L)/`timeenv`(41L) 未用 |
| `world_mech` | L3 世界机制 | 12 | 10/12 | 6,269 / 6,658 | **94.2%** | 否 | 基本健康；`llmcache`/`degrade` 未接，`agents.rs` 占位逻辑偏重 |
| `llm_client` | L1 推理客户端 | 7 | 5/7 | 3,910 / 4,281 | **91.3%** | 是（高频） | 健康；`budget` 归 `decon_next` 用，`rep` 仅被未接线 `narrative_core::llm` 用 |
| `kernel_store` | L3 对象存储 | 8 | 6/8 | 3,380 / 3,934 | **85.9%** | 否 | **严重断口**：`pack_export` 未接线；`bridge` 零调用；`fsio` 为薄壳 |
| `narrative_sim` | L5 叙事仿真 | 17 | 4/17 | 1,827 / 6,365 | **28.7%** | 否 | **大面积未接线**：13 个模块（4,538L）悬空；`narrator.rs` 留死函数 |
| `narrative_core` | L5 叙事底座 | 18 | 3/18 | 1,071 / 3,986 | **26.9%** | 仅 `adapter_worldsim`/`triggers` | **大面积未接线 + 薄壳泛滥**；15 个模块悬空 |
| `narrative_primitives` | L5 叙事原语 | 11 | 1/11 | 544 / 3,146 | **17.3%** | 是（7/11 模块） | **归属错位**：本质主要是 `decon_next` 工具库，不是 `theword` 必需 |
| `novel` | L6 小说构造 | 21 | 2/21 | 594 / 7,721 | **7.7%** | 否 | **最严重积压**：19 个业务模块（7,127L）完全未接，`app` 只调 `polish::polish` |
| `narrative_agent` | L5 角色智能体 | 12 | **0/12** | **0 / 3,752** | **0.0%** | 否 | **整 crate 完全未接线**（只被悬空的 `narrative_sim::psychodynamics` 引了 `combat`） |
| `app` | L7 组合根 | 6 文件 | 入口 | 1,516L | — | 调用方 | 胶水问题集中（见第五节 A） |
| `face_bevy` | L7 画面层 | 24 文件 | 独立 bin | 1,818L | — | 否 | **不可视化**：只开了 `bevy_camera`+`keyboard`，无渲染器/UI/窗口 |
| `colt-cndsl` | 独立工具 | 2 文件 | 无 | 1,470L | — | 否 | **完全孤立**：全仓零引用（除自身测试），可直接归档 |
| `tools` | 门禁 | 5 文件 | 独立 bin | 5,601L | — | 否 | 活跃且通过，注意同步规则 |
| `support` | 测试断言 | 1 文件 | dev-dep | 60L | — | — | 健康 |

**合计（11 个核心 crate）：`51 / 130` 模块可达，`27,509 / 49,864` 行可达（`55.2%`）。**

---

## 四、特别提醒：不要误删被 `decon_next` 复用的模块

在清理 5 个共享底座 crate 时，已实测 `decon_next/src` 引用了以下项（**绝不能当死代码删掉**）：

- `llm_client`：`budget`, `Client`, `grammar`, `jsonsafe`
- `narrative_primitives`：`baseline`, `guard`, `models`, `quote_attr`, `runtime_utils`, `temporal`, `textnorm`（`batchwin` / `caps` / `ontology` / `textsets` **未被 `decon_next` 使用**）
- `narrative_core`：`adapter_worldsim`, `triggers`
- `kernel_schema`：`chat_json`, `consts`, `Error`, `fsio`, `material_pack`, `model`, `port`, `tuning`, `value`, `wire_closed_set`

---

## 五、五大病灶清单（带精确文件证据）

### A. 现在“用不了 / 编译失败 / 假跑”的问题（最高优先级）

1. **5 个测试目标直接编译失败**（`max_new` 字段从 `Request` 与 `Parts` 删掉后测试未同步，与交接单一致但波及面比交接单更广）：
   - `crates/kernel_schema/tests/cache_key.rs`（4 处错误）
   - `crates/kernel_schema/tests/port.rs`（2 处错误）
   - `crates/novel/tests/chapter_gate.rs:677`（1 处错误）
   - `crates/novel/tests/progress.rs:103`（1 处错误）
   - `crates/app/tests/wiring.rs:277`（1 处错误）
   - *补充*：`crates/narrative_core/tests/llm.rs:261` 仅剩 `unused_mut` 警告（未编译失败）。
2. **`app chain` 永远产出不了 `material_pack.json`，成文阶段必然静默降级为机械模板**：
   - 唯一生产者 `kernel_store::pack_export::export_pack` 在整个生产代码中**零调用**（只有 `tests/` 调用）。
   - [main.rs](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/app/src/main.rs#L35) 检查 `run_dir/material_pack.json` 是否存在：新跑 `app chain` 时文件一定不存在 → 必然落入 `Kind::NarratorChannelAbsent` → `mechanical_chapter(window)` 机械拼字。
   - 更糟的是：[adapter_worldsim.rs](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/narrative_core/src/adapter_worldsim.rs#L17-L23) 明确注释了 `material_pack.json` 顶层没有 `setting`/`tension`/`economy`/`known_places` 等 8 个键，只能靠 `world_state.entries` 里硬编码的“待总纲补齐”键名拼装。
3. **默认配置完全过期，无法直接对接当前 `flint_engine` + `Muse-Glimmer-1.5-30B-EXL3`**：
   - [strata.toml](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/configs/strata.toml) 与 [inference.toml](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/configs/inference.toml) 仍写死旧模型名 `flint-nvfp4`，且要求环境变量 `FLINT_API_KEY`；
   - `llm_client` 新增的 `with_reasoning_effort` 在 `app::wiring::llm_ask_port` 与 `app::main::decon_book` **均未调用**，默认发出 `"none"`（而 Muse-Glimmer 需要 `"low"`）。
4. **`app::config::load` 无条件强要求 `DECON_CORPUS_ROOT` 环境变量**：
   - [config.rs](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/app/src/config.rs#L321) 哪怕用户只跑 `app chain` 或 `app resume`，只要没设 `DECON_CORPUS_ROOT`，配置装载直接报 `Missing` 退出码 `2`。
5. **`face_bevy` 不是可用的图形画面程序**：
   - [Cargo.toml](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/face_bevy/Cargo.toml#L45) 仅启用了 `bevy_camera` + `keyboard`，**没开 `bevy_render` / `bevy_winit` / `bevy_ui` / `bevy_text`**；[main.rs](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/face_bevy/src/main.rs#L103) 只装了 `MinimalPlugins`，属于**无头纯 ECS 逻辑壳**。而且 `kernel_engine` 在它 manifest 中是完全未使用的多余依赖。
   - 同时它与 `kernel_store::bridge` **完全没对接**：`bridge.rs` 写了双原子帧桥接，`face_bevy` 却自己用 `--frames` 另读文件。

### B. 大面积“没接线”的模块（核心“屎山感”来源）

1. **`narrative_agent`（12 个模块 / 3,752 行，0% 接入）**：`combat`, `combat_mc`, `combat_plan`, `construction`, `mini_goap`, `narrative_control`, `persona`, `persona_templates`, `personality_evolution`, `psyche_conf`, `rules`, `tension_shape`——全部未接入 `app`。
2. **`novel`（19 个业务模块 / 7,127 行，92.3% 未接入）**：只有 `polish::polish` 接进 `app::wiring`。`template_outline`(747L)、`foreshadow`(505L)、`dossier`(507L)、`chapter_gate`(497L)、`plot_chain`(465L)、`arc_rehearsal`(460L)、`worldlayers`(385L)、`stylechain`(378L)、`prose_signals`(369L)、`writers_room`(364L)、`template_runtime`(350L)、`drift`(322L)、`revision`(301L)、`review`(278L)、`chapter_cast`(275L)、`constory`(254L)、`reconcile`(217L)、`progress`(170L)、`acceptance`(56L) **全部只在测试或彼此内部引用**。
3. **`narrative_sim`（13 个模块 / 4,538 行，71.3% 未接入）**：`memscore`(734L)、`story_memory`(731L)、`worldmodel`(555L)、`planning`(335L)、`draftkit`(326L)、`drives`(322L)、`retrieval`(305L)、`graphops`(293L)、`intents`(234L)、`dialogue`(195L)、`lacan`(169L)、`psychodynamics`(169L)、`agent_state`(154L) 全部悬空。
4. **`narrative_core`（15 个模块 / 2,915 行，73.1% 未接入）**：`triggers`(782L, 仅被外部提及)、`tasks::*`(1,044L)、`cognition::*`(480L)、`llm`(211L)、`stagereport`(176L)、`minigen_example`(95L)、`jsonio`(91L)、`guard`(28L)、`quote_attr`(8L) 在 `theword` 生产链中均不可达。
5. **`kernel_store::bridge`（329L）**：全仓（含测试）几乎零外部调用，与 `face_bevy` 各自为战。
6. **`world_mech::llmcache`（354L）**：只在 `llm_client` 的测试中被引用，`world_mech::judge` 生产路径并未真正接上它。
7. **`colt-cndsl`（1,470L）**：全仓零引用（除自身测试），完全独立的遗留侧车。

### C. 重复实现与多余套娃薄壳

| 主题 | 重复/套娃落点 | 问题说明 |
|---|---|---|
| **落盘与路径闸** | `kernel_schema::fsio` (643L) ↔ `kernel_store::fsio` (255L) | 后者几乎是前者的薄转发，但重复定义了 `safe_path`/`safe_name`/`safe_dir`/`contained` 四个同名函数，且错误映射分叉。 |
| **LLM 调用门面** | `llm_client::{client, jsonsafe}` ↔ `narrative_core::llm` (211L) | 重复暴露 `chat_json` / `chat_json_audit` / `chat_select_audit` / `chat_text_audit` / `cache_key` 五个同名函数，而 `app::wiring` 直接调 `llm_client::client`，绕过了 `narrative_core::llm`。 |
| **降级适配** | `world_mech::degrade` (35L) / `narrative_core::degrade` (45L) / `face_bevy::degrade` (62L) | 三处都只是薄转发到 `kernel_schema::port::Sink`，其中 `world_mech::degrade` 在 `app` 中还不可达。 |
| **出境闸 / 引语归属** | `narrative_core::guard` (28L) / `narrative_core::quote_attr` (8L) | 纯一行再导出薄壳，只为兼容旧路径。 |
| **11 键 Event 行** | `kernel_schema::model::Event` ↔ `face_bevy::plugins::obsface_plugin::Row` | `face_bevy` 为了不引用 `kernel_store` 重新手抄了一份 11 键 `Row` + `Moment`（而它明明已经依赖了 `kernel_schema`！）。 |
| **素材包访问器** | `kernel_schema::material_pack` ↔ `narrative_core::adapter_worldsim` (891L) | 镜像了 `agents`/`atoms`/`clock`/`edges`/`events`/`hour`/`index`/`log_tail`/`turn`/`project_log_tail` 等十几个同名接口。 |
| **缓存体系三套并行** | `world_mech::llmcache` (JSONL) / `decon_next` `canonical-reply-cache.json` / `kernel_schema::cache` | 世界侧 JSONL 缓存甚至没接到生产；键算法也存在演进分裂（交接单已指出 `max_new` 删后升到 `llmcache|3|`）。 |
| **同名核心概念泛滥** | 5 个 `Ledger`、3 个 `Summary`、3 个 `Candidate`、3 个 `Economy`、3 个 `Store`、2 个 `Port`、5 个 `Why` | 极易看错类型，是“连架构都搞不清”的头号认知负担。 |

### D. 死代码与过期残留

- **17 个废 `*_MAX_NEW` 常量**（`crates/kernel_schema/src/tuning.rs`）：如 `WORLD_MECH_JUDGE_MAX_NEW`、`NOVEL_POLISH_MAX_NEW` 等。
- **19 条 `unused import: *_MAX_NEW` 编译警告**，分布在 `world_mech/src/judge.rs`、`narrative_core`（4 处）、`narrative_agent`（5 处）、`narrative_sim/src/worldmodel.rs`、`novel`（7 处），以及 **`narrative_sim/src/narrator.rs:656` 的死函数 `max_new_for`**。
- **极小占位/空壳模块**：
  - `kernel_schema::schema_af`（5L，备注“字段面待总纲补齐”）
  - `kernel_engine::face`（5L，纯再导出）
  - `kernel_engine::timeenv`（41L，零调用）
  - `narrative_core::minigen_example`（95L，假端口示例却放在 `src/` 而非 `tests/` 或 `examples/`）
  - `narrative_primitives::{batchwin, caps, ontology, textsets}`（在 `app` 和 `decon_next` 中均未用）
  - `world_mech::agents` 含 12 处“占位”/11 处“placeholder”，`world_mech::judge` 含 5 处“占位”。
- **结构化输出退化**：`novel/src/polish.rs` 仍把输出契约写在 `const OUT_SPEC` 文本里，`Request.schema_json` 填的是 `None`，没用上 `flint_engine` 强制 JSON Schema 约束输出。
- **过期配置与文档**：`configs/strata.toml`、`configs/inference.toml` 仍为 `flint-nvfp4`；`app/src/wiring.rs` 对 `decon_next` 的调用走的是 `decon_next::lib.rs` 留下的兼容再导出层。

### E. 过度复杂（Over-Engineering）

1. **5 个 crate 切得过碎**：把本来一体的“叙事与小说层”拆成了 `narrative_primitives` / `narrative_core` / `narrative_agent` / `narrative_sim` / `novel` 整整 5 个 crate（共 24,360 行），而 `app` 实际只串起了其中 4 个入口函数。
2. **伪耦合**：`novel::error` 导入了 6 个未接线模块只为了包装它们的 `Error` 枚举，静态看依赖图显得全仓紧密耦合，实际上业务路径完全没走。
3. **无意义的 JSON 来回序列化**：[wiring.rs](file:///C:/Users/12257/Documents/catalog-precision-001-handoff-20261011/story_skeleton_v4/rewrite/crates/app/src/wiring.rs#L80-L89) 里的 `Asker::ask` 为了从 `chat_json::Reply` 取一个 `text` 字段，竟做了 `serde_json::to_value(&reply)` → `serde_json::from_value::<View>(value)`。
4. **文档注释过度考古**：大量文件头堆满已失效的 `refactor-spec-v2/...md:行号` 注释与历史裁决日志（且部分 UTF-8/GBK 混编导致注释显示乱码），严重掩盖真实职责。
5. **`tools` 门禁与目录膨胀**：为了防“写手并发改错”，把 `check_dependency_direction`（1,906L）和 `check_adapter_readonly`（1,628L）写成了五千多行，反而让普通重构每次都要绕很多弯。

---

## 六、建议的目标架构（瘦身版：清晰 4 层）

```mermaid
flowchart TB
    subgraph L3["入口层"]
        APP["app (薄 CLI + 配置 + 进程编排)"]
        UI["(可选) face_bevy: 要么补齐渲染, 要么移出主线"]
    end

    subgraph L2["业务引擎层 (三条独立清晰主线)"]
        WORLD["world_asm + world_mech (世界推进 + 导出 material_pack.json)"]
        STORY["story (合并 narrative_sim + novel 中真正启用的成文/润色/审查闭环)"]
        DX["decon_next (只读兄弟仓, 通过 export YAML 契约交接)"]
    end

    subgraph L1["核心底座层"]
        CORE["kernel_engine + kernel_store (时钟 / RNG / 事件流 / 快照 / 导出)"]
    end

    subgraph L0["共享契约与推理"]
        BASE["kernel_schema + llm_client + narrative_primitives (保留 decon_next 共用面)"]
    end

    APP --> WORLD
    APP --> STORY
    APP --> DX
    DX -. "af_world/places/cards/light_obs.yaml" .-> WORLD
    WORLD -- "material_pack.json (真正接线!)" --> STORY
    WORLD --> CORE --> BASE
    STORY --> BASE
```

---

## 七、后续优化与推进路线图（P0 → P3，按收益排序）

### P0：先把现有主链“修活、去假跑”（1 天内见效）
1. **修编译红灯 & 清 `max_new` 残留**：修复 5 个报错测试文件（`kernel_schema/tests/{cache_key,port}.rs`、`novel/tests/{chapter_gate,progress}.rs`、`app/tests/wiring.rs`）；删 `narrative_sim/src/narrator.rs::max_new_for`、19 条 unused import、17 个 `*_MAX_NEW` 废常量（先确认 `decon_next` 零使用 `DECON_*_MAX_NEW`）。
2. **接通 `material_pack.json` 断口**：在 `world_asm` 或 `app/src/main.rs::chain` 回合结束处调用 `kernel_store::pack_export::export_pack`，结束 `app chain` 必然静默降级为 `mechanical_chapter` 的现状；补齐 `adapter_worldsim` 所缺的条目键映射，并让 `decon_next` 导出契约与 `world_asm` 输入契约做一次端到端冒烟验证。
3. **对齐新 `flint_engine` / `Muse-Glimmer` 契约**：
   - 更新 `configs/strata.toml` 与 `configs/inference.toml`（去掉过期的 `flint-nvfp4`）；
   - 在 `app/src/config.rs` 中把 `DECON_CORPUS_ROOT` 改为仅 `Command::Decon` 子命令需要（不再卡死 `chain`/`resume`）；
   - 在 `app/src/wiring.rs` 支持注入 `reasoning_effort`（Muse-Glimmer 为 `"low"`）；
   - 顺手修掉 `Asker::ask` 里无意义的 `to_value -> from_value` 往返，直接读 `reply` 的访问器。

### P1：去重与“停血归档”（不删核心能力，立刻减负 40% 认知成本）
1. **归档零引用孤岛**：将 `colt-cndsl` 移出工作区成员（或归档到独立 repo/branch）；`face_bevy` 要么从默认 `theword` 镜像移除，要么明确标注为 `headless-ecs-prototype` 并删掉多余的 `kernel_engine` 依赖。
2. **清理明显死壳**：删 `kernel_store::bridge`（或等 `face_bevy` 真要接时再从 git 恢复）、`kernel_schema::schema_af`、`kernel_engine::{face, timeenv}`、`narrative_core::{guard, quote_attr}`（仅确认 `decon_next` 不用后删），把 `narrative_core::minigen_example` 移入 `tests/` 或 `examples/`。
3. **明确“活跃 vs 冻结”清单**：给 `narrative_agent`（0% 接入）、`novel` 未接 19 模块、`narrative_sim` 未接 13 模块拉一份明确表：**到底哪些是真要接入 `app chain` 的（如 `chapter_gate` / `foreshadow` / `dossier` / `drives` / `planning`），哪些是规格时期脑洞过度可以直接冻结到 `archive/`**。

### P2：真正打通“有灵魂的世界模拟 → 成文”闭环
1. **最小高价值接线**（选 3–4 个，不要一次全接）：
   - `world_mech::llmcache` → 接进 `world_mech::judge`（或直接统一到 `llm_client` 缓存层，不再造第三套）；
   - `narrative_sim::{drives, planning, story_memory}` → 接入回合推演与跨章记忆（让角色真的有目标和记忆，而不是每次只看 `log_tail`）；
   - `novel::{chapter_gate, reconcile, polish}` → 把 `polish` 的 `OUT_SPEC` 文本契约改成严格 `schema_json`（匹配 `flint_engine`），并在 `polish` 前后加上确定性 `chapter_gate` 校验。
2. **同步 `theword` 仓库与 README**：清理完后跑通 `cargo test --release`（至少非 `decon_next` 全绿）及 `tools` 两个门禁；更新 `theword/README.md` 中的过期链接（`OuroborosAL/TXT` → `OuroborosAL/decon`）。

### P3：长期结构合并（可选，稳态后做）
- 评估将 `theword` 独有的 `narrative_agent` + `narrative_sim` + `novel`（精简后）合并为 **1–2 个内聚 crate**（如 `story_sim` 与 `story_craft`），消除 5 层碎片化 crate 与 `novel::error` 的跨死模块依赖；
- 让 `face_bevy`（如果决定保留可视化）直接复用 `kernel_schema::model::Event` 并启用真实渲染特性，或者彻底改用更轻量的前端（如 Web/TUI 读 `events.jsonl` + `state.json`）。

---

## 八、诚实边界说明

- 本报告基于 **本地 `rewrite/` 工作树（含当前未提交变更）** 的静态扫描与实时 `cargo check` / `tools` 门禁结果，**未连接远程 `OuroborosAL/theword` `4d99579` 做逐行 diff**。
- `crates/decon_next/` 按交接单红线仅做只读引用扫描，未审计其内部实现（它由解构会话独立维护）。
- 本次未启动 `flint_engine` 做实卡端到端跑书。

---

## 九、本次已执行修复与接线闭环（2026-12-23）

### A. 变更映射表（全部严格遵守零碰 `decon_next/`、`flint_engine/`、`models/`、`_work/`）

| 类别 | 文件 | 改动摘要 |
|---|---|---|
| **工作区与清单瘦身** | `Cargo.toml` | `exclude = ["crates/colt-cndsl"]`（保留源码不删，移出默认构建/测试图） |
| **保留并清理 `face_bevy`** | `crates/face_bevy/Cargo.toml` | 移除未使用的 `kernel_engine` 依赖警告（保留 `face_bevy` 待后续启用渲染） |
| **修复 5 个编译失败测试 + 1 处逻辑漏改** | `crates/kernel_schema/tests/{cache_key,port}.rs`、`crates/novel/tests/{chapter_gate,progress}.rs`、`crates/app/tests/wiring.rs`、`crates/narrative_core/tests/llm.rs` | 同步移除已删除的 `max_new` 字段，`cache_key.rs` 对齐 `llmcache\|3\|` 六占位符格式，删掉 `llm.rs:261` 无变更空断言 |
| **清零 19 条 `*_MAX_NEW` 警告 + 1 处死函数** | `world_mech/src/judge.rs`、`narrative_core`（4 处）、`narrative_agent`（5 处）、`narrative_sim/src/{worldmodel,narrator}.rs`、`novel`（7 处） | 移除全部未使用 `*_MAX_NEW` 导入，删除 `narrative_sim::narrator::max_new_for` 死函数及 `MIN_NEW` / `CHARS_PER_TOKEN` 导入 |
| **修复门禁行号偏移** | `crates/tools/src/check_adapter_readonly.rs:43` | 删除导入后 `personality_evolution.rs` 白名单行号由 `138` 同步为 `137` |
| **打通 `material_pack.json` 断口** | `crates/app/src/wiring.rs`、`crates/app/src/main.rs` | 新增 `app::wiring::export_material_pack`（复用 `load_cards` 与 `kernel_store::pack_export::export_pack`，零新建账本）；在 `chain()` 回合结束且 `drop(world)` 后导出 `<run_dir>/material_pack.json`，终止必然静默降级 `mechanical_chapter` |
| **修复隐藏 HTTP 404 大坑 & 接入 `reasoning_effort`** | `crates/app/src/config.rs`、`crates/app/src/wiring.rs`、`crates/app/src/main.rs` | 新增 `Asker::with_model` / `Asker::with_reasoning_effort` 和 `config::model_reasoning_effort`（读取 `strata.toml` 可选 `[model].reasoning_effort`）；给 `asker` 与 `decon_book` 注入真实模型名（防止 `world-judge` / `narrative-sim-narrator` 硬编码名触发引擎 404）与可选推理强度 |
| **消除无意义序列化 & 补齐升华 Schema** | `crates/app/src/wiring.rs`、`crates/novel/src/polish.rs`、`crates/app/src/main.rs` | `Asker::ask` 改为直接 `reply.text().to_string()`（删掉 `to_value -> from_value` 往返与私有 `View`）；`novel::polish` 新增严格 `POLISH_SCHEMA` 接通引擎 `response_format` 约束解码；`produce()` 显式打印 `Verdict` 诊断 |

### B. 对三大未接线板块的架构裁决

- **`narrative_agent`（0/12，3,752L）**：维持**库级冻结不接入 `app::chain`**——其 `combat`/`persona` 能力与已在 `world_asm` 跑通的 `world_mech::agents` 重叠；强行双写会破坏单写者真源。
- **`narrative_sim`（保留 4/17 核心线）**：保持 `chapters` / `director` / `knowledge` / `narrator` 为主线，其余 13 个模块保持库级可用（不删不硬塞）。
- **`novel`（主线收敛到 `polish`）**：为 `polish` 补上严格 `POLISH_SCHEMA` 并显式输出 `Verdict`；其余 19 模块暂作工具库保留。

### C. 实测验证结果

| 验证项 | 结果 |
|---|---|
| `tools check-dependency-direction` | **PASS（EXIT 0）** |
| `tools check-adapter-readonly` | **PASS（EXIT 0）** |
| 12 个非 `decon_next`、非 `app` 业务/画面 crate `cargo test`（含所有单测/集成测/doc-test） | **全部 PASS（0 errors，0 warnings）**：`kernel_schema`, `kernel_engine`, `kernel_store`, `llm_client`, `world_mech`, `world_asm`, `narrative_primitives`, `narrative_core`, `narrative_agent`, `narrative_sim`, `novel`, `face_bevy` |
| `cargo test -p app` | **PASS（EXIT 0，0 errors，0 warnings，38/38 通过，含 1 ignored 实卡测试）**：`config` 3/3、`exit_code` 4/4、`flint_lifecycle` 8/8 (+1 ignored)、`polish_entry` 3/3、`project_error_root` 4/4、`shutdown` 8/8、`wiring` **8/8**（含新增端到端实测 `export_material_pack_roundtrips_into_adapter_worldsim`：`build_world -> run_round -> drop(world) -> export_material_pack -> adapter_worldsim::load_world` 实产 `material_pack.json` 且十三闸与只读适配全过） |
| `cargo test -p tools` | 2 处失败均在兄弟会话引发的 `check_dependency_direction::tests::order_covers_the_175_target_modules`（`left: 157, right: 199`，因 `decon_next` 扁平化改造所致），其余 **全部 PASS** |

### D. 待用户本地确认项

1. 如需实际跑 `app chain` 对接 `Muse-Glimmer-1.5-30B-EXL3`，可在 `configs/strata.toml` 中把 `[model].name` 改为目标模型 id 并添加 `reasoning_effort = "low"`，同时同步 `configs/inference.toml` 的 `--model`。
2. 兄弟会话更新 `tools/src/check_dependency_direction.rs` 的模块计数断言（`157` vs `199`）后，`cargo test -p tools` 也将 100% 转绿。

---

## 十、第二步去死壳与去重闭环（2026-12-24）

> 用户明确指示先跳过第一步实跑（等待硬件窗口），直接完成第二步代码清理与去重。全程零碰 `decon_next/`、`flint_engine/`、`models/`、`_work/`。

### A. 本步执行改动

| 类别 | 文件 / 项 | 改动摘要 |
|---|---|---|
| **清零 21 个零引用 `max_new` 时代常量** | `crates/kernel_schema/src/tuning.rs` | 确认全仓（含 `decon_next`、测试、bench、tools）**零引用**后删除 21 个废常量及文档注释（共 `-67` 行）：`NEAR_CAP_NUM`、`NEAR_CAP_DEN`、`DECON_P4_PSYCHE_MAX_NEW`、`DECON_PSYCHE_MAX_NEW`、`WORLD_MECH_JUDGE_MAX_NEW`、`NARRATIVE_CORE_OVERRIDES_MAX_NEW`、`NARRATIVE_AGENT_*_MAX_NEW`（4 个）、`MIN_NEW`、`NARRATIVE_SIM_NARRATOR_MAX_NEW`、`NARRATIVE_SIM_WORLDMODEL_MAX_NEW`、`NARRATIVE_SIM_NARRATOR_CHARS_PER_TOKEN`、`NOVEL_*_MAX_NEW`（7 个）；保留仍在 `llm_client::jsonsafe` 使用的 `TIMEOUT_FLOOR_S` |
| **删除 `schema_af` 空壳** | 删 `crates/kernel_schema/src/schema_af.rs`；改 `kernel_schema/src/lib.rs`、`tools/src/check_dependency_direction.rs` | 5 行占位空壳（零引用），已从模块声明与依赖方向门禁表同步移除 |
| **删除 `bridge` 死模块** | 删 `crates/kernel_store/src/bridge.rs`（329L）与 `crates/kernel_store/tests/bridge_frames.rs`；改 `kernel_store/src/lib.rs`、`tools/src/check_dependency_direction.rs` | 生产代码零调用且与 `face_bevy` 完全不对接的双原子帧协议，已连同 `pub use Bridge` 与门禁表条目一并清理 |
| **消除 `is_tmp_name` 逐字重复** | `crates/kernel_schema/src/fsio.rs`、`crates/kernel_store/src/fsio.rs` | 将 `kernel_schema::fsio::is_tmp_name` 提升为 `pub`，`kernel_store::fsio` 改为直接复用，删除 27 行逐字拷贝 |

### B. 经核查后刻意保留项（避免误伤）

- `narrative_core::quote_attr`（7L）：`decon_next` 交接单明确要求保留再导出。
- `narrative_core::{guard, minigen_example, llm}`、`kernel_engine::{face, timeenv}`、`world_mech::llmcache`：均有各自集成测试 / bench 或内部消费方（`narrative_core::llm` 被 `tasks::*` 与 `triggers` 调用，`minigen_example` 被 `tests/{minigen,tasks}.rs` 调用，`timeenv` 被 `benches/clock.rs` 与 `tests/{parity,time_authority}.rs` 调用），留待第四步合并 crate 时再一并收敛。
- `kernel_store::fsio::{write_text, now_iso8601, safe_*}`：承载 `kernel_store::Error::Schema` 类型转换与 `tmp_cleanup` 记账契约（`tests/{fsio_atomic,path_gates,wall_clock}.rs` 锁定）。

### C. 验证结果

- `tools check-dependency-direction`：**PASS（EXIT 0）**
- `tools check-adapter-readonly`：**PASS（EXIT 0）**
- 10 个受影响 crate 全量 `cargo test`（含所有 doc-test）：**PASS（EXIT 0）**——`kernel_schema`、`kernel_store`、`world_mech`、`world_asm`、`llm_client`、`narrative_core`、`narrative_agent`、`narrative_sim`、`novel`、`app`
- **注**：`kernel_schema::tuning` 删除的 21 个常量经全仓扫描确认为 `ZERO REFS`，`app` 及 `decon_next` 依赖编译全绿。
