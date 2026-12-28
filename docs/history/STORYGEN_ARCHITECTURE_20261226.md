# 小说生成（`storygen`）项目架构与移交总览（2026-12-26）

> **职责定位（移交他方负责）**：位于整条管线的**下游创作层**——仅通过只读边界消费**世界推演（`worldsim`）**导出的 `material_pack` / `events.jsonl` / `state.json`，完成切章、镜头选择、模板大纲引导、成文、升华/分块修订、编剧室三官审稿、句级对账、文风与漂移监控及派生记忆维护。**严禁反向修改世界推演状态。**
>
> **完整移交拷贝路径**：`C:\Users\12257\Documents\catalog-precision-001-handoff-20261011\story_skeleton_v4\storygen_handoff_20261226\`（含 `crates/novel/`、`app/src/storygen_pipe.rs`、`app/tests/polish_entry.rs` 与 `archive/cut_20261225/novel/`）。

---

## 一、项目介绍

- **输入契约（只读，由 `worldsim` 产出）**：
  - `material_pack.json`（角色卡、需要、焦虑、攻击性、伏笔等快照）
  - `events.jsonl`（确定性事件流，经 `narrative_core::adapter_worldsim::load_world` 读成 `View`）
  - 可选用户侧文件：`templates/`（剧情模板库）、`arc_rehearsal.json`（跨章弧线预演输入）、`style_ref.txt`（参考文风范文）
- **核心流水线**：
  1. **窗口切分与镜头组织**：`chapters` → `director`（切章与显著度）→ `draftkit`（选镜头 + 带指纹素材包）→ `dialogue` + `caps`（对话轮次与比例帽）→ `lacan`（三界意象核）。
  2. **写作前约束汇编**：`chapter_cast`（登场白名单与坐标）、`dossier` + `worldlayers`（世界卡三桶与分层上下文）、`foreshadow`（伏笔提醒）、`story_memory` + `memscore` + `graphops` + `retrieval`（派生记忆侧车 `story_memory.json` + BM25 + PPR 检索）、`template_runtime` + `plot_chain` + `template_outline`（有 `templates/` 时启用大纲引导）。
  3. **成文与修订**：`narrator`（初稿/机械兜底）→ 短章走 `novel::polish`（含 `revision` 九道闸护栏 + 严格 `POLISH_SCHEMA`），超 `6,000` 字长章走 `narrative_core::tasks::batched::revise_chunked`（失败块逐字节保原文）。
  4. **验收与治理**：`chapter_gate`（长度带 + 六维闸）、`prose_signals`（四路 AI 味信号）、`stylechain`（文风走样检测）、`writers_room`（事实官/人格官/文风官三官裁决）、`reconcile`（`anchor_span` 句级锚定对账）、`constory`（五维一致性）、`drift`（跨章漂移账）、`acceptance`（汇总报告落盘）、`progress`（`chapters.progress.jsonl` 断点续写）、`arc_rehearsal`（跨章弧线终验）、`narrative_control` + `tension_shape` + `rules`（全书张力曲线与切章点诊断）、`cognition/*`（行为分布与判定概率台账）。
- **产出**：`chapter-NNNN.md`、`chapter-NNNN.acceptance.json`、`chapters.progress.jsonl`、`dossier.json`、`story_memory.json`、`arc_rehearsal.report.json`。

---

## 二、架构图

```mermaid
flowchart LR
    IN["只读输入 (来自 worldsim)\nmaterial_pack + events.jsonl"] --> AD["narrative_core::adapter_worldsim\n(只读 View)"]

    subgraph PLAN["窗口与约束汇编"]
        DIR["chapters + director\n(切章/显著度)"]
        CAM["draftkit + dialogue + caps + lacan\n(镜头/对话比例/意象核)"]
        MEM["story_memory + memscore\n+ graphops + retrieval + knowledge"]
        TPL["template_runtime + plot_chain\n+ template_outline (可选)"]
        CTX["chapter_cast + dossier\n+ worldlayers + foreshadow"]
    end

    subgraph WRITE["成文与修订"]
        NAR["narrative_sim::narrator\n(初稿/机械兜底)"]
        POL["novel::polish + revision 护栏\n(<= 6,000 字)"]
        BAT["narrative_core::tasks::batched\n(> 6,000 字分块修订)"]
    end

    subgraph QA["验收与全书治理"]
        GATE["chapter_gate + prose_signals + stylechain"]
        WR["writers_room (三官审稿)"]
        REC["reconcile + constory + acceptance"]
        ARC["drift + progress + arc_rehearsal\n+ narrative_control + tension_shape + rules\n+ cognition/*"]
    end

    AD --> DIR --> CAM --> NAR
    AD --> CTX --> NAR
    MEM --> NAR
    TPL --> NAR
    NAR --> POL
    NAR --> BAT
    POL --> GATE
    BAT --> GATE
    GATE --> WR --> REC --> ARC
```

---

## 三、归属小说生成（`storygen`）的全部模块清单

### 3.1 `crates/novel/`（20/20 — **本轮已移出主仓库 git 并完整备份至移交目录**）
`acceptance`、`arc_rehearsal`、`chapter_cast`、`chapter_gate`、`constory`、`dossier`、`drift`、`error`、`foreshadow`、`plot_chain`、`polish`、`progress`、`prose_signals`、`reconcile`、`revision`、`stylechain`、`template_outline`、`template_runtime`、`worldlayers`、`writers_room`

*(注：旧人工复核模块 `novel::review` 已归档在 `storygen_handoff_20261226/archive/cut_20261225/novel/`，由 `writers_room` 替代。)*

### 3.2 `app` 中的 `storygen` 门面（**本轮已移出主仓库 git 并备份**）
- `crates/app/src/storygen_pipe.rs`（`build_template_outline_brief`、`build_window_constraints_extra`、`record_cognition_turn`、`analyze_tension_arc`、`rehearse_arc`、`load_and_rehearse_arc`）
- `crates/app/tests/polish_entry.rs`（升华总入口单调用点验收）

### 3.3 `crates/narrative_sim/` 中偏 `storygen` 的模块（**因同 crate 共享 `worldmodel`/`drives`/`planning`，暂留仓库待接收方按需拆包**）
`chapters`、`director`、`dialogue`、`draftkit`、`graphops`、`knowledge`、`lacan`、`memscore`、`narrator`、`retrieval`、`story_memory`

### 3.4 `crates/narrative_agent/` 中偏 `storygen` 的模块（**暂留仓库待接收方按需拆包**）
`narrative_control`、`rules`、`tension_shape`

### 3.5 `crates/narrative_core/` 与 `narrative_primitives/` 中偏 `storygen` 的模块（**暂留仓库**）
- `narrative_core::cognition::{mod, ledger, mode, probability}`、`narrative_core::tasks::batched`、`narrative_core::llm`
- `narrative_primitives::caps`（被 `narrative_sim::dialogue` 使用）

---

## 四、未接入 / 条件触发 / 暂缓部分

| 模块 / 能力 | 状态 | 说明 |
|---|---|---|
| `template_runtime` / `plot_chain` / `template_outline` | 已接线，**条件触发** | 需工作目录存在真实 `templates/`（缺失时返回 `None`，不造假模板） |
| `arc_rehearsal` | 已接线，**条件触发** | 需 `<run_dir>/arc_rehearsal.json`（缺失时返回 `Ok(None)`） |
| `stylechain` | 已接线，**条件触发** | 有 `style_ref.txt` 时按范文校验，无则用第 1 章自动建基线 |
| `novel::review` | **已归档** | 位于移交包 `archive/cut_20261225/novel/`，已被 `writers_room` 替代 |
| `tasks::psyche` / `tasks::overrides` / `quote_attr` | **非本项目** | 已在 [THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md](file:///C:/Users/12257/.gemini/antigravity/brain/2ca3d83a-875b-40a2-b067-a4b8706173b0/THEWORD_OUT_OF_SCOPE_HANDOFF_20261226.md) 单独移交解构/质检方 |
| 真实 LLM 长篇端到端调优 | **待实跑窗口** | 需在有 GPU/LLM 时校准 `polish`、`writers_room`、`constory`、`foreshadow` 提示词与阈值 |

---

## 五、接手方快速还原指南（独立仓库化）

1. 将 `storygen_handoff_20261226/crates/novel/` 拷入新仓库（或独立工作区成员）；
2. 引入共享只读契约 crate：`kernel_schema`、`narrative_primitives`、`narrative_core::adapter_worldsim`（以及 §3.3–3.5 列出的 `storygen` 子模块，建议按需拆出独立 `storygen_sim` / `storygen_ctrl`）；
3. 参照 `storygen_handoff_20261226/app/src/storygen_pipe.rs` 接上自己的推理端口实现（`kernel_schema::port::Port`）即可独立运行。
