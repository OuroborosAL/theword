# theword 项目完成度评估、架构图与补完路线图（待审核）

- 核对时刻：**2027-01-01 19:52（UTC+8）**。所有结论来自当天磁盘、git、实跑日志与截图，不沿用旧文档里的时间点。
- 用途：给用户审核。**批准前不改 `crates/` 与 `view/` 的功能代码**；批准后按第 7 节阶段执行，一阶段一验收。
- 配套：当前事实型交接书 [`../../HANDOVER.md`](../../HANDOVER.md)；模块编号沿用 [`../../MODULES.md`](../../MODULES.md)；派工沿用 [`../../AGENTS.md`](../../AGENTS.md)。

---

## 0. 一句话结论

`C:\World\theword-git` 已经是**一个完整的单仓库项目**：里面同时装着一个**可玩的 Blood 魂类步行切片（当前主线）**、一个**冻结但测试全绿的 Rust 世界模拟栈**、以及全套文档/资产/评审记录。它不是"几个散落项目"，散落在 `C:\World` 的副本/缓存/工作树已在本次整理中归拢或清除。

但它**还不是一个完整的魂类游戏**：核心战斗循环和城市步行已经能跑、能打、能进迷宫，完成度约 **55–65%（步行切片口径）**；缺的是迷宫内容、室内玩法、游戏外壳（菜单/结算/重生）、音频接线、存档，以及路与街具的最终替换。Rust 世界模拟是另一条冻结产品线，代码测试通过但有 9 个已复核的逻辑缺陷。

---

## 1. 本次核对到的硬事实（证据）

### 1.1 仓库与 git

| 项 | 当前值 |
| --- | --- |
| 唯一项目根 | `C:\World\theword-git`（main @ `497cf9b`，2027-01-01 18:08） |
| 远端 | `origin` = `ssh://git@ssh.github.com:443/OuroborosAL/theword.git`（另有 `github-ssh`、`github-ssh-443`） |
| 工作树 | 仅 `C:/World/theword-git [main]`；`theword-upload` linked worktree 已移除 |
| 保留分支 | `upload/gaps-hires-assets` @ `66c1225`（== `origin/mod/gaps-hires-assets`）、`mod/gaps-hires-assets` @ `4196f04`、`backup/assets-ab1964a` @ `ab1964a`（**本地备份，不推送**）、若干 `mod/*` |
| 工作区 tracked 改动 | `README.md`(+1 入口)、`view/walk/README.md`(同步命令改 robocopy)、`docs/GOLDEN_RULES.md`(+10，**整理前就存在，非本次所改**) |
| 未跟踪（本地，勿 `git add -A`） | `docs/HANDOVER.md`、`docs/review/`(72 个评审文件)、`.cursor/mcp.json`、`view/assets/city/hires/`、`view/assets/creatures/`、`view/assets/packs/hires-*`、`view/assets/souls-cast/*-grip.glb` 等（`.agents/` 重复技能副本已在第二轮删除） |
| 跟踪文件规模 | git 索引 2298 个（`view/` 1492、`runs/` 254、`crates/` 231、`vendor/` 142、`docs/` 105、`.cursor/` 33）；第二轮清理已从工作区删除其中 267 个运行输出/补丁文件（`runs/`、`view/assets/run/`、4 个 `Cargo.toml.orig`），**未提交**，`git checkout HEAD -- <path>` 可恢复 |
| `.git` 体积 | 整理前约 3.94 GB（3.54 GiB 松散对象）。**2027-01-01 20:40 已按用户指令完成本地瘦身**：全分支 bundle 备份后压缩为单一根提交 `8c6d342`，旧分支/远端跟踪引用清除并 `gc --prune=now`，`.git` 降到约 **0.09 GB**；旧全历史在 `C:\World\theword-full-history-20270101.bundle`（3.07 GB，16 refs，已校验）与 GitHub。**尚未 force-push**，见第 8 节第 5 条更新 |

### 1.2 代码规模（当天实测）

| 部分 | 规模 |
| --- | --- |
| 步行游戏 `view/walk/theword_walk.blood` | **2009 行 / 104 个函数**（含大量 `Game.*` 方法） |
| 观察者 `view/*.blood` | `load.blood` 698、`theword_view.blood` 318、`theword_view_tests.blood` 143、`start/features/package` 共 49 |
| Rust `crates/` | kernel 12445 行/31 文件、world 13704/23、mind 6909/22、llm 6365/12、app 8508/14、support 63/1，合计约 **48,054 行 / 93 文件** |

### 1.3 构建、运行与验收（本次亲自跑过）

- Blood 工具链 `blood 0.0.28`（`C:\Users\12257\.blood\toolchains\v0.0.28\bin\blood.exe`，也在 PATH）；Node `v26.15.1`；cargo/rustc `1.101.0`。
- 引擎：`C:\World\bones-games-engine`，git `06a0471` **Bones 0.11.0**；`games/theword_walk`、`games/theword_view` 在引擎仓库里是未跟踪目录。
- `blood check theword_walk.main` → `ok: check`（退出 0）。
- `blood build theword_walk.main --release -o build\theword_walk.exe` → `ok: built`；首次整理后 exe 为 **19:05:41**，第二轮清理后重新构建为 **20:14:11**（均 27,463,168 字节，旧 03:17 版已替换）。
- 无窗实跑：`BONES_HEADLESS=1 BONES_FRAMES=300 BONES_SHOT=...theword_walk_reorg_verify.png`，进程直接运行退出码 **0**；证据：
  - `C:\World\bones-games-engine\build\theword_walk_reorg_verify.png`（已打开核对：灰港主街、玩家背剑、身旁士兵、左侧狼人、救护车/教堂石楼/路灯/消防栓/营地、完整中文 HUD）
  - `theword_walk_reorg_verify.log`（626 行：745 things/745 built、全部角色/武器/动物/迷宫加载、tick 1–300、AI 追击与伤害结算）。
- 场景检查：`node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene` → **`0 errors, 29 warnings, 2 notes`**，退出 0（与交接书基线一致；警告是 buried/floating 装饰件与 decal 材质，见 5.4）。
- Rust：`cargo test --workspace --no-fail-fast` → **985 passed, 0 failed, 2 ignored**（日志在会话 scratchpad `cargo-test.log`）。
- 资产引用：城市场景 183 个唯一 `file=` 模型引用 + blood 21 个资产字符串（14 souls-cast、7 creatures），在同步后的引擎副本中**缺失 0**。
- 既有 decal 警告（5 个 `.mat is missing` + 429 条 `decal ... recipe must say color`）与整理前 03:17 的 `theword_walk_maze*.log` **完全同签名**（旧日志同样 matMissing=5、decal=429、glbFail=0），是历史遗留，不是本次整理引入。

### 1.4 本次整理与安装（已完成）

- 归拢/删除：旧副本 `C:\World\theword`、旧 cargo 缓存 `theword-target`、11 个根 `*_snapshot`、3 个临时导出、评审原件、六处引擎副本嵌套资产（`city\city` 等约 1.15 GB）先移到归档夹；随后按用户选择：
  - `cargo clean` 删除 `theword-git\target`（40049 文件 / 23.0 GiB）；
  - 删除 `view/build`（约 20 MB 旧观察者预览）、`view/probe/build`（约 91 MB 可再生成构建）、20 个 `ks-txn-marker-chk-*` 测试残留；
  - 删除外部归档夹 `C:\World\_theword_archive_20270101`（约 1.95 GB，清单曾写入该夹 `ARCHIVE-README.md`，要点已并入本文与 HANDOVER）。
  - C 盘可用空间 1156.0 → 1180.6 GB（本次整理累计释放约 24.6 GB；加上此前移出的嵌套重复约 1.15 GB）。
- 引擎步行副本 `games\theword_walk` 用 robocopy 正确合并后为 **963.5 MB / 440 文件**（整理前 2112 MB / 960 文件），六处同名嵌套已清空，引用缺失仍为 0。
- 评审 72 文件已哈希校验复制到 `docs/review/20261231-runtime-review/`。
- 技能：项目 `.cursor/skills/bones`（33 文件，已被 git 跟踪）为唯一仓库内真源；原 `.agents/skills/bones` 重复副本已在第二轮删除；交接书 6.1 对应的项目版技能已安装到 Command Code 用户级 `C:\Users\12257\.commandcode\skills\bones\`，`cmdc skills list` 显示全局 `bones`。
- MCP：`.cursor/mcp.json`（未跟踪，内容=交接书 6.2）；已注册到 Command Code 用户级 `C:\Users\12257\.commandcode\mcp.json`，`cmdc mcp list` 显示 `bones stdio user enabled`；MCP 握手返回 server `bones 0.11.0`、**58 个工具**，且从引擎目录和 `C:\World` 启动都正常。
- **注意**：当前这个正在运行的 Command Code 会话的工具表是启动时加载的，新技能/MCP 大概率要**新开会话或重启**后才会作为 `mcp__bones__*` 与可激活技能出现；本会话已用文件直读、`blood`/`node tools/bones` CLI 与 MCP 探针完成等价验证。
- 第二轮清理与更新核查（20:16）：引擎 `fetch` 后确认 `06a0471`/v0.11.0 与 Blood 0.0.28 已是配套最新（`blood pkg fetch` 5 依赖通过），引擎 origin 改 SSH 443；按用户“垃圾无论是否被跟踪”删除 `runs/`、`view/assets/run/`、4 个 `Cargo.toml.orig`、`.agents/` 重复技能、约 906 MB `_dl/_probe/adopt` 缓存、根目录两个引擎 zip（192 MB）与 `setup-installers` 探针文件（69.7 MB）；清理后重新 `check`/`build`（exe 20:14:11）并 120 帧无窗冒烟通过（`theword_walk_postclean.png/.log`）。

---

## 2. 项目架构图

### 2.1 总览：一个仓库、两条运行时、一个外部引擎

```mermaid
flowchart LR
  subgraph WORLD["C:\\World（工作区）"]
    direction TB
    subgraph REPO["theword-git（唯一项目仓库）"]
      direction TB
      WALK["Blood 步行游戏（当前主线）<br/>view/walk/theword_walk.blood 2009 行<br/>view/assets 城市场景+角色+生物"]
      VIEW["Blood 观察者 theword_view（冻结）<br/>view/*.blood 约 1180 行"]
      RUST["Rust worldsim（冻结但测试绿）<br/>crates/{kernel,world,mind,llm,app,support}<br/>约 48k LOC / 985 测试"]
      DOCS["docs 规则/模块/报告/评审<br/>.cursor/skills/bones（已提交）"]
      RUNS["runs/* 模拟局（254 文件，已从工作区清理 / git 可恢复）<br/>worlds/ configs/"]
    end
    ENG["Bones 引擎（仓库外工具链）<br/>C:\\World\\bones-games-engine<br/>git 06a0471 / Bones 0.11.0 / Blood 0.0.28"]
    SYNC["games/theword_walk（同步副本，未跟踪）<br/>build/theword_walk.exe + 证据 png/log"]
    MCP["Bones MCP（58 工具）<br/>node tools/bones mcp"]
    CC["Command Code<br/>用户级 bones 技能 + bones MCP"]
  end

  WALK -->|"robocopy /E + Copy *.blood、scene"| SYNC
  WALK --> ENG
  VIEW --> ENG
  SYNC --> ENG
  RUST --> RUNS
  RUNS -->|"node view/sync-run.mjs"| VIEW
  DOCS -.规则/验收.-> WALK
  CC --> MCP
  MCP --> ENG
  ENG --> SYNC
```

要点：

1. **步行游戏与 Rust worldsim 在运行时是两条独立的线**。步行游戏是纯 Blood + Bones 引擎模块（`kit/scene/hero/dungeon/...`），不调用 `crates/` 里的 Rust；Rust 线产出 `runs/<局>`，再由 `view/sync-run.mjs` 喂给**冻结的观察者** `theword_view`。
2. **引擎不进本仓库**（MODULES B 组）。本仓库的 `view/` 是真源，`bones-games-engine/games/theword_walk` 是同步/构建/取证副本。
3. 资产分两层：**运行时子集**（`view/assets/city`、`souls-cast`、`creatures`、`kenney/wasteland`、`wasteland`、`fonts` + 城市场景）会同步进引擎副本；**加工车间** `view/assets/packs/`（约 7.95 GB，其中 hires-* 约 7.6 GB 未跟踪）不被城市场景直接引用，是下载来源、许可与 `_tools` 打包脚本所在地。

### 2.2 Rust 工作区依赖（实测 Cargo.toml）

```mermaid
flowchart TD
  APP["app 薄主干<br/>CLI 9 子命令 / runner / planner / wiring / rewind"]
  WORLD["world 世界推演<br/>mech/* + asm/* 五步回合"]
  MIND["mind 心智/人格/记忆"]
  LLM["llm 传输/熔断/缓存/录制"]
  K["kernel 契约/时钟/存储/PRNG/寻路"]
  SUP["support（仅 dev 测试支撑）"]

  APP --> WORLD
  APP --> MIND
  APP --> LLM
  APP --> K
  APP -.dev.-> SUP
  WORLD --> K
  MIND --> K
  LLM --> K
  K -.dev.-> SUP
  WORLD -.dev.-> SUP
  MIND -.dev.-> SUP
  LLM -.dev.-> SUP
```

注意 `mind` **不依赖** `world`：它通过自己的 `adapter` 只读 `material_pack`。`app` 是唯一装配全部 crate 的 trunk。

### 2.3 步行游戏运行时结构（按 104 个函数归并）

```mermaid
flowchart TD
  INPUT["输入：手柄 PAD_*（186 处）优先 + 键鼠后备<br/>pad_btn/pad_axis/stick_live/shape_stick"]
  FRAME["frame() 每帧 → Game.step()"]
  CAM["镜头：cam_at / keep_shot / cam_pull / cam_clear / cam_hit"]
  MOVE["移动：move_seen（相对镜头）+ 地形 terrain_hit"]
  LOCK["锁定：nearest_living / lock_target / face_lock"]
  HERO["玩家状态：hp/stam/poise、bag/equip、souls/flask、jump"]
  COMBAT["战斗 FSM：ready_act + buildup/strike/recover<br/>LIGHT_LANDS=0.22 / HEAVY_LANDS=0.34<br/>parry.open 时间窗、combo、try_hit、spend_stam"]
  FOE["敌人 AI：step_foes / foe_strike_player / push_foe_track"]
  BOSS["Boss：step_boss + windup/strike/recover + 半血 phase2"]
  CREATURE["生物：spawn_creatures/draw_creatures（狗/鸦/猫/鼠/狼人/森林怪/巨鼠）"]
  MAZE["地下：bury_maze + maze_extent（dungeon 配方 6 室/13 门/2 敌/4 箱/22 灯）"]
  FIRE["篝火：at_fire / level_cost / 休息复位"]
  HUD["hud()：地名钉/血耐架势/背包/装备/敌人计数/按键条"]
  ASSETS["资产：kit.Level.open(world_wasteland_city)、load_model、wear_souls、load_blade、load_creatures"]
  SOUND["声音：仅 5 个 k.sound（step/jump/roll/swing/hurt）"]

  INPUT --> FRAME
  FRAME --> MOVE --> CAM
  FRAME --> LOCK
  FRAME --> HERO
  FRAME --> COMBAT
  FRAME --> FOE
  FOE --> BOSS
  FRAME --> CREATURE
  FRAME --> MAZE
  FRAME --> FIRE
  COMBAT --> HERO
  FOE --> HERO
  BOSS --> HERO
  HERO --> HUD
  COMBAT --> HUD
  MAZE --> HUD
  ASSETS --> FRAME
  SOUND -.极少.-> FRAME
```

### 2.4 同步—构建—验收流（当前事实）

```mermaid
sequenceDiagram
  participant S as theword-git/view（真源）
  participant D as engine/games/theword_walk（副本）
  participant B as blood 0.0.28
  participant E as build/theword_walk.exe
  participant A as 截图/日志证据

  S->>D: *.blood 复制；scene 复制；六类资产 robocopy /E
  Note over D: 不要再用 Copy-Item 目录到已存在同名目录（会套 city\city）
  D->>B: blood check theword_walk.main
  B-->>D: ok: check
  D->>B: blood build --release -o build\theword_walk.exe
  B->>E: 新 exe（时间戳更新）
  E->>A: BONES_HEADLESS/FRAMES/SHOT 或 .script 实跑
  A-->>S: 主会话亲自打开 png / 读 log 验收
```

---

## 3. 完成度评估（按 MODULES.md 的 A–G，新增 H 建议）

> 百分比是**带证据的估计区间**，不是精确度量；"完成"指达到该模块自己写明的完成定义。

| 模块 | 状态 | 估计完成度 | 依据 / 缺口 |
| --- | --- | --- | --- |
| **B 引擎与工具链** | 可用 | **90%** | check/build/scene check/MCP/技能全通；仅 B2 等官方 LLVM 包是外部等待项 |
| **D 魂类步行（核心）** | 主线可玩切片 | **55–65%** | 战斗/弹反/Boss/RPG 第一圈/迷宫几何已通；迷宫内容、室内交互、落地/跳砍、实按手柄、握持、死亡结算缺 |
| **E 城市地图** | 大体完成、待换装 | **70%** | 尺度/路网/八地标/15 栋可进建筑/hires 立面/出生与 HUD 已验证；Kenney 路砖与 25 个 `city/kenney` 道具待替换，装饰件 floating/buried 与 decal 警告待清 |
| **F 资产库** | 基本成型 | **70%** | Rocketbox 角色、武器、生物、城市 hires、CC0 许可齐全；packs 加工车间缺统一 MANIFEST，5 个 decal `.mat` 缺，`pbr_textured_building`（约 391×408 m）未用 |
| **G 文档与交接** | 本次重整后较一致 | **80%** | HANDOVER 已按当天磁盘重写、评审已入库、路线图在审；`NEXT/CONTINUE/PLAN` 仍写着旧提交 `4196f04` 与旧 exe 03:17，批准后需统一 |
| **C 观察者（冻结）** | 实验存档 | **约 40%（不再推进）** | `theword_view` 能加载旧 `world_wasteland` 与 run 数据；其场景仍引用已删 commercial 楼（`bones check theword_walk` 报的 6 缺件来自这条冻结线，不是步行城错误） |
| **A Rust worldsim（冻结）** | 代码完整、测试绿、逻辑有已知缺陷 | **代码 75% / 正确性信心 50%** | 985 测试通过；但评审 FINAL 列了 9 个经源码复核的真实缺陷（见 5.6），且观察者/导演/本地 LLM 冻结 |
| **H 游戏外壳与表现（建议新增）** | 几乎未开始 | **10–15%** | 无标题/暂停/设置/结算界面、无存档、音频仅 5 个程序化音效钩子、无重生流程 |
| **I 工程化与发布（建议新增）** | 手工流程 | **20%** | 无 CI（无 `.github`）、手工同步、无安装包/发布脚本、仓库历史 3.9 GB、无自动验收任务 |

**总体判断**：作为"一个人 + 代理做的魂类垂直切片"，核心手感循环（走、锁、砍、弹、Boss、成长、下地宫）已经闭环且有证据，**明显超过灰盒**；但距离"内容完整、可从头玩到尾的小游戏"还差**内容填充 + 交互系统 + 游戏外壳 + 音频/存档**这四大块，以及城市换装的最后一公里。

---

## 4. 项目到底"缺什么模组/模块"

按"玩家可感知 → 系统支撑 → 工程"排序。每条都给文件边界，避免新开无边界模块。

### 4.1 玩法内容缺口（最影响"完整游戏"）

1. **通用交互系统（当前 `interact` 关键字为 0）**
   - 现状：没有统一的"靠近—提示—按键—执行"。篝火走 `at_fire`，门/箱/拾取各写各的或没有。
   - 需要：一个 `Interactable` 概念（位置、半径、提示文案、动作），每帧找最近可交互物，绑定键盘 `E`/手柄 `PAD_A` 之外的确认键（注意 A 已是翻滚，建议用 `PAD_X`?——X 是轻击；应复用"上下文确认"或新增键，需在键位表明确，避免和现有 14 条绑定冲突）。
   - 落点：`view/walk/theword_walk.blood`（新增 `Game.interact_*` 与 HUD 提示行）。

2. **迷宫敌人与箱子（MODULES D3，NEXT 第三步）**
   - 现状：`bury_maze` 已按 dungeon 配方生成 6 室/13 门/2 敌/4 箱/22 灯，日志写了 foes/chests，但**没有把它们刷成步行敌人，也没有可开的箱子**（`chest` 命中多为"胸口高度相机点"，无开箱函数）。
   - 需要：把配方里的 2 个 foe 点接到 `spawn_creatures`/`make_foe`；4 个 chest 点接第 1 条的交互系统，开箱给魂/药瓶/装备并写 `walk: chest ...` 日志；篝火复位时迷宫敌人/箱子一起复位。
   - 落点：仅 `view/walk/theword_walk.blood`；参照 `C:\World\refs\bones-world-map\isle-crypt-underground`、`bones-play-map\mechanics-combo-guard-pursuit`。

3. **室内玩法（MODULES E6→D4，NEXT 第四步）**
   - 现状：15 栋 `building` 可跨门洞进入，`haven_inn_e1` 有桌椅/楼梯/窗，但**室内没有篝火、拾取、敌人、NPC 或交互点**。
   - 需要：先只做灰港旅馆 `haven_inn_e1`：一个室内篝火或可拾取物 + 一句 HUD/日志；再复制到 2–3 栋。场景标记由 `02250879` 做，Blood 交互由 `3d5b04b8` 做，**同一时刻只一路改**。

4. **跳跃落地与跳砍（MODULES D3/D4，NEXT 第五、六步）**
   - 现状：跳跃最高约 1.06 m；源码 L1510 已有 `walk: jump land peak=...` 日志分支（03:23 最后一次编辑加入，**在本次 19:05 构建前从未编译/实跑验证**），但没有 `Hero.landing()` 落地反馈与大落地短硬直；没有跳砍（空中攻击分支缺失）。
   - 需要：先用无窗脚本触发一次跳跃，确认现有 land 日志与落地状态；再补落地硬直/音效/尘效；在 `ready_act`/攻击输入里加"空中 + 轻击 → jump attack"，写 `walk: jump attack`，落地收招。
   - 参照：`bones api kit.Hero.landing`、`bones-play-map\...\13_airmoves.blood`。

5. **死亡—结算—重生闭环（`respawn` 为 0，`death` 仅 4 处）**
   - 现状：玩家 hp 会降到 0，有 `player_death.sfx` 与 `Game.restart`，但没有明确的死亡画面、掉落/捡魂规则的完整闭环验证、重生点（篝火）流程。
   - 需要：死亡状态 + 结算文案/魂数 + "按确认在最后篝火重生"，复用 `Game.restart` 与篝火复位；掉魂/捡魂已有基础，要补"再死一次未捡魂丢失"的规则与日志。

6. **敌人/武器/成长的内容深度**
   - 现状：人形敌 3 种 + 狼人 Boss（2 招/2 阶段）+ 森林怪/巨鼠 + 4 种动物；武器实际 1 把大剑 + 盾，轻/重/连击；升级只加生命/耐力/力量。
   - 缺口（按优先级）：迷宫专属怪、1–2 种新武器或招式（直剑/长枪/法杖——法术明确不做）、Boss 第二招表扩充、NPC/商人/对话（当前无对话系统）、更多可拾取/消耗品。
   - 这些是"内容量"工作，应在系统（交互/掉落/存档）稳了之后批量做。

### 4.2 游戏外壳与表现缺口（建议新模块 H）

7. **标题/主菜单、暂停、设置（`menu/title_screen` 为 0，`settings` 仅 1 处）**：启动直接进游戏。需要标题屏（开始/继续/设置/退出）、暂停菜单、手柄/音量/画质/键位设置页。Bones 自带 `ui` 与手柄设置页（`k.pads_page()` 已每帧调用），优先用引擎 UI 件，不自造框架。
8. **音频接线（`audio` 为 0、`play_sfx` 为 0，仅 5 个 `k.sound` 描述性钩子）**：`view/assets/sounds/` 已有 11 个 `.sfx` 配方（campfire_loop、church_bell、door_creak、electric_hum、factory_loop、howling_wind、player_death、tavern_loop、ui_success、ui_tick、desert_wind_loop）与许可，但步行代码基本没接。需要：环境循环（城市风/工业区/篝火/室内）、战斗音（挥砍/命中/弹反/格挡/受伤/死亡）、UI 音、3D 距离与混音；先接已有 `.sfx`，不新增下载。
9. **存档/设置持久化（`save/persist/write_file` 为 0）**：当前进度只在内存。魂类切片至少需要：设置（音量/键位/画质）持久化 + 篝火存档（位置、属性、魂、背包、篝火状态、迷宫/箱子/敌人状态）。注意 Blood/引擎的文件 IO 与沙箱边界，先 `api`/`guide` 查推荐存档目录，不要直接写 `C:\World` 绝对路径。
10. **HUD/引导/可访问性**：缺新手引导/操作提示分页、锁定目标指示与 Boss 血条的最终打磨、字幕/色盲/字号等可访问性；小地图（`minimap` 0）**不一定要做**，魂类常用地标与指南针，建议先做指南针/目标标记而非小地图。

### 4.3 城市与资产缺口（E/F）

11. **Kenney 路与街具替换（E5）**：主路仍是放大 12 倍的 Kenney `city-kit-roads`，`city/kenney` 25 个 GLB 仍被引用；高精度包里已有路灯/消防栓/路障/井盖/车辆/卷帘等，但**没有成套路砖**。方案：用引擎路面/地材或高精度铺装替换主路，街具换 hires，换完再删 Kenney 文件（先引用核对）。
12. **场景卫生（E/F）**：29 warning + 2 note 主要是装饰件 floating/buried（如 `gap_mall_neon` 悬空 6.2 m、多个 `hires_*` 灯具/相机/空调悬空）与 decal：
    - 5 个 decal 材质缺失：`dirt/moss/poster/crack/water_stain.mat`；
    - 429 条 decal 配方缺 `color = ...`。
    修法二选一：给 decal 配方补 `color` 并提供/指向现有材质，或移除这些 decal 实体；悬空件按 scene check 给的 `fix: move ...` 数值落位或标 `tags=float/sunk`。目标：`scene check` 降到 0 warning（或只剩可解释 note）。
13. **资产清单与许可（F1/F4）**：未跟踪的 `packs/hires-*` 是来源车间，建议补一份 `view/assets/packs/MANIFEST.md`（包名、来源、许可、对应部署目录、是否可删），避免下次又被当成垃圾；`pbr_textured_building`（约 391×408 m）确认不摆就记录"保留源、不进城"。

### 4.4 工程化缺口（建议新模块 I）

14. **一键同步/构建/验收脚本**：`view/walk/sync-to-engine.ps1` **已创建并实测通过**（默认 robocopy 同步；`-Build` 跑 check+build；`-Verify -Frames N` 无窗截图冒烟；文件为 UTF-8 BOM 以兼容 Windows PowerShell 5.1）。后续如需可再加独立 `build-verify` 包装与 CI。
15. **CI 缺失（无 `.github`）**：可加一个 Windows 或跨平台 job：Rust `cargo fmt --check`、`clippy`、`test`；Blood 侧在有 Windows runner + Blood 工具链时跑 `blood check` 与 `scene check`。资产不上传，CI 只取源码与场景。
16. **仓库体积/历史**：整理前 `.git` 3.9 GB，含已删资产的历史提交与 `backup/assets-ab1964a` 分支。~~不建议重写历史~~ **已在 2027-01-01 由用户明确批准并在本地执行瘦身**（无 filter-repo/Python，采用 bundle 全量备份 + orphan 单根提交 + 删旧引用 + gc）。剩余风险只在**远端同步**：本地 main 与 GitHub 历史已无共同祖先，推送需 `git push --force-with-lease`（高风险、影响其他克隆/分支，必须用户再次明确批准）；本地独有资产分支已保存在 bundle，未推远端。
17. **文档一致性**：`settings/NEXT.md`、`CONTINUE.md`、`PLAN.md` 仍写 `4196f04`（那是 `mod/gaps-hires-assets` 分支尖，不是当前 main）与 exe 03:17；批准本路线图后，以 HANDOVER + 本文为准统一这三个文件，避免"多个互相矛盾的计划"。

### 4.5 Rust worldsim 线（A，冻结中，仅记录）

评审 `docs/review/20261231-runtime-review/FINAL.md` 的 9 个已复核缺陷（文件:行在该文）：

1. 新世界时钟不启动（`Clock::new(None,..)` + `advance(None)` 直接返回）。
2. 默认脚手架写 `world_chain: {}`，而 worldview 要字符串；装配 `.ok()` 吞错。
3. `rewind_to_turn` 不截断 `events.jsonl`/原子流/`state.json`/`cost.jsonl`，回退后状态与日志错位。
4. 半开熔断在非熔断错误后不清 `probe_in_flight`，可能永久 503 到重启。
5. 规划器接受全部经济模式，且交易对象是全部存活角色而非同格；产出/销毁在守恒等式两边同记。
6. 默认装配不写 `agent/{name}/persona`，`--evolve-persona` 空转。
7. 启动先拉推理进程后取租约；就绪只看 `/health` 不看 `loaded`。
8. 生成超时被抬到至少 600 s，配置 `timeout_s=30` 失效。
9. 截断 JSON 抢救可能把内层闭合对象当根回复。

另有一批较低优先级项（失败回滚不彻底、BDI 停滞判定、天气不进 Space、`judge.steps` 不校验、缓存键缺 seed 等，见 FINAL 第 77–91 行）。**建议本轮保持冻结**：它们属于另一条产品线，修起来要配 Rust 测试与可能的存档迁移，不应和步行游戏内容混在同一阶段。若用户要重启 A 线，按 5.6 的顺序单开阶段。

---

## 5. 已有部分怎么完善（具体做法，不重写）

总原则（来自 GOLDEN_RULES）：**先 `api`/`guide`/`check`，再改真源；一模块一分支；改完同步、编译、用当天截图/日志证伪；主会话亲自看证据。** 步行 Blood 只由 `3d5b04b8` 一路改，城市场景只由 `02250879` 一路改，同一文件同一时刻只给一路。

### 5.1 战斗 D3：在现有阶段机上扩展，不另起框架

- 现有钩子：`Game.ready_act`、`LIGHT_LANDS/HEAVY_LANDS`、`parry.open(logic.ticks(...))`、`Game.try_hit`、`Game.step_foes`、`Game.step_boss`、`combo` 计数、`Game.spend_stam`、`Game.max_poise`。
- 完善顺序：① 用脚本固定帧验证轻击/重击/弹反四态（成功/普通/早按/按住）与当前日志一致；② 把迷宫敌人接进 `make_foe`/`step_one_foe`，复用同一套受击/架势/死亡；③ 箱子与门走新交互系统；④ 跳砍与落地作为动作阶段的新分支，而不是新状态机。
- 伤害在出手帧结算（现有约定），不要在动画事件外提前结算。

### 5.2 城市 E5/E6：先换装、再清警告、后填室内

- 路面：先盘点 `packs/hires-urban`、`packs/hires-env` 与 `city/hires` 里可复用的铺装/路缘（用 `tools/bones assets` 与 `api`，不要先翻引擎源码）；没有成套路砖就用引擎地材/路面件，保持路宽 12 m、路口与 `z=48`/`x=±72` 坐标不变（HUD 地标钉依赖这些坐标）。
- 街具：路灯/消防栓/路障/井盖/车辆优先用已入库 hires；替换后跑引用核对，再删 `city/kenney` 与 Kenney road kit。
- 警告清理：按 scene check 输出逐条处理；悬空装饰用其给的 `fix: move ...`，有意悬空/埋地的加 `tags=float/sunk`；decal 先补 `color` 或移除。
- 室内：先在 `haven_inn_e1` 定义"门内区域 + 一个交互点"，验证跨门洞与室内镜头（`cut=0`，不要用会切墙的镜头参数），再批量复制。

### 5.3 资产 F：只补清单与卫生，不重新下载

- 给 `packs/` 写 MANIFEST（来源/许可/部署到哪/可否删）；新 GLB 继续遵守：内嵌贴图、≤2048、仅 `TEXCOORD_0`、无 Draco/meshopt/Basis、世界尺寸正确（Kenney 默认放大、Poly Haven `scale=1`，先量包围盒与原点）。
- 武器握持：现有 `left_grip`/`shield_pose`/`blade_pose_at` 与柄心约定（HeavySword 柄心在原点、+Y 沿刃、全长 2.10 m）。握持抛光必须**先量包围盒/柄心再改挂点**，并出侧视+背视证据；两轮无新测量就停（GOLDEN_RULES 已有此停手条件）。

### 5.4 音频 H2：接已有 `.sfx`，不引新资产

- 先 `api`/`guide` 查 Bones `mixer`/声音组件如何播放 `view/assets/sounds/*.sfx`（当前代码只有 `k.sound("step", ...)` 这类描述钩子）。
- 第一批：`player_death`、`ui_success/ui_tick`、`door_creak`、`church_bell`；第二批：`campfire_loop/desert_wind_loop/howling_wind_loop` 做区域环境循环；第三批：战斗音。注意循环音的进入/退出与距离衰减，避免和现有 `k.sound` 重复播放。

### 5.5 外壳 H1/H3：优先用引擎 UI 与存档能力

- 菜单/暂停/设置：用 Bones `ui` 模块与自带手柄页（已每帧 `k.pads_page()`）；标题屏只做"开始/继续/设置/退出"，不做复杂前端。
- 存档：先查引擎推荐的本地数据目录与 JSON/二进制 API；存档内容最小集 = 篝火位置、玩家属性/魂/药瓶、背包与装备、篝火休息状态、迷宫箱子/敌人/门状态、设置。存档版本号字段预留迁移。
- 死亡重生：复用 `Game.restart` 与篝火复位；明确"在最后篝火重生、掉落魂留在死亡点、再死丢失"的规则并写日志。

### 5.6 Rust A 线（若批准重启）

按 FINAL 的优先级与依赖排序，每项配一个回归测试：时钟（#1）→ 世界观装配（#2）→ 回滚截断（#3，涉及存储格式）→ 熔断（#4）→ 规划器权限（#5）→ 人格种子（#6）→ 启动/超时（#7/#8）→ JSON 抢救（#9）。每项独立分支、`cargo test -p <crate>` 与全量 `cargo test --workspace` 双验收；不要和 Blood 改动混提交。

---

## 6. 目标信息架构（整理后应保持的样子）

```text
C:\World\
├─ theword-git\                     # 唯一项目仓库（本仓库）
│  ├─ crates\                       # Rust worldsim（冻结，测试绿）
│  ├─ view\                         # Blood 真源
│  │  ├─ walk\theword_walk.blood    # 当前主线（2009 行）
│  │  ├─ *.blood                    # 冻结观察者 theword_view
│  │  ├─ assets\                    # 运行时资产 + packs 加工车间（本地大文件不入库）
│  │  ├─ sync-run.mjs               # runs → 观察者
│  │  └─ probe\                     # 小型探针（build 产物可删，源保留）
│  ├─ worlds\ configs\              # 世界包/配置（runs\ 模拟输出已在第二轮删除，git 可恢复）
│  ├─ vendor\                       # 离线 patch 依赖（4 个 Cargo.toml.orig 已删）
│  ├─ docs\                         # HANDOVER + MODULES + AGENTS + GOLDEN_RULES
│  │  ├─ review\20261231-runtime-review\   # 72 个评审文件（本次并入）
│  │  ├─ settings\                  # NEXT/CONTINUE/PLAN/PLAY（批准后统一）
│  │  └─ reports\<日期>\            # 时点报告 + 本路线图
│  └─ Cargo.toml / README.md
├─ bones-games-engine\              # 外部引擎工具链（不进仓库）
│  └─ games\theword_walk\           # 同步副本 + build\theword_walk.exe + 证据
├─ refs\                            # 参照项目（veloren/openmw/bones-*）
└─ （theword 旧副本/缓存/归档已清除；不再有 theword-upload/theword-target/theword-review）
```

Command Code 侧（机器级，不在仓库内）：

```text
C:\Users\12257\.commandcode\
├─ skills\bones\                    # 已安装（来自仓库 .cursor/skills/bones，33 文件）
└─ mcp.json                         # 已注册 bones stdio（58 工具，user 作用域）
```

---

## 7. 后续补完计划（待批准；批准后一阶段一验收）

> 派工严格按 `AGENTS.md`：步行 Blood → `3d5b04b8`；城市场景 → `02250879`；资产/清单 → `157b3ac7`/`99dabf31`/`dc20361d`；文档 → `235abcbc`/`368750c7`；原生验收 → `01c68f23`。主会话亲自看截图/日志。每阶段从最新 `main` 拉 `mod/<编号>-<短名>` 分支，完成定义达到再合回；不主动推送。

### 阶段 0 — 文档与事实收口（建议最先做，低风险）

- 范围：以 HANDOVER + 本文件为准，更新 `MODULES.md` D6 时间戳、`settings/NEXT.md`、`CONTINUE.md`、`PLAN.md` 里的旧提交 `4196f04`/旧 exe 03:17；在 NEXT 顶部标注"以 20270101 路线图为准"。
- 文件：`docs/MODULES.md`、`docs/settings/{NEXT,CONTINUE,PLAN}.md`、`docs/settings/PLAY.txt`（键位/时间戳）。
- 验收：文档内所有本地路径存在；`git diff` 仅文档；HANDOVER 索引链接全部有效。
- 派工：文档代理 + 主会话核对。

### 阶段 1 — 当前切片的脚本化回归与小修（不动玩法内容）

- 范围：① 用无窗脚本固定跑 出生站立/行走/奔跑/翻滚/轻击/重击/弹反/喝药/篝火/跳跃，产出当天日志与截图；② 验证 L1510 的 `walk: jump land` 是否真的触发；③ 修 5 个 decal `.mat` 与 429 条 color 警告（补 color/材质或移除 decal）；④ 处理 scene check 里最明显的悬空/埋地装饰（先 10 个，不追求一次清零）。
- 文件：`view/walk/theword_walk.blood`（仅当 land 分支有 bug）、`view/assets/world_wasteland_city.scene`（decal/装饰，由 `02250879` 改）。
- 验收：`blood check` + build + 一组命名证据；`scene check` 错误保持 0、warning 数下降；日志无 GLB 缺失。
- 依赖：无。

### 阶段 2 — E5 城市路面与街具换装（NEXT 第二步）

- 范围：主路/横路/车站广场去 Kenney 路砖剪影；街具换 hires；引用核对后删 Kenney 路与 `city/kenney` 未引用件。
- 文件：场景 + `view/assets/city/`、`kenney/`。
- 验收图：灰港出生街、南北主路、`z=48` 横路、车站广场；`scene check` 0 error、模型缺失 0；跨路行走镜头不丢角色。
- 派工：`02250879`；资产核对 `99dabf31`。

### 阶段 3 — D3 迷宫敌人 + 箱子 + 通用交互（NEXT 第三步，玩法价值最高）

- 范围：先做最小交互系统；迷宫 2 敌可锁定/打倒/掉魂；4 箱可开（药瓶/魂/装备）；篝火复位联动；地下 HUD 与出洞回地面。
- 文件：仅 `view/walk/theword_walk.blood`。
- 验收：地下遇敌图、锁定/打倒日志、开箱后背包或魂变化日志、出洞 `y` 回正；复位后敌人/箱子状态正确。
- 派工：`3d5b04b8`；参照 `bones-world-map\isle-crypt-underground`、`bones-play-map\mechanics-combo-guard-pursuit`。

### 阶段 4 — E6+D4 室内玩法（NEXT 第四步）

- 范围：`haven_inn_e1` 一个室内篝火或拾取 + 交互提示；再铺 2–3 栋；室内镜头与碰撞复核。
- 顺序：`02250879` 先标室内点/修碰撞 → 主会话验收跨门洞+室内图 → `3d5b04b8` 接玩法。
- 验收：室内交互图 + 日志；室外全景不能替代。

### 阶段 5 — 动作手感补完（NEXT 第五、六、八步）

- 范围：落地反馈/大落地硬直、跳砍、（可选）握持终轮（先测量再改，两轮无新证据即停）。
- 验收：落地瞬间图 + `walk: land`/硬直日志、空中挥砍图 + `walk: jump attack`；握持侧/背视图。

### 阶段 6 — H 游戏外壳：菜单/结算/音频/存档（新模块，建议在内容扩张前做）

- 范围（可拆 4 个小阶段，每个独立验收）：
  1. 标题 + 暂停 + 设置（音量/键位/画质）+ 死亡结算/篝火重生；
  2. 音频接线（先用现有 11 个 `.sfx`：UI/门/钟/死亡 → 区域环境循环 → 战斗音）；
  3. 设置持久化 + 篝火存档（含迷宫/箱子/敌人状态）；
  4. 引导/提示/指南针与目标标记（不做小地图，除非用户改主意）。
- 验收：开窗实按一遍完整流程（这步**必须用户在窗口前确认手柄/手感**，代理不能替代）；存档重开后状态一致；音频在对应事件可闻。

### 阶段 7 — 内容深度与发布（按需）

- 范围：迷宫专属怪、1–2 种新武器/招式、Boss 招式表扩充、NPC/商人/对话、更多室内与拾取；一键 `sync-to-engine.ps1`/`build-verify.ps1`；Windows 打包（参考引擎 `tools/pack-windows.mjs`，SDL3/wgpu dll 随包）；可选 CI。
- 验收：一次干净目录的打包可双击运行；新内容各有图/日志。

### 阶段 R — Rust worldsim 缺陷（冻结线，需用户单独点名）

- 按 5.6 顺序，一缺陷一测试一提交；不与阶段 1–7 混合。

### 建议的最小执行顺序（如果只做最重要的）

**阶段 0 → 1 → 3（迷宫敌人/箱子/交互）→ 6.1+6.3（结算重生+存档）→ 2（城市换装）→ 4（室内）→ 5（动作）→ 6.2（音频）→ 7。**
理由：交互系统和迷宫内容是当前"能看不能玩"的最大缺口；结算/存档决定它像不像一个游戏；城市换装主要是视觉收尾，可与内容并行但不要阻塞玩法。

---

## 8. 待用户审核/决策点

1. **批准路线图与阶段顺序吗？** 特别是：先补"迷宫+交互+外壳/存档"，还是先按旧 NEXT 做"城市换装"。本文建议前者（玩法缺口优先）。
2. **H（菜单/音频/存档）与 I（脚本/CI/打包）是否纳入本轮计划？** 它们在 MODULES A–G 之外，属于新增模块编号，需要你点头。
3. **Rust worldsim 的 9 个缺陷（阶段 R）**：保持冻结只记录，还是批准单开修复阶段？
4. **提交策略**：当前工作区含 3 个修改、约 267 个已跟踪文件删除（`runs/`、`view/assets/run/`、`.orig`）、以及未跟踪的 HANDOVER/评审/路线图。是否要我按**明确文件名单**（文档 + 评审 + 该删的运行产物，绝不 `git add -A`，不含资产/缓存/`.cursor/mcp.json`）提交一个 commit？推送仍等你明确要求。
5. **仓库历史瘦身（3.9 GB `.git`）——本地已完成，待决定是否推远端**：已做本地瘦身（根提交 `8c6d342`，`.git` 0.09 GB，旧历史 bundle 备份）。**不要在未确认前 force-push**；若要让 GitHub 也瘦身，需用户明确批准后 `git push --force-with-lease origin main`，并协调其他克隆重新克隆；`backup/assets-ab1964a` 资产分支不要推。仅本地使用则无需任何推送。
6. **新技能/MCP 生效**：需要新开一个 Command Code 会话；当前会话我已用 CLI/探针验证安装正确。
7. **一键同步脚本**：已完成 `view/walk/sync-to-engine.ps1` 并验证（同步 + `-Build` 编译通过）；无需再批准。

---

## 附：本次整理删除/移动台账（可追溯）

- 移出主仓库到归档（后经用户同意删除归档）：`C:\World\theword`（旧代码副本 238 文件，无独有路径）、`C:\World\theword-target`（旧 cargo 缓存 762 MB）、11 个根 `*_snapshot`（约 30 MB）、`theword-metadata.json`/`theword-clippy.txt`/`bones-tree.json`、`theword-review`（72 文件，已先复制进 `docs/review/`）、引擎副本六处嵌套资产（约 1.15 GB，`city\city` 等）。
- 直接清理的可再生成内容：`theword-git\target`（cargo clean，23.0 GiB）、`theword-git\view\build`（约 20 MB）、`theword-git\view\probe\build`（约 91 MB，源与资产 12 个跟踪文件保留）、20 个 `crates/**/ks-txn-marker-chk-*`。
- 移除的 git 工作树：`C:\World\theword-upload`（linked worktree，分支与远端提交保留）。
- 第二轮另删（含已跟踪，仅删工作区、未提交）：`runs/` 254 文件（25.4 MB）、`view/assets/run/` 9 文件（2.2 MB）、4 个 `vendor/**/Cargo.toml.orig`、`.agents/` 33 文件、packs 的 `_dl/_probe/adopt` 约 906 MB、根目录引擎 zip 192 MB、`setup-installers` 探针/断点文件 69.7 MB。
- 未删：`worlds/`、`configs/`、`vendor/` 源、`docs/`、全部源模型/许可（`.fbx/.blend/.obj/.gltf/.glb/.png/.ttf` 是资产源不是垃圾）、`packs/_tools` 与未跟踪 hires 源包、引擎 `build/theword_walk_*` 证据（947 项，被报告引用）、`backup/assets-ab1964a` 分支。被删的 `runs/`、`view/assets/run/`、`.orig` 仍在 git HEAD：`git checkout HEAD -- runs view/assets/run vendor`。
