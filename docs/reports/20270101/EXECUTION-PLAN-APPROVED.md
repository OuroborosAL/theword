# theword 既定执行计划（已批准 · 新会话直接按此开工）

状态：**2027-01-01 晚 用户已批准**。本文件是仓库内可读副本；Command Code 计划产物的原文在 `C:\Users\12257\.commandcode\plans\theword-roadmap-execution.md`（受工作区限制的代理请读本文件）。

依据：`docs\reports\20270101\PROJECT-AUDIT-ROADMAP.md` 第 7 节 + `docs\HANDOVER.md` + `docs\AGENTS.md` + `docs\GOLDEN_RULES.md` + `docs\MODULES.md`。

用户已确认：
- 按推荐顺序**逐阶段推进**（从阶段 0 起）。
- **允许本地提交并推送**。
- 子代理用默认模型 `deepseek/deepseek-v4.1-flash`。
- **永久规则：每一类任务专用一个持久子代理，只有开启新的一类任务才启用新子代理**。

---

## 0. 已确认的可执行前提

- **Bones 技能**：`C:\Users\12257\.commandcode\skills\bones\SKILL.md`（与仓库真源 `.cursor\skills\bones\SKILL.md` 一致）。
- **Bones MCP**：确实存在（引擎 README “Use it with your agent” 写明 `tools/bones mcp`；本地 `tools/bones` 第 2 行注释同样）。Command Code 在**会话启动时**连接 MCP 并固定工具表，只读 user scope `~/.commandcode/mcp.json`、project scope `<root>/.mcp.json`、local scope `~/.commandcode/projects/<slug>/mcp.json`，**不读 `.cursor/mcp.json`**。新会话应出现 `mcp__bones__*`（58 工具）；兜底 CLI：在 `C:\World\bones-games-engine` 下 `node tools/bones <tool>`（参数与 MCP 同名同参）。
  - 配置真源：`C:\Users\12257\.commandcode\mcp.json`；仓库内备份配置 `C:\World\theword-git\.cursor\mcp.json`（含 `BLOOD_CC`、`BLOOD_STD_STORE`、`BONES_WASM_LD`、`INCLUDE`、`LIB`、`CHROME` 等 env）。
  - 核对：`cmdc mcp list` / `cmdc mcp get bones` / 会话内 `/mcp`；重注册：`cmd mcp add bones -- node C:\World\bones-games-engine\tools\bones mcp`（可加 `--scope user`）。
- **工具链**：Blood 0.0.28（PATH 或 `C:\Users\12257\.blood\toolchains\v0.0.28\bin\blood.exe`）；Bones 0.11.0 / `06a0471`（`C:\World\bones-games-engine`）；Node v26.15.1；cargo 1.101.0。
- **仓库当前事实（开工先 `git log/status` 复核）**：唯一主干 `main` @ `3d78357`（瘦身根提交 `8c6d342` 之上，无 upstream 跟踪）；约 50 个未跟踪项为本地大资产与 `.cursor/mcp.json`（不提交）；`origin = ssh://git@ssh.github.com:443/OuroborosAL/theword.git`；本地 main 与远端无共同祖先（普通 push 会被拒，列出 branch/commit/diff 经用户确认后 `--force-with-lease`；绝不推 `backup/assets-ab1964a`）。
- **一键同步脚本**：`C:\World\theword-git\view\walk\sync-to-engine.ps1`（UTF-8 BOM；`-Build` check+build；`-Verify -Frames N` 无窗冒烟；目录用 robocopy `/E`，禁止 `Copy-Item 目录 同名目录 -Recurse`）。
- **完成定义四层**（每阶段）：真源已改 → 引擎副本已同步 → exe 时间戳更新 → 当天截图/日志证明新行为；截图由主会话亲自打开。
- **提交规范**：明确路径暂存，绝不 `git add -A`；提交信息末尾加 `Co-authored-by: CommandCodeBot <noreply@commandcode.ai>`；提交前 `git diff --cached --name-status` 确认无 `.glb/.fbx/.png/.ttf/.exe/.dll`、无 `mcp.json`、无 `hires/creatures/packs`。
- **分支规矩**：每阶段从最新 `main` 拉 `mod/<编号>-<短名>`，完成后合并回 `main`；不顺手做下一模块。
- **工具注意**：准备会话里 `grep` 工具对确实存在的字符串（如 `namespace`、`bury_maze`）也返回 0 匹配，是工具缺陷。禁止仅凭 grep “无匹配”下结论，改用 `read_file` 或 PowerShell `Select-String`。

---

## 1. 子代理分工（按任务类别固定、持久使用）

子代理统一用默认模型 `deepseek/deepseek-v4.1-flash`（不传 `model` 参数）。`AGENTS.md` 里的历史代理 ID 作为职责角色沿用，不新造角色。

| 类别 | 对应历史名册 | 负责阶段 | 文件边界（越界即退回） |
| --- | --- | --- | --- |
| **文档代理**（1 个） | `235abcbc` / `368750c7` | 阶段 0；各阶段后的文档收口 | `docs/` 下 `MODULES.md`、`settings/{NEXT,CONTINUE,PLAN}.md`、`settings/PLAY.txt` |
| **步行 Blood 代理**（1 个） | `3d5b04b8-2a50-4a15-8e29-168bd2f0e7a6` | 阶段 1（脚本回归、jump land）、3（交互/迷宫敌人/箱子）、6.1/6.2/6.3（外壳/音频/存档）、5（落地/跳砍/握持逻辑） | 只改 `view/walk/` |
| **城市场景代理**（1 个） | `02250879-9b97-492c-b82c-ac9555cec0db` | 阶段 1④（decal/悬空）、2（E5 换装）、4（E6 室内点位/碰撞） | 只改 `view/assets/world_wasteland_city.scene` 与 `view/assets/city/` |
| **资产代理**（1 个） | `99dabf31` / `157b3ac7` / `dc20361d` | 阶段 2（Kenney 引用核对与删除）、阶段 5 握持网格（仅必要时）、阶段 7 | `view/assets/packs/`、`view/assets/city/` 引用核对、`souls-cast` |
| **主会话** | `01c68f23`（验收角色） | 全程 | 派单、同步、编译、亲自看截图/日志、分支合并、文档更新、提交/推送 |

持久化做法：
- 同一阶段内同一类别只启**一个**子代理（`agent` 工具 `run_in_background: true` 启动，后续续派消息复用同一子代理，不重开新代理）。
- 同一文件同一时刻只给一路：`theword_walk.blood` 只给步行代理；场景只给场景代理。阶段 1 和阶段 4 场景与 Blood 交替时串行（先场景改完 → 主会话编译验收 → 再派 Blood）。
- 每个子代理只拿一个类别的任务；开启新类别时才启新代理。
- 阶段 R（Rust worldsim）**不执行**（未点名，保持冻结）。

### 派单必写四要素（每张单缺一不可）
1. **引擎技能**：先读 `C:\World\theword-git\.cursor\skills\bones\SKILL.md`；改前用 `mcp__bones__*` 或 `node C:\World\bones-games-engine\tools\bones api|guide|check`，不先翻 `engine/`、`library/` 源码。
2. **参考目录**：绝对路径，先读该专题 `INDEX.md`/`GAPS.md`/`README.md`。
3. **任务目标 + 模块编号 + 文件边界**：只允许改哪些文件。
4. **验收**：要跑的命令 + 必须产出的命名截图/日志关键行/计数（如 `blood check` 退出 0、`scene check` error 0）。

---

## 2. 逐阶段执行（大纲；细节以路线图第 4、5、7 节为准）

### 阶段 0 — 文档与事实收口（子代理：文档代理；主会话核对）
- **范围**：以 `docs\HANDOVER.md` + 路线图为准，统一 `docs\MODULES.md`（D6 时间戳）、`docs\settings\NEXT.md`、`CONTINUE.md`、`PLAN.md`、`PLAY.txt` 里的旧提交 `4196f04` 与旧 exe `03:17:24`（当前 exe 2027-01-01 20:41:24）；在 NEXT 顶部标注“以 20270101 路线图为准”；修正 `MODULES.md` 的“当前建议的每日顺序”与“细计划以 NEXT 为准”指针。
- **验收**：文档内所有本地路径存在；`git diff` 仅 docs；HANDOVER 索引链接有效；启动命令/键位/exe 时间/地下入口与当前程序一致。
- **分支**：`mod/0-docs-sync` → 合并 `main` → 提交 → `git push`。

### 阶段 1 — 当前切片脚本化回归与小修（子代理：先步行代理，后城市场景代理）
- **1a 步行代理**：无窗脚本固定步骤跑出生站立/行走/奔跑/翻滚/轻击/重击/弹反四态/喝药/篝火/跳跃，产出当天日志与截图；验证源码约 L1510 的 `walk: jump land` 是否触发（有 bug 才改 `view/walk/theword_walk.blood`）；记录 `blood check`、build 时间戳、证据文件名。
- **1b 场景代理**：修 5 个 decal `.mat`（`dirt/moss/poster/crack/water_stain`）与 429 条 decal 缺 `color`；处理 scene check 最明显的 10 个悬空/埋地装饰（用 `fix: move ...` 数值或 `tags=float/sunk`）。
- **验收**：`blood check` + build + 命名证据；`node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene` 0 errors 且 warning 下降（基线 29 warnings/2 notes）；无窗日志无 GLB 缺失；主会话亲自打开截图与日志。
- **分支**：`mod/1-regression-and-cleanup` → 合并 → 提交 → 推送。

### 阶段 3 — D3 迷宫敌人 + 箱子 + 通用交互（子代理：步行代理）
- **范围**：仅改 `view/walk/theword_walk.blood`。
  1. 最小通用交互系统 `Interactable`（位置、半径、提示文案、动作），每帧找最近可交互物；确认键不与现有绑定冲突（A=翻滚、X=轻击、B=后撤、LB=锁定、RB=药瓶、Back=休息、LT=格挡、十字键上=跳跃、左右=装备/卸下；新键写入键位表与 README 并同时绑键盘与 `PAD_*`）。
  2. `bury_maze`（约 L1867）配方 2 个 foe 点接到 `make_foe`/`spawn`，复用受击/架势/死亡/掉魂。
  3. 4 个 chest 点可开箱（药瓶/魂/装备），写 `walk: chest ...` 与背包/魂变化日志。
  4. 篝火复位联动迷宫敌人/箱子；地下 HUD「地下诊所」；出洞 `y` 回正。
- **参照**：`C:\World\refs\bones-world-map\isle-crypt-underground`、`C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit`。
- **验收**：地下遇敌截图；锁定/打倒日志；开箱后背包或魂变化日志；出洞 `y` 日志；复位后状态正确日志；`blood check` + build。
- **分支**：`mod/3-dungeon-interact` → 合并 → 提交 → 推送。

### 阶段 6.1 + 6.3 — 外壳 + 死亡结算/篝火重生 + 存档（子代理：步行代理）
- **范围**：`view/walk/theword_walk.blood`（可新增同目录 `view/walk/*.blood`）。
  - 6.1：标题屏（开始/继续/设置/退出）、暂停菜单、设置页（音量/键位/画质，优先用 Bones `ui` 与 `k.pads_page()`）；死亡状态 + 结算文案/魂数 + “按确认在最后篝火重生”；掉魂/捡魂/再死丢失规则与日志（现死亡分支在 `Game.foe_strike_player` 约 L1648–1659）。
  - 6.3：设置持久化 + 篝火存档（位置、属性/魂/药瓶、背包与装备、篝火状态、迷宫箱子/敌人/门状态、存档版本号）；先 `api`/`guide` 查引擎推荐存档目录与文件 API，不写 `C:\World` 绝对路径。
- **验收**：开窗完整流程需用户实按确认（代理只提供脚本/截图/日志）；存档重开状态一致；对应事件日志；`blood check` + build。
- **分支**：`mod/6-shell-save` → 合并 → 提交 → 推送。

### 阶段 2 — E5 城市路面与街具换装（子代理：城市场景代理；资产代理做引用核对）
- **范围**：场景 + `view/assets/city/`；主路/横路/车站广场去 Kenney 路砖剪影（`scale=12`），街具换 hires；保持路宽 12 m、`z=48`/`x=±72` 坐标；替换完成后资产代理做引用核对再删 `city/kenney` 未引用件与 Kenney road kit。
- **参照**：`C:\World\refs\bones-world-map\town-streets-interiors`、`C:\World\refs\veloren-map\world-sites-structures`。
- **验收图**：灰港出生街、灰港南北路、`z=48` 横路、车站广场；`scene check` 0 error、模型缺失 0；跨路行走镜头不丢角色（需重编 D 的 exe 再截图）；`sync-to-engine.ps1 -Build`。
- **分支**：`mod/2-e5-city-swap` → 合并 → 提交 → 推送。

### 阶段 4 — E6+D4 室内玩法（子代理：先城市场景代理，验收后步行代理）
- **范围**：`haven_inn_e1` 室内一个篝火或拾取点 + 交互提示；再铺 2–3 栋。
- **顺序**：场景代理先标室内点/修碰撞 → 主会话验收跨门洞+室内图（`dungeon.Look {}`、`cut=0`）→ 步行代理接玩法（复用阶段 3 的交互系统）。
- **参照**：`C:\World\refs\bones-world-map\town-streets-interiors`、`C:\World\refs\openmw-map\mwworld-cells`。
- **验收**：必须室内交互截图 + 日志（室外全景不能替代）。
- **分支**：`mod/4-indoor` → 合并 → 提交 → 推送。

### 阶段 5 — 动作手感补完（子代理：步行代理；握持网格必要时资产代理）
- **范围**：落地反馈/大落地短硬直（`Hero.landing()`）、跳砍（`ready_act`/攻击输入加空中分支，写 `walk: jump attack`，落地收招）、可选握持终轮（先量包围盒/柄心再改挂点，两轮无新证据即停）。
- **参照**：`C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\src\13_airmoves.blood`、`C:\World\refs\bones-play-map\start-third-camera-walk`、`C:\World\refs\bones-play-map\kit-hero-grip`、`C:\World\refs\veloren-map\animation`。
- **验收**：落地瞬间图 + `walk: land`/硬直日志；空中挥砍图 + `walk: jump attack`；握持侧视+背视各一张。
- **分支**：`mod/5-airmoves-grip` → 合并 → 提交 → 推送。

### 阶段 6.2 — 音频接线（子代理：步行代理）
- **范围**：先 `api`/`guide` 查 Bones `mixer`/声音组件如何播放 `view/assets/sounds/*.sfx`（已有 11 个配方：`campfire_loop`、`church_bell`、`door_creak`、`electric_hum_loop`、`factory_loop`、`howling_wind_loop`、`player_death`、`tavern_loop`、`ui_success`、`ui_tick`、`desert_wind_loop`）；不新增下载。
  - 第一批：`player_death`、`ui_success`、`ui_tick`、`door_creak`、`church_bell`。
  - 第二批：`campfire_loop`、`desert_wind_loop`、`howling_wind_loop`、`factory_loop`、`electric_hum_loop`、`tavern_loop` 区域环境循环（进入/退出与距离衰减，不和现有 5 个 `k.sound` 钩子重复）。
  - 第三批：战斗音（挥砍/命中/弹反/格挡/受伤/死亡）。
- **验收**：对应事件日志/截图；音频可闻性需用户开窗确认。
- **分支**：`mod/6-audio` → 合并 → 提交 → 推送。

### 阶段 7 — 内容深度与发布（子代理：步行代理 + 资产代理 + 文档代理；按需拆分）
- **范围**：迷宫专属怪、1–2 种新武器/招式、Boss 招式表扩充、NPC/商人/对话、更多室内与拾取；`build-verify.ps1` 包装与可选 CI（`.github` 目前不存在）；Windows 打包参考 `C:\World\bones-games-engine\tools\pack-windows.mjs`（SDL3/wgpu dll 随包）；`view/assets/packs/MANIFEST.md` 资产清单。
- **验收**：干净目录打包可双击运行；新内容各有图/日志；`cargo` 不被触碰。
- **分支**：按子项拆 `mod/7-*`。

---

## 3. 每个阶段的主会话集成闭环
1. `git status` + diff 核对**没有越界文件**（只允许该阶段的文件边界）。
2. `powershell -ExecutionPolicy Bypass -File C:\World\theword-git\view\walk\sync-to-engine.ps1 -Build`（要画面再加 `-Verify -Frames N`）。
3. 无窗验收：`BONES_HEADLESS=1`、`BONES_FRAMES`、`BONES_SHOT` 指向引擎 `build\` 下命名文件；日志重定向到文件（stderr）；**主会话亲自打开 PNG、读关键日志**。
4. 不达标按同一参照/同一目标退回同一子代理，不另起空转。
5. 达标后更新 `MODULES.md` 现状 / 当天报告 / `HANDOVER.md` 当前事实（文档代理）。
6. 合并 `mod/<编号>` 回 `main`，按明确路径提交，`git push origin main`（若远端拒绝因历史无共同祖先，则列明 branch/commit/diff 后经用户确认执行 `git push --force-with-lease origin main`；`backup/assets-ab1964a` 不推）。

## 4. 固定红线（全程）
- 不 `git add -A` / `git add .`；不提交 `hires/`、`creatures/`、`packs/hires-*`、`*-grip.glb`、`.cursor/mcp.json`、`build/`、`target/`。
- 不删 `C:\World\bones-games-engine\build\theword_walk_*` 证据（947 项被报告引用）。
- 地下/室内：`dungeon.Look {}`、`cut=0`；必须跨门洞 + 室内图。
- 冻结线不碰：观察者 `theword_view`、导演、本地 LLM、法术、多人、Rust worldsim（阶段 R 除用户单独点名外不执行）。
- 改前先 `api`/`guide`/`check`，不先翻引擎源码。
- 临时产物放会话 scratchpad，不写进仓库或 `C:\World` 根。
- 每轮结束写清：改了哪些路径、跑了什么命令、证据在哪、还剩什么、核对时刻。
- 主会话亲自看截图/日志；子代理自述不算通过。
