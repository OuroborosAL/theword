# 交接书（事实版）

最近更新：**2027-01-01 20:16（UTC+8）**（20:14 第二轮清理后重新 `check`/`build`/120 帧无窗冒烟通过）。读者：下一位接手的人或代理。
本文件只写**当前磁盘、git、实跑验证过的事实**和开工规则。规则权威在 [`GOLDEN_RULES.md`](GOLDEN_RULES.md)，模块边界在 [`MODULES.md`](MODULES.md)，派工名册在 [`AGENTS.md`](AGENTS.md)。
**待审核的完成度评估、架构图、缺口与补完计划**：[`reports/20270101/PROJECT-AUDIT-ROADMAP.md`](reports/20270101/PROJECT-AUDIT-ROADMAP.md)。批准计划前不改玩法功能代码。

---

## 1. 交接状态

| 项目 | 当前值（2027-01-01 20:16 核对） |
| --- | --- |
| 唯一项目根 | `C:\World\theword-git`（`C:\World` 下 theword 相关目录只剩它一个） |
| 分支 / 提交 | `main` @ `497cf9b`（2027-01-01 18:08），本地与 `origin/main` 同点 |
| GitHub | `OuroborosAL/theword`；`origin` = `ssh://git@ssh.github.com:443/OuroborosAL/theword.git`（另有 `github-ssh`、`github-ssh-443`） |
| git 工作树 | 仅 `C:/World/theword-git [main]`。旧 `C:\World\theword-upload` linked worktree 已移除 |
| 保留分支 | `upload/gaps-hires-assets` @ `66c1225`（== `origin/mod/gaps-hires-assets`）、`mod/gaps-hires-assets` @ `4196f04`、`backup/assets-ab1964a` @ `ab1964a`（**本地资产备份，不要推送**）、若干 `mod/*` |
| 引擎 | `C:\World\bones-games-engine`，git `06a0471` **Bones 0.11.0**（远端 `main` 头就是它，标签 v0.11.0，**已是最新**）；origin 已改为 `ssh://git@ssh.github.com:443/spacemandev-git/bones-games-engine.git`（HTTPS 拉取被连接重置，SSH 443 可用） |
| Blood | **0.0.28**（`workspace.blood` 钉版，`blood-version check` = `ok: Blood 0.0.28`；`blood pkg fetch` = 5 verified dependencies）。当前引擎与 Blood 是配套最新，无新版本可升 |
| 步行程序 | `C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 20:14:11**（第二轮清理后重新构建），27,463,168 字节；同目录 `SDL3.dll`、`wgpu_native.dll` |
| 步行源码 / 场景 | `view/walk/theword_walk.blood`（2009 行 / 104 函数）；`view/assets/world_wasteland_city.scene`（745 entity） |
| 同步副本 | `C:\World\bones-games-engine\games\theword_walk\`，963.5 MB / 440 文件（六处同名嵌套重复已清） |
| 场景检查 | `node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene` → **0 errors, 29 warnings, 2 notes**，退出 0 |
| 步行实跑 | 两轮无窗验证：19:06 的 300 帧 `theword_walk_reorg_verify.*` 与 20:14 的 120 帧 `theword_walk_postclean.*`，均正常出图、`745 things, 745 built`、日志正常（控制台重定向的中文乱码只是编码问题，游戏内 HUD 正常） |
| Rust 测试 | 清理前 `cargo test --workspace` → **985 passed, 0 failed, 2 ignored**（随后 `target/` 已 `cargo clean`，下次 Rust 构建为全量） |
| Command Code 技能 | 用户级 `C:\Users\12257\.commandcode\skills\bones\`（33 文件，来自仓库 `.cursor/skills/bones`）；`cmdc skills list` 可见 |
| Command Code MCP | 用户级 `C:\Users\12257\.commandcode\mcp.json`：`bones` stdio / user / enabled，探针验证 **58 个工具**；**新开会话才作为 `mcp__bones__*` 加载** |
| 磁盘 / git | C 盘可用约 **1181.8 GB**；工作区 323 项 = **267 个已跟踪文件删除** + 3 个修改 + 53 个未跟踪（删除均未提交，git HEAD 可恢复） |

### 1.1 Git 边界

当前 `main` 是**源码、场景、文档和低模删除后的快照，不是资产包快照**。用户明确说过“资产不用传”。

本地保留、不要上传：

- `view/assets/city/hires/`、`view/assets/creatures/`
- `view/assets/packs/` 下未跟踪的 `hires-*` 源包和 `_dl`、`_probe`、`_tools`、`adopt` 缓存/脚本（`packs/souls-cast` 980 文件、`packs/found` 168 文件是**已跟踪**的资产源，别误删；其中 `souls-cast/adopt` 有 2 个跟踪文件，清理时已跳过）
- `.cursor/mcp.json`（含本机绝对路径与 MSVC/SDK 环境变量）
- 引擎 `build/theword_walk_*` 证据（947 项，被 `docs/reports/20270101/` 约 37 处引用，**原地保留**）

`.cursor/skills/bones/` 已提交（33 文件）。`docs/HANDOVER.md`、`docs/review/`、根 `README.md` 入口改动、`view/walk/README.md` 同步修正、路线图目前都**未提交**。

**已从工作区删除但仍在 git HEAD（可恢复）的运行产物/补丁残留**：`runs/`（254 个模拟局输出）、`view/assets/run/`（9 个观察者同步快照）、4 个 `vendor/**/Cargo.toml.orig`。恢复：`git checkout HEAD -- runs view/assets/run vendor`。

上传前不要执行 `git add -A`。先看分支基点、暂存名单、单文件大小和用户要的文件类型。提交/推送只在用户明确要求时进行；提交信息末尾加：

```text
Co-authored-by: CommandCodeBot <noreply@commandcode.ai>
```

### 1.2 编译、同步与引擎更新

- 引擎：`C:\World\bones-games-engine`（origin 已改 SSH 443；HTTPS 会连接重置）
- 步行副本：`games\theword_walk\`
- Blood：`C:\Users\12257\.blood\toolchains\v0.0.28\bin\blood.exe`

**更新核查（2027-01-01 20:05）**：`git fetch origin` 后 `origin/main` 就是本地 `06a0471`，无新提交；`workspace.blood` 与 `blood-version check` 都钉在 0.0.28；`blood pkg fetch` 输出 `5 verified dependencies`。即**引擎与 Blood 已是配套最新，不需要升级**。以后更新按 [`BONES_WINDOWS_TOOLCHAIN.md`](BONES_WINDOWS_TOOLCHAIN.md)：引擎 `git pull` → 若 `workspace.blood` 版本变化则 `blood toolchain install <ver>` → `blood pkg fetch`。

**不要再用 `Copy-Item <目录> <已存在的同名目录> -Recurse`**：Windows PowerShell 5.1 会套出 `city\city`、`souls-cast\souls-cast` 这类嵌套副本（已清出约 1.15 GB）。目录合并用 `robocopy /E`（退出码 0–7 成功，≥8 错误）：

```powershell
$src = 'C:\World\theword-git\view\assets'
$game = 'C:\World\bones-games-engine\games\theword_walk'
New-Item -ItemType Directory -Force -Path "$game\assets" | Out-Null
Copy-Item C:\World\theword-git\view\walk\*.blood $game -Force
Copy-Item "$src\world_wasteland_city.scene" "$game\assets\" -Force
foreach ($d in 'city','souls-cast','kenney\wasteland','wasteland','fonts','creatures') {
  if (Test-Path "$src\$d") { robocopy "$src\$d" "$game\assets\$d" /E /R:1 /W:1 /NFL /NDL /NP }
}
```

编译与无窗验收（在引擎目录；日志走 stderr，重定向到文件避免控制台编码乱码）：

```powershell
cd C:\World\bones-games-engine
blood check theword_walk.main
blood build theword_walk.main --release -o build\theword_walk.exe
$env:BONES_HEADLESS="1"; $env:BONES_FRAMES="120"
$env:BONES_SHOT="C:\World\bones-games-engine\build\theword_walk_<名字>.png"
.\build\theword_walk.exe 2> build\theword_walk_<名字>.log
```

场景检查：`node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene`。
完整键位与同步说明见 [`view/walk/README.md`](../view/walk/README.md)。

### 1.3 当前能跑、已验证和仍缺的

**本次重新验证能跑**：灰港出生 `(0,92)`、第三人称镜头、15 栋可进建筑（几何层面）、轻/重挥砍阶段、弹反窗、狼人两招两阶段、狗/鸦/猫/鼠与狼人/森林怪/巨鼠、地下 6 室迷宫（最低 `y=-5.9848`）、背包/装备/药瓶/魂/篝火第一圈。无输入跑到 300 帧时敌人会追击并把玩家从 hp5 打到 hp3；120 帧截图为满血出生街。

**仍缺（按路线图排序）**：迷宫敌人与箱子的实际刷出/交互、通用交互系统、室内玩法、死亡结算与重生闭环、跳跃落地反馈与跳砍、握持终轮、开窗手柄实按、标题/暂停/设置、音频接线、存档、Kenney 路与街具替换、decal 材质/警告清理。

**两个容易误判的点（本次核对源码）**：

- `theword_walk.blood` 第 1510 行已有 `walk: jump land ...` 日志分支（03:23 最后一次编辑加入），但在 19:05 首次构建前**从未被编译/实跑验证**，且没有 `Hero.landing()` 大落地硬直；路线图阶段 1 要求先用脚本触发跳跃确认它。
- 日志里的 `chest` 大多是“胸口高度的相机点”（`Game.cam_pull(chest,...)`），迷宫配方的 4 个箱子**没有开箱函数**；`interact` 关键字为 0。

**历史警告不是当前错误**：5 条 `dirt/moss/poster/crack/water_stain.mat is missing` 与 429 条 decal `color` 警告，和整理前 03:17 的 `theword_walk_maze*.log` 完全同签名（mat=5、decal=429、glbFail=0）。冻结观察者 `theword_view` 仍引用已删 commercial 楼，`bones check theword_walk` 报的 6 个缺件来自那条冻结线，**不要顺手改观察者**。

关键证据目录：`C:\World\bones-games-engine\build\`（947 个 `theword_walk_*` 截图/日志/脚本，被 `docs/reports/20270101/` 约 37 处引用，原地保留）。本次新增 `theword_walk_reorg_verify.png/.log`（300 帧）与 `theword_walk_postclean.png/.log`（120 帧，清理后回归）。

### 1.4 两轮整理台账（最终结果）

第一轮（归拢/归档，后经用户同意删除归档）：旧副本 `C:\World\theword`、旧 cargo 缓存 `theword-target`、11 个根 `*_snapshot`、3 个临时导出、评审原件、`theword-upload` 工作树、引擎副本六处嵌套资产（约 1.15 GB）。评审 72 文件先哈希校验并入 [`docs/review/20261231-runtime-review/`](review/20261231-runtime-review/FINAL.md)。

第二轮（用户明确“垃圾无论是否被跟踪都删”，只删工作区、不提交，git HEAD 可恢复）：

- 已跟踪的运行产物/补丁残留：`runs/` 254 文件（25.4 MB，Rust 模拟局输出）、`view/assets/run/` 9 文件（2.2 MB，`sync-run.mjs` 生成的观察者快照）、4 个 `vendor/{errno,mio,rustls-webpki,socket2}/Cargo.toml.orig`。
- 未跟踪重复/缓存：`.agents/`（33 文件，与 `.cursor/skills/bones` 重复的技能副本，0.3 MB）、packs 下 `_dl`/`_probe`/`adopt` 缓存约 **906 MB**（`_tools` 脚本保留；`souls-cast/adopt` 因含 2 个跟踪文件跳过）。
- 可再生成构建：`theword-git\target`（`cargo clean`，40049 文件 / 23.0 GiB）、`view\build`（约 20 MB）、`view\probe\build`（约 91 MB，probe 的 12 个源/资产文件保留）、20 个 `ks-txn-marker-chk-*`。
- 仓库外：`C:\World\bones-games-engine-main.zip`（122 MB）、`bones-games-engine-ghproxy.zip`（70 MB）、`rustup-init.exe`（0.6 MB）；`setup-installers/` 内 52 个断点/探针临时文件（69.7 MB，保留真正的安装包与工具链压缩包）。
- 两轮累计 C 盘可用从 1156.0 GB 升到 **1181.8 GB**。

**明确保留（不是垃圾）**：所有 Blood/Rust 源码、`worlds/`、`configs/`、`vendor/`（除 4 个 `.orig`）、`docs/`、`view/assets` 的源模型与许可（`.fbx/.blend/.obj/.gltf/.glb/.png/.ttf` 是资产源，不是编译产物）、`packs/` 的 `_tools` 与未跟踪 hires 源包、引擎 `build/theword_walk_*` 证据、`backup/assets-ab1964a` 分支。

---

## 2. 开工顺序

1. 读本文、[`MODULES.md`](MODULES.md)、[`AGENTS.md`](AGENTS.md)、[`GOLDEN_RULES.md`](GOLDEN_RULES.md)、待审[路线图](reports/20270101/PROJECT-AUDIT-ROADMAP.md)、`.cursor/skills/bones/SKILL.md`。
2. 复述用户要的完成动词和产物。要走进去，就验跨门洞和室内；要总结，就写错误和规则。
3. 确认模块编号和文件边界。一天一个模块，一个分支。
4. 先 `api` / `guide` / `check`，再改真源。不先翻 `engine/` 或 `library/`。
5. 改 `view/` 真源，只同步本模块。场景和步行分开改。
6. 改完同步、编译，再取原生截图或日志。
7. 主会话亲自打开证据。子代理自述通过不算。
8. 文档收到当天磁盘。提交和推送等用户明确要求。

观察者、导演、本地 LLM 继续冻结。法术、多人不开。Rust worldsim 的 9 个评审缺陷属冻结线，需用户单独点名才修。`runs/` 已从工作区删除，若要重启 A 线或重跑观察者，先 `git checkout HEAD -- runs view/assets/run` 恢复基线，或用 `crates/app` 重新生成。

---

## 3. 规则（精简自 GOLDEN_RULES，冲突时以 GOLDEN_RULES 为准）

### 3.1 完成定义

同一改动要同时看到四层：真源已改、引擎副本已同步、exe 时间戳更新、原生截图或日志能证明新行为。

- 计划、旧 README、旧截图都不能代替当天磁盘。
- 截图要打开看。验收新道具时，镜头必须对准那件道具。
- 无窗用 `BONES_HEADLESS=1`、`BONES_FRAMES`、`BONES_SHOT`；日志走 stderr。
- 角色映射用 `build\character.exe`，进游戏用运行时 `cast.adopt`。
- 每帧要走到 `k.speak()` 和 `k.show()`。
- 完成定义必须能被一张图、一条日志证伪。

### 3.2 动作、输入和手柄

- 复杂动作先写前摇、出手、收招。伤害在出手帧结算。只播动画不算状态。
- 弹反、反击按当前招的阶段开窗。时间窗验成功、普通、早按失败、按住共存。
- Boss 先做最小招式表：名字、阶段、伤害、距离、阶段切换。行为树后置。
- 挥砍可见不等于握持正确。握持先量包围盒和柄心，另用侧背视验收；两轮无新测量就停或换方法。
- 手柄优先，键盘后备。新增动作同时绑键和 `PAD_*`，每帧 `k.pads_page()`。
- 开窗直接读实体手柄。无窗要加 `BONES_PADS=1`。脚本不证明手感；开窗实按必须用户在机器前确认。

### 3.3 资产和删除

- 只收 CC0 或明确可再分发包，留许可和来源。
- GLB 贴图内嵌，边长不超过 2048，只用 `TEXCOORD_0`，不用 Draco、meshopt、Basis。
- 模型按世界尺寸摆。Kenney 默认放大，Poly Haven 用 `scale=1`。先量包围盒和原点。
- 路、车、小道具可 `ghost`，地标楼保持实体。重立面只稀摆。
- Rocketbox 已导出 GLB，不再传 `quaternius.map` 或 Bip01 `.map`。
- 所有下载走直连，不走本机代理。大文件先测速；GitHub HTTPS 被重置时改用 SSH 443。
- 删除前先列引用，分当前主线和冻结场景。真源和引擎副本一起处理。
- 当前主线仍引用的，先替换再删。删完验引用缺失 0 和 `scene check` 0 errors。
- 当前主线不缺文件，不等于冻结场景不缺。冻结缺件单独报告。
- **删除大目录前先分四类**：① 源码/源资产（`.rs/.blood/.fbx/.blend/.obj/.gltf/.glb/.png/.ttf` 等，即使被 git 跟踪也不是垃圾）；② 可再生成缓存与构建产物（`target`、`build`、`*_snapshot`、`_dl`、`_probe`、`adopt`、marker、`*.orig`）；③ 运行输出（`runs/`、`view/assets/run/`、`*.log` 证据）；④ 文档与报告。用户授权“垃圾无论是否被跟踪”时，删②③类；被跟踪文件只删工作区、不提交，并用 `git checkout HEAD -- <path>` 可恢复。

### 3.4 建筑、地图和地下

- 用户要“走进去”，用 `town` 的 `building` 或真实室内几何。外壳和几个块不算。
- 建筑完成要跨门洞和室内截图。室外全景不能代替。
- 出生、地标、敌人位置先读场景。HUD 地名钉跟着场景改；改坐标前先查依赖这些坐标的日志/文档。
- 改碰撞、路宽或地标后，重走并截图。先定镜头要看清什么，再定路宽和楼距。
- 地下不能靠埋盒子。用 `dungeon.Recipe`，配合地形挖坑和重整、`worlds.lid` 留洞，再加迷宫碰撞和模型。
- 第三人称地下用 `dungeon.Look {}`，`cut` 保持 0。`cut > 0` 会截墙、去天花板。
- 地下完成要同时有入口、`y<0`、地下室内图。

### 3.5 Blood 和派工

- `Game` 已有 `level`，RPG 等级用别的名字。
- `u32` 没有 `.min()`，比较后手写。
- `let u = g.k.ui` 会移走界面，先取值再拿 `ui`。
- `kit.Kit.open` 的 `assets:` 指向同步后的 `games/theword_walk/assets`。
- 步行包入口是 `theword_walk.main`。
- 子代理只从 `AGENTS.md` 名册挑，不新开。冻结模组的人，用户重新点名前不派。
- 同一文件同一时刻只给一路改。步行 Blood 只派 `3d5b04b8`，城市场景只派 `02250879`。
- 派工必须写具体参照文件、完成目标、验收图或日志。缺一项等于没派完。
- 参照目录：`C:\World\refs\veloren-map`、`openmw-map`、`bones-play-map`、`bones-world-map`。先读 `INDEX.md`、`GAPS.md` 和对应 `README.md`。

### 3.6 总结和上传

- 总结写错误现象、根因、克服、规则、最少证据。完成功能清单不是总结。
- 规则写 `GOLDEN_RULES.md`。时点现状写 `docs/reports/<日期>/MASTER.md`。进度写分路报告。三者不互相代替。
- 每份总结写覆盖时段和核对时刻。早上、凌晨、晚上不能互相冒充。
- 等最后一批子代理交回，再更新合并稿。
- 交付合并后的正文和路径，不只给链接。
- 上传前核分支基点、暂存名单、单文件大小、文件类型。缓存、私钥和用户不要的文件不提交。

---

## 4. 任务经验：错误怎样变成规则

| 错误 | 根因 | 以后的规则 |
| --- | --- | --- |
| 把播动画当动作状态 | 没有阶段数据，按下沿和按住混在一起 | 先阶段表，后动画；时间窗四条并验 |
| 把建筑外壳当可进屋 | 按物件数量验收 | 从用户动词反推；跨门洞和室内缺一不可 |
| 把埋盒当地下 | 以为网格能切高度场 | 先做高度场开口和 lid，再放地下实体 |
| 跨镜头抄 `cut` | 没看参数用途 | 先 `api` 看默认值和适用镜头 |
| 按目录删低模 | 没先按引用分类，还漏了角色包 | 真源和副本一起核；按引用删 |
| 总结写成工作量 | 混淆进度和经验 | 只写错误、根因、克服、规则、最少证据 |
| 没收齐就合并 | 只看启动状态 | 等最后一批交回，再改合并稿 |
| 把 `MASTER.md` 当昨天的规则总结 | 混淆规则和时点现状 | 规则、现状、进度分文件 |
| 握持反复抛光 | 没有新测量，也没有停手条件 | 两轮没有新证据就停或换方法 |
| 旧图旧文档当现状 | 没重读磁盘和时间戳 | 结论前写核对时刻，打开实际图片 |
| `git add -A` 把数 GB 资产和缓存推上去 | 没核暂存区和用户意图 | 明确路径暂存；资产留在本地和备份分支 |
| `Copy-Item -Recurse` 反复同步产生 `X\X` 嵌套副本 | 目标已存在同名目录时复制目录本身 | 目录合并用 `robocopy /E` 或复制 `目录\*`；同步后核引用缺失 |
| 旧计划写着不存在的 main 提交 `4196f04` | 把 `mod/*` 分支尖当成 main | 现状只认 `git rev-parse main` 与当天磁盘；计划与提交分开维护 |
| 把 `.obj/.fbx/.blend` 当编译产物 | 扩展名撞车，没看目录语义 | 先看是否在资产源包与引用链里；源模型即使被跟踪也不是垃圾 |
| 因“被 git 跟踪”保留可再生运行输出 | 把跟踪等同于不可删 | 跟踪只代表在 HEAD；`runs/`、同步快照、`*.orig` 可删，删后用 `git checkout` 恢复 |

---

## 5. 下一步和索引

**先审**：[`reports/20270101/PROJECT-AUDIT-ROADMAP.md`](reports/20270101/PROJECT-AUDIT-ROADMAP.md)（完成度、架构图、缺口、阶段计划、待决策项）。批准后按其阶段 0→1→3→6→2→4→5→7 或旧 NEXT 顺序执行。

注意：[`settings/NEXT.md`](settings/NEXT.md)、[`settings/CONTINUE.md`](settings/CONTINUE.md)、[`settings/PLAN.md`](settings/PLAN.md) 仍含旧提交 `4196f04` 与旧 exe 03:17 的表述（`4196f04` 实际是 `mod/gaps-hires-assets` 分支尖），**批准路线图后的阶段 0 统一更新**；在那之前以本文件和路线图为准。

索引：

- 规则原文：[`GOLDEN_RULES.md`](GOLDEN_RULES.md)
- 模块：[`MODULES.md`](MODULES.md)
- 子代理：[`AGENTS.md`](AGENTS.md)
- 当前缺口：[`settings/CONTINUE.md`](settings/CONTINUE.md)
- 细计划（待校准）：[`settings/NEXT.md`](settings/NEXT.md)
- 启动按键：[`settings/PLAY.txt`](settings/PLAY.txt)
- 路线图（待审）：[`reports/20270101/PROJECT-AUDIT-ROADMAP.md`](reports/20270101/PROJECT-AUDIT-ROADMAP.md)
- 代码评审（已并入）：[`review/20261231-runtime-review/FINAL.md`](review/20261231-runtime-review/FINAL.md)
- 上午 / 晚上 / 合并：[`reports/20270101/SUMMARY-AM.md`](reports/20270101/SUMMARY-AM.md)、[`SUMMARY-EVENING.md`](reports/20270101/SUMMARY-EVENING.md)、[`MERGED.md`](reports/20270101/MERGED.md)
- 清理报告：[`reports/20270101/99dabf31-lowpoly-purge.md`](reports/20270101/99dabf31-lowpoly-purge.md)
- 旧交接：[`HANDOFF_20261229.md`](HANDOFF_20261229.md)

子代理额度在本次交接前已用尽。名册里的人以后可以继续用，不要新开。

---

## 6. Bones 技能与 MCP（已安装的事实）

### 6.1 技能

- 仓库真源：`.cursor/skills/bones/`（33 个文件，**已被 git 跟踪**；`SKILL.md` + 24 个 `references/*.md` + `game.mjs`/`answers.test.mjs`/`reading.md`）。旧版完整正文曾归档在本文件第 6 节，重写后不再重复粘贴，以仓库文件为准。
- **Command Code（当前代理）用户级已安装**：`C:\Users\12257\.commandcode\skills\bones\`（从仓库 `.cursor` 版复制，33 文件）。`cmdc skills list` 显示全局 `bones`。原 `.agents/skills/bones` 重复副本已在第二轮清理删除（需要时可用引擎 `tools/install-skill.sh --agent agents --copy` 重建）。
- 引擎自带技能在 `C:\World\bones-games-engine\skills\bones\`（32 文件，`SKILL.md` 与仓库版哈希不同；引擎升级后可重新复制或跑安装脚本更新，更新前先 diff）。
- 技能要点：改 Blood/场景前先 `tools/bones guide|api|check`，不要先翻引擎源码；验收用 Windows exe 的截图/日志。

### 6.2 MCP

- 项目配置：`.cursor/mcp.json`（**未跟踪，含本机绝对路径与 MSVC/SDK 环境变量，不要提交**）。
- Command Code 用户级配置：`C:\Users\12257\.commandcode\mcp.json`，服务器名 `bones`，`transport=stdio`，命令 `node C:\World\bones-games-engine\tools\bones mcp`，`cwd=C:\World\bones-games-engine`，环境变量与 `.cursor/mcp.json` 完全一致（`BLOOD_TOOLCHAIN=0.0.28`、`BLOOD_STD_STORE`、`BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe`、`BONES_WASM_LD`、`INCLUDE`、`LIB`、`PLAYWRIGHT_BROWSERS_PATH`、`CHROME` 等）。
- 已验证：MCP `initialize` 返回 `bones 0.11.0` / 协议 `2024-11-05`，`tools/list` 返回 **58 个工具**；从引擎目录和 `C:\World` 启动都成功（不依赖 cwd）。
- 58 个工具按真名分组：帮助/项目 `api docs guide list new review`；质量/构建 `check test lint build go preflight`；运行/验收 `run play playtest screenshot sheet look compare stop status log profile record state set call time players`；世界/场景 `terrain town pieces level world scene seq character`；资产/表现 `assets model sculpt mat sprite style sound vfx video font words`；功能/其他 `ui feature mod organ graft team join puppet phone pack`。
- 命令行等价物：`node C:\World\bones-games-engine\tools\bones <tool> ...`（在引擎目录执行），例如 `node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene`。
- **生效条件**：MCP 与新技能在**新开 Command Code 会话/重启后**才进入代理工具表；当前会话可用 CLI 与直接读文件完成同等操作。Cursor/Grok 继续读 `.cursor/mcp.json` 与 `.cursor/skills/bones`。

---

## 7. 参照目录（两个外部项目和两个 Bones 图）

这里列出完整专题目录和当前任务的入口。每个专题目录都有 `README.md`、`SOURCES.txt`、`src/`。原仓只读，GPL 源码不能拷进本仓库。

### 7.1 Veloren（外部项目一）

- 原仓：`C:\World\refs\veloren`
- 拆解图：`C:\World\refs\veloren-map`
- 版本：Veloren 0.18.0，commit `7dc1175`，GPL-3.0-or-later
- 入口：`C:\World\refs\veloren-map\INDEX.md`、`GAPS.md`

完整专题目录：

`ai-agents`、`animation`、`assets-pipeline`、`audio`、`camera`、`character-states`、`chat-social`、`client-sync`、`combat-block-parry`、`combat-melee`、`combat-ranged-magic`、`common-base-frontend`、`controller-physics`、`crafting`、`creatures-bodies`、`ecs-state`、`i18n`、`input-controls`、`lod`、`menu-session`、`mounting-pets`、`network`、`persistence-save`、`plugins`、`query-server`、`render-scene`、`rpg-buffs`、`rpg-combo`、`rpg-energy-stamina`、`rpg-health`、`rpg-inventory-loadout`、`rpg-poise`、`rpg-skills-stats`、`rtsim`、`server-cli`、`server-tick`、`trade-economy`、`ui-hud`、`weather`、`workspace-crates`、`world-caves`、`world-sites-structures`、`world-terrain`。

当前任务怎么查：

| 任务 | 先读 |
| --- | --- |
| 挥砍、连击、动作阶段 | `combat-melee`、`character-states`、`rpg-combo` |
| 弹反、格挡、反击 | `combat-block-parry` |
| 持武、武器挂点、装备槽 | `animation`、`assets-pipeline`、`rpg-inventory-loadout` |
| 架势、耐力、生命 | `rpg-poise`、`rpg-energy-stamina`、`rpg-health` |
| 相机、输入 | `camera`、`input-controls`、`controller-physics` |
| 城镇、洞穴、地形 | `world-sites-structures`、`world-caves`、`world-terrain` |
| AI、服务器模拟 | `ai-agents`、`rtsim`、`server-tick` |

### 7.2 OpenMW（外部项目二）

- 原仓：`C:\World\refs\openmw`
- 拆解图：`C:\World\refs\openmw-map`
- 版本：OpenMW 0.53.0，commit `ad93aae`，GPL-3.0
- 入口：`C:\World\refs\openmw-map\INDEX.md`、`GAPS.md`、`SOURCES.txt`

完整专题目录：

`audio`、`camera`、`compiler-interpreter`、`controls`、`crash-debug`、`creatures-npc`、`engine-loop`、`esm-loader`、`esm3-records`、`esm4-records`、`files-runtime`、`lua-scripts`、`misc-runtime`、`mwanimation`、`mwbase-interfaces`、`mwclass-actors`、`mwclass-items`、`mwdialogue-journal`、`mwgui-hud`、`mwgui-windows`、`mwinput`、`mwmechanics-ai-actors`、`mwmechanics-combat`、`mwmechanics-disease-effects`、`mwmechanics-skills`、`mwmechanics-spell-magic`、`mwmechanics-stats`、`mwphysics`、`mwrender`、`mwscript-mwscript`、`mwstate-save`、`mwworld-cells`、`mwworld-inventory`、`nif-assets`、`opencs-editor`、`pathfinding-navmesh`、`sceneutil-resource`、`settings-fallback`、`terrain-esmterrain`、`tools-apps`、`vfs-bsa`、`weather-time`。

当前任务怎么查：

| 任务 | 先读 |
| --- | --- |
| 持武、盾、武器骨骼、DrawState | `mwanimation`、`mwclass-items`、`mwworld-inventory` |
| 近战、格挡、命中帧 | `mwmechanics-combat`、`mwphysics` |
| 敌人 AI | `mwmechanics-ai-actors`、`creatures-npc` |
| 单元格、室内外、库存 | `mwworld-cells`、`mwworld-inventory` |
| 地形、导航、碰撞 | `terrain-esmterrain`、`pathfinding-navmesh`、`mwphysics` |
| 相机、渲染、天气 | `camera`、`mwrender`、`weather-time` |
| 引擎循环、输入 | `engine-loop`、`mwbase-interfaces`、`controls`、`mwinput` |

### 7.3 Bones 玩法图

- 根：`C:\World\refs\bones-play-map`
- 入口：`INDEX.md`、`GAPS.md`
- 完整专题目录：

`character-adopt`、`creatures-bodies-ai`、`dogfight-combat-camera`、`engine-play-docs`、`kit-hero-grip`、`lakeside-scene`、`mechanics-combo-guard-pursuit`、`mechanics-health-stamina`、`mechanics-inventory-loadout`、`mechanics-samples`、`planted-walk`、`start-first-look`、`start-third-camera-walk`、`start-top-grip-sword`。

当前任务怎么查：

- 持武：`kit-hero-grip`、`start-top-grip-sword`
- 连击、格挡窗、追击：`mechanics-combo-guard-pursuit`
- 生命、耐力：`mechanics-health-stamina`
- 装备栏：`mechanics-inventory-loadout`
- 第三人称相机：`start-third-camera-walk`
- 角色 adopt：`character-adopt`

### 7.4 Bones 城镇和地下图

- 根：`C:\World\refs\bones-world-map`
- 入口：`INDEX.md`、`GAPS.md`
- 完整专题目录：

`camera-collision`、`engine-docs`、`isle-crypt-underground`、`lakeside-scene`、`shared-world-realm`、`show-isle-floating`、`show-worlds-street`、`start-world-hill`、`terrain-height`、`town-streets-interiors`、`zones-walk`。

当前任务怎么查：

- 可进屋、门、街道：`town-streets-interiors`
- 地下、dungeon、挖坑盖盖：`isle-crypt-underground`
- 相机碰撞：`camera-collision`
- 地形高度：`terrain-height`
- 跨区和洞穴入口：`zones-walk`

### 7.5 派工时怎么写

不要只写“去参考别人”。正文至少带：参照目录完整路径、具体专题和文件、具体完成目标、验收图或日志。

```text
参照 C:\World\refs\bones-world-map\isle-crypt-underground 的 README.md 和 src/。
目标：把诊所东侧入口做成能下到 y<0 的地下迷宫。
验收：入口图、y<0 日志、地下室内图。
```
