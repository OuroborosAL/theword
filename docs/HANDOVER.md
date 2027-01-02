> ⚡ **新代理第一动作（读到本文件第一行就执行）**：立即加载 **Bones 引擎技能**——技能列表有 `bones` 就激活；没有就直接读 `C:\World\theword-git\.cursor\skills\bones\SKILL.md`（按需读其 `references/`），有 `mcp__bones__*` 工具优先用 MCP（58 个），否则用 CLI `node C:\World\bones-games-engine\tools\bones ...`。**先 `guide/api/check`，不要先翻引擎 `engine/`、`library/` 源码。** 加载完再读本文件第 1 节，然后读已批准的执行计划 `docs\reports\20270101\EXECUTION-PLAN-APPROVED.md`（仓库内可读副本；Command Code 计划原文在 `C:\Users\12257\.commandcode\plans\theword-roadmap-execution.md`），从阶段 0 开始逐阶段执行。

# 交接书 · theword（新会话作战手册）

- 作品定位（**用户 2027-01-01 明确，最高优先级**）：标签 **黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情**；设定为**高科技文明在末日之后的黑暗奇幻世界**，美术目标是精致高模、真实建筑、机械生物、怪兽、龙等。
- 重构：**2027-01-01 20:50（UTC+8）**，按用户要求完整结构化重写。读者：**新开会话的主会话代理**（本会话装的 bones 技能/MCP 需新会话才进入工具表）。
- 增补：**2027-01-01 晚**追加“新会话直接开工”交接（第 0 节已批准决策 + 执行计划路径 + MCP 加载原因说明）；本文件已被 git 跟踪（提交 `3d78357`）。
- 进度更新（**2027-01-02 13:55 核对**）：阶段 0（文档收口，`bf4b166`）、阶段 1（`d7d80fc`）、阶段 3（`58942ff`）、阶段 6.1/6.3（`efd5487`）、阶段 2（E5 城市换装，`a0cb9b0`）、阶段 4（E6+D4 室内玩法，`1d33f99`）、阶段 5（`f2ac576`）、阶段 6.2（音频接线，`d4109f8`）已合并并推送；阶段 7（内容深度与发布：`mod/7-content-pack`）完成并验收——新武器 Short Sword / Claymore、迷宫怪 VampireBat / SwampLimule / Gargoyle、Boss 新招 `sweep`、商人 NPC、`build-verify.ps1`、`package-win.ps1`（`build/release/TheWord-windows-x64.zip` 912 MB）；证据 `build\theword_walk_stage7*.png/.log`。资产高模调研已下载至 `view/assets/packs/darkfantasy-hires/`（未跟踪）。文档定位已按用户标签统一（黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情）。
- 本文件是唯一入口。规则细节以 [`GOLDEN_RULES.md`](GOLDEN_RULES.md) 为准，模块边界以 [`MODULES.md`](MODULES.md) 为准，派工名册以 [`AGENTS.md`](AGENTS.md) 为准，阶段计划以 [`reports/20270101/PROJECT-AUDIT-ROADMAP.md`](reports/20270101/PROJECT-AUDIT-ROADMAP.md) 为准；**当前执行计划（已批准）在 [`reports/20270101/EXECUTION-PLAN-APPROVED.md`](reports/20270101/EXECUTION-PLAN-APPROVED.md)**（Command Code 计划原文在 `C:\Users\12257\.commandcode\plans\theword-roadmap-execution.md`）。
- 结论均有当天磁盘/命令/截图日志支撑；旧文档与本文件冲突时，**以本文件 + 当天 `git`/磁盘为准**，并顺手修正旧文档。

---

## 0. 新会话开工指令（已获用户批准，直接按计划执行）

```text
读 C:\World\theword-git\docs\HANDOVER.md，严格按第 0 行先加载 bones 技能，
再读执行计划 C:\World\theword-git\docs\reports\20270101\EXECUTION-PLAN-APPROVED.md。
用户已批准：按推荐顺序从阶段 0 开始逐阶段执行，不再等待逐项确认。
先复述当前目标、模块边界和验收证据，再按第 2 节派子代理。
```

用户 2027-01-01 晚已确认的 4 条决策（新会话直接遵守，不再追问）：

1. **逐阶段顺序**：阶段 0 文档收口 → 1 脚本回归+清 decal/悬空警告 → 3 交互系统+迷宫敌人箱子 → 6.1 外壳/死亡重生 → 6.3 存档 → 2 城市换装 → 4 室内 → 5 落地/跳砍/握持 → 6.2 音频 → 7 内容与打包。**每阶段完成定义达到并验收通过后才进下一阶段**；细则、文件边界、参照目录与验收标准见执行计划。
2. **提交与推送**：允许本会话本地提交到 `main` 并推送。每阶段从最新 `main` 拉 `mod/<编号>-<短名>`，验收通过后合并回 `main` 再提交（明确路径暂存，绝不 `git add -A`；提交信息末尾加 `Co-authored-by: CommandCodeBot <noreply@commandcode.ai>`）。瘦身后本地与远端历史无共同祖先，普通 `git push` 会被拒时，先把 branch/commit/diff 列给用户确认，再 `git push --force-with-lease origin main`；**`backup/assets-ab1964a` 永不推送**。
3. **子代理模型**：统一用配置默认 `deepseek/deepseek-v4.1-flash`（`feature-model:subagents`），不覆盖 `model` 参数。
4. **子代理持久规则（永久遵守）**：每一个子代理专门负责一类任务；当要开启新的一类任务时才启用新的子代理或实现模型，否则**持久复用同一个子代理**（同一文件同一时刻只给一路）。这是用户 2027-01-01 指定的永久规则，不得违反。

新会话先确认：`/skills` 能看到 `bones`、`/mcp` 里 `bones` 为 connected（58 工具、`mcp__bones__*`）。任一缺失：技能用上面的 SKILL.md 兜底，MCP 用第 3.4 节 CLI 兜底，**不阻塞开工**（原因与重注册命令见第 1.4 节）。

---

## 1. 项目是什么 · 当前事实（2027-01-01 20:50 核对）

### 1.1 一句话

`C:\World\theword-git` 是**唯一完整项目仓库**，内含三条线：

1. **Blood 魂类步行游戏 `theword_walk`（当前唯一主线，活跃）**：`view/walk/theword_walk.blood`（2009 行 / 104 函数）+ `view/assets/world_wasteland_city.scene`（745 entity）。
   **作品定位（用户 2027-01-01 明确）**：标签是 **黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情**。
   设定是一个**高科技文明在末日之后的黑暗奇幻世界**——不是纯赛博朋克都市；旧文档里“赛博朋克都市废土”只是城市街区的表层景观，整体气质是黑暗奇幻魂类 ARPG（日系游戏/剧情）。
   美术追求：精致高模、真实建筑与机械生物、怪兽、龙，及其他符合该设定的物件。
2. **Rust 世界模拟 worldsim（冻结，但 985 测试全绿）**：`crates/{kernel,world,mind,llm,app,support}` 约 4.8 万行；观察者/导演/本地 LLM 一并冻结。
3. **Blood 观察者 `theword_view`（冻结实验）**：`view/*.blood`（约 1180 行），读 worldsim 的 run 数据；其旧场景缺 commercial 楼是已知冻结问题，**不要修**。

**Bones 引擎是仓库外工具链，不进本仓库**：`C:\World\bones-games-engine`（git `06a0471`，Bones **0.11.0**，标签 v0.11.0）。真源在 `theword-git\view`，运行/构建副本在 `bones-games-engine\games\theword_walk`，exe 与证据在 `bones-games-engine\build\`。

### 1.2 工具链版本（已验证）

| 工具 | 版本 / 路径 |
| --- | --- |
| Blood | **0.0.30**，`C:\Users\12257\AppData\Local\Blood\toolchains\v0.0.30\bin\blood.exe`（用户 PATH 已指向；`BLOOD_TOOLCHAIN=0.0.30`、`BLOOD_STD_STORE` 指向 v0.0.30 std-store）。2027-01-02 由 0.0.28 升级；`workspace.blood` 钉版已同步为 0.0.30，`package.lock` 5 个依赖已 `blood pkg update` 到 `refs/tags/v0.0.30` |
| Bones 引擎 | 0.11.0 / `06a0471`，`C:\World\bones-games-engine` |
| Node | v26.15.1（MCP 用 `node tools/bones mcp`） |
| Rust | cargo/rustc 1.101.0（Rust 线冻结，仅回归用） |
| C 编译器 | MSYS2 UCRT64 Clang 23.1.8（`C:\msys64\ucrt64\bin`），完整环境变量见 `.cursor/mcp.json` |
| 网络 | GitHub HTTPS 会连接重置；**SSH 443 可用**：`ssh://git@ssh.github.com:443/OuroborosAL/theword.git`（theword 与 engine 的 origin 都已切） |

### 1.3 Git 历史瘦身结果（避免新会话误判）

- 2027-01-01 晚按用户明确指令完成**本地历史瘦身**：旧 11 个分支与全部历史压缩为**单一根提交 `8c6d342`**（`slim: single-commit snapshot ...`）；随后普通提交 `3d78357 docs: restructure HANDOVER as the new-session handoff and record history slim` 把本交接书重构纳入跟踪，再有 `b1f16ec docs: handover for new-session start with approved execution plan`（2027-01-01 21:32:51 +0800）把「新会话直接开工」交接与 `docs/reports/20270101/EXECUTION-PLAN-APPROVED.md` 纳入跟踪。**最新提交 `b1f16ec`（基于 `3d78357`，根提交 `8c6d342`）**，当前 `main` 与 `mod/0-docs-sync` 都停在 `b1f16ec`，**无 upstream 跟踪**。最新哈希以 `git log --oneline` 为准。
- 瘦身後 **`.git` 仅约 0.09 GB**（pack 91 MB / 2130 对象；瘦身前 3.94 GB，其中 3.54 GiB 是松散资产对象）。
- **旧全历史完整备份**：`C:\World\theword-full-history-20270101.bundle`（**3.07 GB，16 个 ref，`git bundle verify` 通过**），含 main、所有 `mod/*`、`upload/*`、本地独有的 `backup/assets-ab1964a` 资产分支、远端跟踪与 HEAD。
  - 恢复整段：`git clone C:\World\theword-full-history-20270101.bundle theword-restored`；或在本仓 `git fetch <bundle> 'refs/heads/*:refs/heads/old/*'`。
- 当前本地分支**只有 `main` 与阶段 0 的 `mod/0-docs-sync`**（同在 `b1f16ec`）；三个 remote 配置保留（`origin`、`github-ssh`、`github-ssh-443`，均指向 `OuroborosAL/theword`），远端跟踪引用已在 gc 前清除（下次 fetch 重建）；`main` 暂无 upstream 跟踪。
- **本地 main 与 GitHub 旧历史无共同祖先，没有 force-push。** 推送红线见 5.4。
- 工作区：`main` 上**被跟踪文件 0 改动**（2027-01-01 晚交接书增补与 `docs/reports/20270101/EXECUTION-PLAN-APPROVED.md` 已在 `b1f16ec` 中提交；旧提交 `27de07f` 不在当前历史上，只是遗留的悬空对象）；约 50 个未跟踪项全是本地大资产与 `.cursor/mcp.json`（本就不该提交，见 5.2）。
- **阶段 0 文档收口改动**（`docs/MODULES.md`、`docs/settings/{NEXT,CONTINUE,PLAN}.md`、`docs/settings/PLAY.txt`、`docs/HANDOVER.md`）在分支 `mod/0-docs-sync` 的未提交工作区（2027-01-01 21:35 核对：被跟踪文件仅这 6 个被修改）；已把旧提交 `4196f04`、旧 exe 时间戳 `2027-01-01 03:17:24` / `2026-12-31 17:47:02` 统一到当前 `main` @ `b1f16ec` 与 exe `2027-01-01 20:41:24`。
- 本仓 git 身份已设为仓库局部 `OuroborosAL <26377331+OuroborosAL@users.noreply.github.com>`（未动全局）。

### 1.4 技能与 MCP 安装事实

- 仓库内技能真源：`.cursor/skills/bones/`（33 文件，**已被 git 跟踪**；`SKILL.md` + 24 个 `references/*.md` + `game.mjs`/`answers.test.mjs`/`reading.md`）。
- Command Code 用户级技能：`C:\Users\12257\.commandcode\skills\bones\`（从仓库版复制，33 文件），`cmdc skills list` 可见全局 `bones`。
- Command Code 用户级 MCP：`C:\Users\12257\.commandcode\mcp.json` 注册 `bones`（stdio / user，命令 `node C:\World\bones-games-engine\tools\bones mcp`，环境变量与 `.cursor/mcp.json` 一致）；握手返回 `bones 0.11.0`、**58 个工具**，任意 cwd 可启动。
- **旧会话工具表启动时已固定，看不到新装的 bones；新会话才生效。** 不生效时：读仓库 SKILL.md + 用第 3.4 节 CLI，等价完成。
- **为什么旧会话里没有 `mcp__bones__*`（2027-01-01 晚已查明）**：bones MCP 确实存在（引擎 README 的 “Use it with your agent” 写明 `tools/bones mcp`，本地 `tools/bones` 第 2 行注释也写明；`.cursor/mcp.json` 与用户级 `~/.commandcode/mcp.json` 都有定义）。Command Code 只在**会话启动时**连接 MCP 并固定工具表，且只读 user scope `~/.commandcode/mcp.json`、project scope `<root>/.mcp.json`、local scope `~/.commandcode/projects/<slug>/mcp.json`，**不读 `.cursor/mcp.json`**；旧会话启动早于加载。新会话启动后应直接可用；缺失时先 `cmdc mcp list` / `cmdc mcp get bones` 核对，会话内 `/mcp` 看连接状态，重注册命令：`cmd mcp add bones -- node C:\World\bones-games-engine\tools\bones mcp`（可加 `--scope user`）。
- **工具注意**：准备会话里 `grep` 工具对确实存在的字符串（如 `namespace`、`bury_maze`）也返回 0 匹配，是工具缺陷。不要仅凭 grep “无匹配”下“不存在”的结论；改用 `read_file` 或 PowerShell `Select-String` 复核。

---

## 2. 主会话工作模式：只派单 · 集成 · 验收（玩法/场景实现交子代理）

> 用户明确要求：**主会话的实现任务派给子代理**。主会话自己只做：读现状、拆模块、写派单、同步、编译、**亲自验收证据**、更新文档、在用户授权时提交。

> **永久规则（用户 2027-01-01 指定）**：每一个子代理专门负责一类任务。当要开启新的一类任务时才启用新的子代理或实现模型；否则**持久使用那同一个子代理**（`agent` 工具 `run_in_background: true` 启动，后续续派消息复用同一子代理，不重开新代理）。同一文件同一时刻只给一路。默认子代理模型 `deepseek/deepseek-v4.1-flash`，不覆盖 `model` 参数。具体派单分工（文档 / 步行 Blood / 城市场景 / 资产）见执行计划第 1 节。

### 2.1 派单四要素（缺一不派）

每张派工单必须写清四块（AGENTS.md 派工规矩 7、8）：

1. **引擎技能（怎么干）**：要求子代理先读 `.cursor/skills/bones/SKILL.md`，改前用 `node tools/bones guide|api|check`（或 `mcp__bones__*`），**不先翻 `engine/`、`library/` 源码**；遵守第 6 节 Blood/资产规范。
2. **参考目录（照什么做）**：给**绝对路径**——`C:\World\refs\` 对应专题 + 项目内参照文件（具体到文件/子目录）；先读该专题 `INDEX.md`/`GAPS.md`/`README.md`。
3. **任务目标 + 模块编号 + 文件边界（改哪里）**：引用 MODULES 编号（D/E/F/G…），明确**只允许改哪些文件**；同一文件同一时刻只给一路代理。
4. **验收（怎么算完成）**：要跑的命令 + **必须产出的证据**——命名截图（主会话亲自打开）、日志关键行、数值/计数、`blood check`/`scene check` 结果。**子代理自述“完成/看见/握住”不算通过。**

### 2.2 固定名册（只从 AGENTS.md 挑，不新开）

| 领域 | 代理 ID | 文件边界 |
| --- | --- | --- |
| 步行 Blood（战斗/动作/RPG/迷宫逻辑/交互） | `3d5b04b8-2a50-4a15-8e29-168bd2f0e7a6`（`3d5b04b8`） | 只改 `view/walk/` |
| 城市场景/建筑/道路/地标/室内几何 | `02250879-9b97-492c-b82c-ac9555cec0db`（`02250879`） | 只改 `world_wasteland_city.scene` 与 `view/assets/city/` |
| 资产调研/下载/清单/清理 | `157b3ac7`、`99dabf31`、`ecd28144` | `view/assets/packs/`、`city/`、引用核对 |
| 角色/武器 adopt 与握持网格 | `dc20361d` | `souls-cast`、角色 GLB/挂点 |
| 文档/计划/PLAY/总结 | `235abcbc`、`368750c7`、`d3031259`（提交推送需用户发话） | `docs/` |
| Windows 原生验收/工具链 | `01c68f23` | 构建、截图、日志、环境 |
| Rust worldsim / 观察者 / 导演 / 本地 LLM | `57f49bfa`、`557c0048`、`40919dce`、`f98833fd`、`ada737c3`、`bedc1b8e`、`36b6ba87` | **全部冻结，用户重新点名前不派** |

### 2.3 派单消息模板（复制改括号）

```text
【模块】D3 迷宫敌人+箱子（只改 view/walk/theword_walk.blood，别动场景）
【引擎技能】先读 C:\World\theword-git\.cursor\skills\bones\SKILL.md；
  用 node C:\World\bones-games-engine\tools\bones api/guide/check，不要翻引擎源码。
【参考目录】
  - C:\World\refs\bones-world-map\isle-crypt-underground（先读 README.md、src/）
  - C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit
  - 项目内：view/walk/theword_walk.blood 的 bury_maze / spawn_creatures / make_foe
【目标】把 dungeon 配方 2 个 foe 刷成可锁定/打倒/掉魂敌人；4 个 chest 可开（魂/药瓶），
  篝火复位一起复位；写 walk: maze foe/chest 日志。
【验收】blood check 通过；sync-to-engine.ps1 -Build；无窗走到地下，
  产出 地下遇敌.png、开箱.log（含 chest 与背包/魂变化行）、出洞 y 回正日志。
  主会话亲自打开截图和日志，自述通过无效。
```

### 2.4 主会话集成闭环（每张单回收后）

1. `git status` + diff 核对**没有越界文件**。
2. 一键同步：`powershell -ExecutionPolicy Bypass -File view\walk\sync-to-engine.ps1 -Build`。
3. 要画面/行为证据加 `-Verify -Frames N`，或按 `view/walk/README.md` 无窗/脚本跑。
4. **亲自打开 PNG、读关键日志**；不达标按同一参考/目标退回，不另起空转。
5. 达标后更新 MODULES 现状 / 当天报告 / 本交接书“当前事实”；**提交只在用户明确要求时**，按 5.3 明确路径暂存。

---

## 3. 环境与常用命令（均已验证）

### 3.1 一键同步脚本（首选）

`view/walk/sync-to-engine.ps1`（**UTF-8 BOM**，兼容 Windows PowerShell 5.1；用编辑器改它要保留 BOM，否则中文被按 GBK 误读导致解析错误）。

```powershell
# 只同步 Blood + 场景 + 六类资产（robocopy /E，幂等，不产生 X\X 嵌套）
powershell -ExecutionPolicy Bypass -File C:\World\theword-git\view\walk\sync-to-engine.ps1
# 同步 + blood check + release build
powershell -ExecutionPolicy Bypass -File ...\sync-to-engine.ps1 -Build
# 再做 120 帧无窗冒烟，产出带时间戳 png/log 到引擎 build\
powershell -ExecutionPolicy Bypass -File ...\sync-to-engine.ps1 -Build -Verify -Frames 120
```

参数：`-Engine <path>`（默认 `C:\World\bones-games-engine`）、`-GameName theword_walk`、`-Build`、`-Verify`、`-Frames 120`。

### 3.2 手动同步（脚本失效时的权威命令）

见 [`view/walk/README.md`](../view/walk/README.md)。要点：`*.blood`、`.scene` 用 `Copy-Item`；**目录合并必须 `robocopy <src> <dst> /E` 或复制 `<dir>\*`**，不要 `Copy-Item <目录> <已存在同名目录> -Recurse`（会套出 `city\city`，本轮清过约 1.15GB）。

### 3.3 构建 / 检查 / 无窗验收（在引擎目录）

```powershell
cd C:\World\bones-games-engine
blood check theword_walk.main
blood build theword_walk.main --release -o build\theword_walk.exe
node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene
# 无窗截图（日志走 stderr，重定向到文件可避免控制台中文乱码）
$env:BONES_HEADLESS="1"; $env:BONES_FRAMES="120"
$env:BONES_SHOT="C:\World\bones-games-engine\build\shot.png"
.\build\theword_walk.exe 2> build\shot.log
```

基线：场景检查 **0 errors, 29 warnings, 2 notes**；`blood check/build` 退出 0。

### 3.4 Bones CLI / MCP 兜底

- MCP 58 工具分组：帮助 `api docs guide list new review`；质量 `check test lint build go preflight`；运行 `run play playtest screenshot sheet look compare stop status log profile record state set call time players`；世界 `terrain town pieces level world scene seq character`；资产 `assets model sculpt mat sprite style sound vfx video font words`；功能 `ui feature mod organ graft team join puppet phone pack`。
- 无 MCP 时等价 CLI：`node C:\World\bones-games-engine\tools\bones <tool> ...`（引擎目录执行），如 `node tools/bones guide --game theword_walk "跳跃落地"`、`node tools/bones api kit.Hero.landing`。
- Rust 回归（仅用户重启 A 线）：`cargo test --workspace --no-fail-fast`（清理前基线 **985 passed / 0 failed / 2 ignored**；`target/` 已删，首次全量重编）。

### 3.5 关键路径

- 步行真源：`C:\World\theword-git\view\walk\theword_walk.blood`（+ `package.blood`/`start.blood`）。
- 城市场景：`C:\World\theword-git\view\assets\world_wasteland_city.scene`。
- 引擎副本：`C:\World\bones-games-engine\games\theword_walk\`；exe/证据：`C:\World\bones-games-engine\build\`（947 个 `theword_walk_*` 证据，被报告引用，**勿删**）。
- 参照库：`C:\World\refs\`（`veloren-map`、`openmw-map`、`bones-play-map`、`bones-world-map`，另有原仓 `veloren`/`openmw`）。
- 临时产物放会话 scratchpad，不写进仓库或 `C:\World` 根。

---

## 4. 当前进度 · 缺口 · 下一步（细节看路线图）

### 4.1 已验证能跑（2027-01-01）

灰港出生 `(0,92)`、第三人称镜头与贴墙让位、15 栋可进建筑（几何）、轻/重挥砍 buildup/strike/recover、连击、弹反（完美/普通/早按失败/按住格挡）、狼人 Boss 两招两阶段、狗/鸦/猫/鼠 + 狼人/森林怪/巨鼠、地下 6 室迷宫（最低 `y=-5.9848`）、耐力/架势/魂/药瓶/篝火/背包/装备第一圈。最新证据：引擎 `build\theword_walk_reorg_verify.png/.log`（300 帧）与 `theword_walk_postclean.png/.log`（120 帧，清理后回归）。

### 4.2 仍缺（按玩法价值排序，方案见路线图第 4、7 节）

1. ~~**通用交互系统（`interact` 关键字为 0）**：门/箱/拾取/篝火统一“靠近-提示-按键-执行”。~~ **已在阶段 3 完成**：`Interactable` 结构 + `interact` 键（键盘 G / 手柄十字键下），靠近显示提示，按 G 执行；篝火与 4 个迷宫箱子都走该交互。
2. ~~**迷宫敌人 + 箱子落地**：`bury_maze` 已生成 2 敌/4 箱数据，但没刷成可打敌人、箱子没开箱函数。~~ **已在阶段 3 完成**：迷宫 2 敌可锁定/打倒/掉魂；4 箱可开（魂/药瓶/装备），篝火复位联动；证据 `build\theword_walk_stage3.log`（`maze foe 0 at`, `lock on maze foe 6`, `foe 6 down`, `chest open i=2 reward=souls`, `maze reset ... reopened=2`）。
3. ~~**死亡—结算—篝火重生闭环**（`respawn` 为 0）。~~ **已在阶段 6.1 完成**：死亡显示结算页（你已倒下 / 掉落的魂 / 坐标 / 按 Enter 在最后点燃的篝火重生），确认后 `walk: respawn at bonfire ...`；掉魂/捡魂/再死丢失有日志（`walk: lost unrecovered souls`、`walk: recovered souls`）。
4. **存档/设置持久化、标题/暂停/设置菜单、音频接线**：**全部已在阶段 6.1/6.3/6.2 完成**——标题（开始/继续/重开/退出/设置）、暂停（继续/退出游戏/重开/设置/退出）、设置页（音量/键位/画质）、`logic.save/load` 存档（`walk` 与 `walk_settings` 两个槽，版本 1）、**11 个 `.sfx` 全部接线**（`walk: sfx taught total=11 of 11`）：第一批事件音（`player_death`、`ui_success`、`ui_tick`、`door_creak`、`church_bell`）、第二批区域循环（`campfire_loop`、`desert_wind_loop`、`howling_wind_loop`、`factory_loop`、`electric_hum_loop`、`tavern_loop`，进入/退出与距离衰减）、第三批战斗音（命中/击杀/弹反/格挡/受伤）；证据 `build\theword_walk_stage6_*.log/.png`、`build\theword_walk_stage62*.log/.png`。声卡可闻性需用户开窗确认。
5. ~~**城市换装 E5**：主路仍是 Kenney road kit（scale 12），`city/kenney` 25 个 GLB 待替换。~~ **已在阶段 2 完成**：主路/横路/交叉口/桥换成程序化路面模型 `city/road_{pave,cross,bridge,cone}.txt`，街具/车辆换成 `city/hires`、`city/cyber`、`city/postapo`、`city/clutter`、`city/vehicles`；场景内 `kenney/` 与 `city/kenney/` 引用为 0；38 个未引用 Kenney 文件已删（2,742,309 字节）。原 29 warning（floating/buried）已在阶段 1 降到 12 warnings（全 overlap）；5 个 decal `.mat` 已补入 `view/assets/*.mat`。**画风/建模与目标（黑暗奇幻高模）仍有差距**：高模素材已在 `view/assets/packs/darkfantasy-hires/`（51 项，MANIFEST 在包内）待进一步接入（阶段 7）。
6. ~~**室内玩法 E6→D4**：15 栋能进门，但只有桌椅，没有室内篝火/拾取/敌人/NPC。~~ **已在阶段 4 完成**：场景新增 5 个 `indoor_*` 点位（4 个室内篝火：灰港旅馆、中站旅馆、48 号路旅馆、铁匠铺；1 个灰港旅馆药瓶拾取），步行用 `g.level.find()` 接入交互系统（G / 十字键下），`walk: indoor rest spot=...`、`walk: pickup flask ...` 日志，证据 `build\theword_walk_stage4.png/.log`、`_pickup`、`_smith`；室内篝火暂不改变灰港 (0,88) 的重生点/升级点。
7. ~~**动作收尾**：跳跃落地、跳砍、握持终轮。~~ **已在阶段 5 完成**：落地日志 `walk: jump land` + `walk: land peak=... drop=... landed=...` + 大落地短硬直 `walk: land heavy ... recover=0.12`（`g.k.hit("land", g.hero.landing())`）；空中轻击跳砍 `walk: jump attack y=... from=... cost=14.0` + 出手帧结算 + 落地收招 `walk: jump attack land recover=0.26`；握持终轮复核 `HeavySword-grip.glb` 0.3566×2.1000×0.0924 m、原点在柄上，按 §12.8 停止不改。证据 `build\theword_walk_stage5*.png/.log`。
8. ~~内容深度与发布工程~~ **已在阶段 7 完成**：新武器 Short Sword / Claymore（装备键 5 循环切换，各自耐力/伤害/连击倍率，日志 `walk: weapon cycle ...`）；迷宫专属怪 VampireBat / SwampLimule / 静态 Gargoyle（休眠-唤醒，可锁定/打倒，`walk: maze monster ...`）；狼人 Boss 第三招 `sweep`（`BOSS_SWEEP_*`，`walk: boss move sweep windup/strike/recover`）；灰港商人 NPC（witch 造型，`walk: talk`、`walk: shop`，卖短剑/克莱莫/药瓶）；`view/walk/build-verify.ps1`（同步+check+build+无窗冒烟+日志断言）与 `view/walk/package-win.ps1`（调引擎 `pack-windows.mjs`，输出 `build/release/TheWord/` 与 `TheWord-windows-x64.zip`，912 MB，可独立运行）。证据 `build\theword_walk_stage7*.png/.log`；CI 未建（`.github` 建议见回报）。

### 4.3 已批准阶段顺序（2027-01-01 用户确认，直接执行）

**阶段 0 文档收口 → 1 脚本化回归 + 清 decal/悬空警告 → 3 交互系统 + 迷宫敌人箱子 → 6.1/6.3 死亡重生 + 存档 → 2 城市换装 → 4 室内 → 5 落地/跳砍/握持 → 6.2 音频 → 7 内容与打包。** **阶段 0 已在 `mod/0-docs-sync` 完成文档统一**：旧 `settings/NEXT.md`、`CONTINUE.md`、`PLAN.md` 里的提交 `4196f04` 是旧分支 `mod/gaps-hires-assets` 的尖、不是 main（旧提交仍在 `C:\World\theword-full-history-20270101.bundle` 里可查），旧 exe 时间停在 03:17；这些文档已改按 `b1f16ec` 与 exe `2027-01-01 20:41:24` 校准。后续以本文件、路线图和已批准执行计划 `EXECUTION-PLAN-APPROVED.md` 为准。

每阶段的详细文件边界、子代理分工、参照目录与验收标准在已批准执行计划 [`reports/20270101/EXECUTION-PLAN-APPROVED.md`](reports/20270101/EXECUTION-PLAN-APPROVED.md)。

### 4.4 冻结线（不要主动碰）

- 观察者 `theword_view`、导演、本地 LLM、法术、多人。
- Rust worldsim 的 9 个已复核缺陷（清单见 [`review/20261231-runtime-review/FINAL.md`](review/20261231-runtime-review/FINAL.md) 与路线图 4.5）：用户单独点名才按路线图 5.6 修，一缺陷一测试一提交，不与 Blood 混。
- 冻结观察者旧场景缺 commercial 楼，`bones check theword_walk` 报的 6 个缺件来自它，**不是步行城错误，不要顺手改观察者**。

---

## 5. 资产 · 删除 · 提交 · 推送红线

### 5.1 什么不是垃圾（删前先分类）

- **源资产，即使被 git 跟踪也不能当垃圾删**：`.fbx/.blend/.obj/.mtl/.gltf/.glb/.bin/.png/.jpg/.ttf` 等（审计里 112 个 `.obj` 是 Kenney 角色模型，不是编译产物）。
- **可再生成垃圾**：`target/`、`build/`、`*_snapshot/`、`_dl/`、`_probe/`、`adopt/`、`ks-txn-marker-chk-*/`、`*.orig`、`view/probe/build/`。
- **运行输出（git 历史里有，可删工作区）**：`runs/`、`view/assets/run/`、`*.log`（但 `bones-games-engine/build/theword_walk_*` 是**被报告引用的验收证据，不删**）。
- 拿不准先 `git ls-files <path>` 看是否跟踪、全局搜引用，再决定；删除遵循“先替换再删、删完验引用缺失 0 + scene check 0 error”。

### 5.2 本地保留、绝不提交

`view/assets/city/hires/`、`view/assets/creatures/`、`view/assets/packs/hires-*/`、`view/assets/souls-cast/*-grip.glb` 等大资产，以及 `.cursor/mcp.json`（含本机路径/环境）。`.gitignore` 已忽略 `/target`、`*_snapshot/`、`*.rs.bk`；**永远不要 `git add -A` / `git add .`**。

### 5.3 提交规范（用户明确说“提交”时）

- 只暂存明确路径；提交前看 `git diff --cached --name-status`，确认无 `.glb/.fbx/.png/.ttf/.exe/.dll`、无 `mcp.json`、无 `hires/creatures/packs` 大目录。
- 本仓身份已局部配好（`OuroborosAL` + GitHub noreply）。提交信息末尾必须加：

```text
Co-authored-by: CommandCodeBot <noreply@commandcode.ai>
```

- 已完成：瘦身前工作提交 `82775c5`（345 文件：脚本/评审/文档/删除），历史瘦身把它压进单一根 `8c6d342`；旧提交在 bundle 与 GitHub 均保留。

### 5.4 推送 / force-push（高风险，必须用户再次明确批准）

- 瘦身後本地 main 与 GitHub 旧历史无共同祖先，普通 `git push` 会被拒。
- 若用户要让 GitHub 也瘦身，明确批准后才执行：`git push --force-with-lease origin main`（重写远端 main，影响其他克隆/分支；先确认无人基于旧 main 工作）。
- **`backup/assets-ab1964a` 资产备份分支不要推**；它已保存在本地 bundle。
- 仅本地使用则**不需要任何推送**。推送前再核：分支基点、暂存名单、单文件大小、文件类型。

### 5.5 本轮已删内容与恢复

- 已删（工作区；删除已包含在 `82775c5` 与瘦身根提交的树里）：`runs/` 254 文件、`view/assets/run/` 9 文件、4 个 `vendor/**/Cargo.toml.orig`、`.agents/` 重复技能、packs 的 `_dl/_probe/adopt`（约 906MB）、`target/`（23GB）、`view/build`、`view/probe/build`、20 个 marker、11 个根 snapshot、外部归档夹、C:\World 两个引擎 zip 与 setup 探针文件。
- 恢复运行输出（瘦身根树已不含 `runs/`，从 bundle 取最稳）：
  ```powershell
  git fetch C:\World\theword-full-history-20270101.bundle 'refs/heads/main:old/main'
  git checkout old/main -- runs view/assets/run
  ```
- 恢复任意旧分支/整段历史：从 bundle `git fetch <bundle> 'refs/heads/*:refs/heads/old/*'`，或直接 `git clone <bundle> <dir>`。

---

## 6. 关键规则速查（完整版读 GOLDEN_RULES.md）

- **完成定义四层**：真源已改 → 引擎副本已同步 → exe 时间戳更新 → 当天截图/日志证明新行为。计划、旧 README、旧截图不算数；截图**主会话亲自打开**，验收道具时镜头对准道具。
- **动作**：复杂动作先写 buildup/strike/recover，伤害在出手帧结算；弹反/反击按当前招阶段开窗，验成功/普通/早按失败/按住四态；Boss 先最小招式表（名字/阶段/伤害/距离/切换），行为树后置。
- **输入**：手柄优先、键盘后备；新动作同时绑键与 `PAD_*`，每帧 `k.pads_page()`；无窗加 `BONES_PADS=1`；手感以开窗实按为准（脚本不证明手感，需用户在机器前确认）。
- **资产**：只收 CC0/可再分发并留许可来源；GLB 贴图内嵌、≤2048、仅 `TEXCOORD_0`、无 Draco/meshopt/Basis；Kenney 默认放大、Poly Haven `scale=1`，先量包围盒/原点；路车小道具可 `ghost`，地标楼保持实体。
- **建筑/地下**：“走进去”必须跨门洞 + 室内截图，外壳/方块不算；地下用 `dungeon.Recipe` + 地形挖坑 + `worlds.lid` 留洞，不能埋盒子；第三人称地下 `dungeon.Look {}`、`cut=0`（`cut>0` 会截墙/去天花板）；地下验收要入口、`y<0`、室内图三件套。
- **Blood 坑**：`Game` 已有 `level`，RPG 等级换名；`u32` 无 `.min()` 要手写比较；`let u = g.k.ui` 会移走界面，先取值；`kit.Kit.open` 的 `assets:` 指向同步后的 `games/theword_walk/assets`；步行入口 `theword_walk.main`。
- **总结/文档**：总结写错误现象→根因→克服→规则→最少证据，不写工作量；规则进 GOLDEN_RULES，时点现状进 `docs/reports/<日期>/MASTER.md`，进度进分路报告；每份写覆盖时段与核对时刻，凌晨/上午/晚上不得互相冒充。
- **派工**：同一文件同一时刻只给一路；派单必须给参照绝对路径 + 具体目标 + 验收图/日志，缺一项等于没派。

---

## 7. 参考目录地图（派单第②要素的弹药库，均在 `C:\World\refs\`）

> 原仓只读，GPL 源码不能拷进本仓库；先读每个专题的 `INDEX.md`/`GAPS.md`/`README.md`。完整专题清单的旧版在瘦身前历史（bundle / GitHub）的 `docs/HANDOVER.md` 第 7 节。

| 库 | 用途 | 高频专题 |
| --- | --- | --- |
| `veloren-map`（原仓 `veloren`，0.18.0，GPL-3.0） | 战斗/动作/角色/世界系统 | `combat-melee`、`combat-block-parry`、`combat-ranged-magic`、`rpg-combo`、`character-states`、`animation`、`rpg-inventory-loadout`、`rpg-poise`、`rpg-energy-stamina`、`rpg-health`、`camera`、`input-controls`、`world-sites-structures`、`world-caves`、`world-terrain`、`pathfinding-navmesh`、`ai-agents`、`server-tick` |
| `openmw-map`（原仓 `openmw`，0.53.0，GPL-3.0） | 持武骨骼/近战帧/AI/单元格室内外/存档 | `mwanimation`、`mwmechanics-combat`、`mwmechanics-ai-actors`、`mwclass-items`、`mwworld-inventory`、`mwworld-cells`、`mwworld-inventory`、`mwstate-save`、`pathfinding-navmesh`、`camera`、`controls`、`engine-loop` |
| `bones-play-map` | **本引擎玩法配方（最优先抄）** | `mechanics-combo-guard-pursuit`（连击/弹反/追击，含 `13_airmoves.blood`）、`mechanics-health-stamina`、`mechanics-inventory-loadout`、`kit-hero-grip`、`start-third-camera-walk`、`character-adopt`、`dogfight-combat-camera` |
| `bones-world-map` | **本引擎城镇/室内/地下配方** | `town-streets-interiors`、`isle-crypt-underground`、`terrain-height`、`camera-collision`、`zones-walk`、`show-worlds-street`、`start-world-hill` |

项目内参照：键位与同步权威 [`view/walk/README.md`](../view/walk/README.md)；模块表 [`MODULES.md`](MODULES.md)；名册 [`AGENTS.md`](AGENTS.md)；路线图 [`reports/20270101/PROJECT-AUDIT-ROADMAP.md`](reports/20270101/PROJECT-AUDIT-ROADMAP.md)；评审 [`review/20261231-runtime-review/FINAL.md`](review/20261231-runtime-review/FINAL.md)；旧交接 [`HANDOFF_20261229.md`](HANDOFF_20261229.md)；Windows 工具链 [`BONES_WINDOWS_TOOLCHAIN.md`](BONES_WINDOWS_TOOLCHAIN.md)。

---

## 8. 文档与证据索引

- 当天报告：`docs/reports/20270101/`（`SUMMARY-AM/PM/EVENING.md`、`MERGED.md`、`99dabf31-lowpoly-purge.md`、`PROJECT-AUDIT-ROADMAP.md`）；前一天 `docs/reports/20261231/`（`MASTER.md` + 50+ 分路报告）。
- 代码评审：`docs/review/20261231-runtime-review/`（`FINAL.md` + `initial/` 29 + `cross/` 21 + `cross2/` 21）。
- 规则/计划：`GOLDEN_RULES.md`、`MODULES.md`、`AGENTS.md`、`settings/{NEXT,CONTINUE,PLAN,PLAY}.{md,txt}`（已按 2027-01-01 磁盘校准到阶段 0，`mod/0-docs-sync`）。
- 运行证据：`C:\World\bones-games-engine\build\theword_walk_*.png/.log/.script`（947 项，含 `theword_walk_maze*`、`*parry*`、`*boss_moves*`、`theword_walk_reorg_verify.*`、`theword_walk_postclean.*`）。
- 架构蓝图：`docs/worldsim_architecture_map.html`（浏览器打开；主要描述 Rust worldsim）。

---

## 9. 新会话开工检查清单

**用户**：① 新开会话（让 bones 技能/MCP 进入工具表）；② 粘贴第 0 节开工指令即可。用户已批准：按执行计划从阶段 0 逐阶段执行，允许本地提交并推送。

**新会话主代理**：

1. 第一行动作：加载 bones 技能（本文件第 0 行），确认 `mcp__bones__*` 或 CLI 可用。
2. 读本文件 → 执行计划 `docs\reports\20270101\EXECUTION-PLAN-APPROVED.md` → `MODULES.md` → `AGENTS.md` → 路线图对应阶段；用 `git log --oneline`、`git status`、`Test-Path` 核对当天磁盘（不要只信本文字）。
3. 向用户复述：当前阶段、目标动词、模块编号、文件边界、验收证据；**阶段 0 文档收口改动已在分支 `mod/0-docs-sync` 工作区完成（`docs/` 下 6 个文件：MODULES.md、settings/{NEXT,CONTINUE,PLAN}.md、settings/PLAY.txt、HANDOVER.md，待按第 5 节提交、合并 `main`、推送），复述后直接接续阶段 0 收尾并进阶段 1**，不再等待逐项确认（已批准决策见第 0 节）。
4. 实现按第 2 节派固定子代理（遵守永久规则：一类任务一个持久子代理）；主会话做同步、编译、亲自验收、更新文档、合并、提交推送。
5. 每阶段结束写清：改了哪些路径、跑了什么命令、证据在哪、还剩什么、核对时刻；提交/推送严格按第 5 节。

> 本交接书由 2027-01-01 晚的整理、历史瘦身、一键脚本与提交工作产生。旧版完整“参照专题目录全列表”在瘦身前历史（bundle / GitHub）的 `docs/HANDOVER.md` 第 7 节可查。
