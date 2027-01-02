# 项目规则与开工引导

日期：2027-01-01。读者：以后每天只攻一个模块的人。

本文只收以后还会反复用到、并且会同时影响多个模块的规则。一次性事故、已经消失的旧路线、通用 git 习惯，不写进这里。

配套文件：

- 当天做什么：[`MODULES.md`](MODULES.md)
- 派谁去做：[`AGENTS.md`](AGENTS.md)
- 怎么玩、怎么启动：[`settings/PLAY.txt`](settings/PLAY.txt)
- 编译环境：[`BONES_WINDOWS_TOOLCHAIN.md`](BONES_WINDOWS_TOOLCHAIN.md)
- Bones 技能：`.cursor/skills/bones/SKILL.md`
- 分路旧回顾：`docs/reports/`，只作档案
- 开源游戏参照：[`docs/reference/README.md`](reference/README.md)

---

## 1. 当前产品

当前只做一件事：玩家用手柄操作的魂类切片 `theword_walk.exe`。作品标签（用户 2027-01-01 明确）：**黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情**；设定为**高科技文明在末日之后的黑暗奇幻世界**（旧文档的“赛博朋克都市废土”仅指城市街区的表层景观）；美术追求精致高模、真实建筑、机械生物、怪兽、龙。地图是 `world_wasteland_city`。

观察者窗口、导演命令、本地 LLM 推演一起冻结。旧程序和旧局留在盘上。用户重新点名之前，不开这些分支。

步行层是新角色，走到地点只改 HUD。它不写 `runs/`，也不调用 `move_agent`。

---

## 2. 两套目录

| 角色 | 位置 |
| --- | --- |
| 游戏源码与资产真源 | `C:\World\theword-git\view\` |
| 编译、运行、截图 | `C:\World\bones-games-engine\` |
| 步行同步副本 | `games\theword_walk\` |
| 成品程序 | `build\theword_walk.exe` |

规则：

1. 改 `view/` 里的真源。引擎目录里的同名文件是副本。
2. 改完先同步本模块文件，再在 Bones 检出里 `blood check` / `blood build`。
3. 只同步本模块用到的文件。整树覆盖 `view/assets` 会踩到别人的资产。
4. 编译环境以工具链文档为准。新开的 shell 先确认 `BLOOD_CC`、`BLOOD_STD_STORE`、`INCLUDE`、`LIB`。缺了会报成像源码错误。
5. `SDL3.dll` 必须在 exe 旁边。
6. PATH 上的 `blood` 启动器若报工具链未安装，改用工具链文档里的 `C:\Users\12257\AppData\Local\Blood\toolchains\v0.0.30\bin\blood.exe`。不要先改源码。

步行同步的最小集合：

```powershell
Copy-Item C:\World\theword-git\view\walk\*.blood C:\World\bones-games-engine\games\theword_walk\ -Force
Copy-Item C:\World\theword-git\view\assets\world_wasteland_city.scene C:\World\bones-games-engine\games\theword_walk\assets\ -Force
Copy-Item C:\World\theword-git\view\assets\city C:\World\bones-games-engine\games\theword_walk\assets\city -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\souls-cast C:\World\bones-games-engine\games\theword_walk\assets\souls-cast -Recurse -Force
```

场景若还引用 `kenney`、`wasteland`、`fonts`，按 [`view/walk/README.md`](../view/walk/README.md) 一并同步。

---

## 2.1 Bones 技能加速路径

Bones 技能和 `user-bones` MCP 是本项目改游戏、查引擎、看图的快路径。用户的命令先转成技能任务，再动手。

技能文件：

- 项目：`C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- 引擎检出：`C:\World\bones-games-engine`
- MCP：`user-bones`，命令与 `node tools/bones` 同名

规则：

1. 每次 Bones 相关任务先读技能。用户口头命令先改写成技能任务：模块编号、文件边界、技能命令、参照路径、完成目标、验收图。
2. 改代码前先问引擎：`api`、`guide --game theword_walk "要改的事"`、`docs`。需要现成模型、材料、声音时先 `assets search`。
3. 查接口用 `api` / `docs` / `check`。不先读 `engine/` 或 `library/` 源码。
4. 每次改完 Blood 或场景，先同步本模块文件，再 `bones check theword_walk`。
5. 小游戏、材质、角色、声音、模型用 MCP 的 `screenshot`、`mat`、`character`、`sound`、`model`。Windows 上这些工具走浏览器构建。
6. `theword_walk` 的最终验收仍看 Windows `theword_walk.exe` 的截图和日志。城市场景浏览器构建若在时限内起不来，取证改跑 exe，并在交回里写明。
7. MCP 环境必须带上 `BLOOD_STD_STORE`、`BLOOD_CC`、`BONES_WASM_LD`、`INCLUDE`、`LIB`、`ProgramFiles(x86)`、`CHROME`。缺了会报成像源码错误，或找不到浏览器。
8. 引擎更新只走 `C:\World\bones-games-engine` 的 `git pull`，然后 `blood pkg fetch`。不下载安装包或源码压缩包。
9. 从引擎覆盖安装技能后，检查 `SKILL.md` 的 YAML 头。`description` 里若有冒号，必须加引号。

命令对照：

| 要做的事 | 技能命令 |
| --- | --- |
| 查接口 | `bones api kit.Hero` · `bones api --find "shake the camera"` |
| 改现有游戏 | `bones guide --game theword_walk "跳跃"` |
| 类型检查 | `bones check theword_walk` |
| 找现成资产 | `bones assets search "garden chair"` |
| 小游戏或工具出图 | `bones screenshot starter --web` |
| 城市步行最终验收 | `theword_walk.exe` + `BONES_HEADLESS=1` `BONES_SHOT` |

---

## 3. 怎样才算做完

同一改动要同时看到四层：

1. 真源已改
2. 引擎副本已同步
3. exe 时间戳已更新
4. 原生截图或日志能证明新行为

规则：

1. 计划句子、旧 README、旧截图路径，都不能代替当天磁盘。
2. 截图要打开看。文件名还在、画面仍是上一版，等于没验收。验收某件新道具时，镜头必须对准那件道具。沿街主镜头看不见，就不能写成已经能看见。
3. 验收看 Windows exe 的运行结果。无窗截图用 `BONES_HEADLESS=1`、`BONES_FRAMES`、`BONES_SHOT`。中间看图先走第 2.1 节的技能工具。
4. 这台 Windows 上，Bones 的 `tools/bones screenshot` 和 `bones character adopt` 会走浏览器构建。`theword_walk` 的最终取证仍跑 exe。角色映射用 `build\character.exe`。进游戏用运行时 `cast.adopt`。
5. 每帧要走到 `k.speak()` 和 `k.show()`，无窗截图和按帧退出才会发生。
6. 中断后续做，先重读磁盘。
7. 子代理交回后，主会话打开截图和日志验收。子代理自述通过不算数。

完成定义必须能被一张图、一条日志证伪。

### 3.1 动作与时间窗

1. 复杂动作先写阶段表。玩家挥砍和 Boss 招式都要有前摇、出手、收招。伤害在出手帧结算，阶段写日志。只播一条动画，不算完成动作状态。
2. 弹反、反击这类时间窗，要按当前这一招的阶段时刻打开，不套一个全局固定窗口。
3. 时间窗至少验收四条：完美或成功、普通成功、早按或窗外失败、按住仍有普通行为。只验成功，不算完成。
4. Boss 先做最小招式表：名字、前摇、出手、收招、伤害、距离、阶段切换。行为树和更多模型后置。
5. 挥砍图只能证明阶段和武器可见，不能证明柄在拳头里。握持另按包围盒、柄心和侧背视验收。

---

## 4. 手柄

操作以手柄为第一优先。键盘鼠标是后备。新增动作时，`k.bind` 同时给键和 `PAD_*`。每帧调用 `k.pads_page()`。

Bones 的手柄读取分两条路：

| 运行方式 | 实体手柄 |
| --- | --- |
| 开窗 | 直接读 |
| 无窗 | 默认不读；要读必须设 `BONES_PADS=1` |

规则：

1. 查手柄先问三件事：Windows 是否列出设备，这次是开窗还是无窗，无窗有没有 `BONES_PADS=1`。
2. 无窗日志写 `walk: no pad`，只说明这次运行没读到手柄。
3. 手感以开窗实按为准。脚本或无窗日志只能证明映射写进了代码。

---

## 5. 资产进游戏

文件在盘上、能加载、能上色、画面认得出来，是四件分开的事。下载成功只证明第一件。

规则：

1. 只收 CC0 或明确可再分发的包。留下许可和来源。进游戏的包要能指出作者。
2. 先入 `view/assets/packs/`。场景和游戏只引用子集，例如 `view/assets/city/`、`view/assets/souls-cast/`。
3. Bones 读 GLB 时，不会自动带上旁边的 `Textures/colormap.png`。场景用到的 GLB 要把贴图嵌进去。FBX 才会带旁边贴图。进城只拷自包含 GLB，不要引用 sidecar glTF。
4. 贴图边长不超过 2048。网格只用 `TEXCOORD_0`。不要 Draco、meshopt、Basis。
5. DAE、BLEND 要先转换，再写进 `.scene`。本机没有转换器时，清单里写明未转换。
6. 模型进城市后要按世界尺寸看。Kenney 默认大约 1 米，进城要放大。Poly Haven 一类摄影测量模型已经是真实尺寸，场景用 `scale=1`。先量世界包围盒和原点，再摆。放大后的楼是实体，会挡路，也会挡镜头。
7. 路、车、灯、小垃圾可以 `tags=ghost`。地标楼保持实体。主路要留出能走、能转镜头的宽度。超过约 15 万三角面的立面、成组电线杆、吊车只作稀摆地标。
8. 角色进游戏后看截图比例和身高。adopt 日志成功，只证明映射跑过。当前切片用成人身体。已经 adopt 并导出的 Rocketbox GLB 关节名已是 Bones 名，游戏里不要再传 `quaternius.map`，也不要传旁边给原 FBX 用的 Bip01 `.map`。
9. 武器挂在 `Hero.grip` 上。先量包围盒和柄心。原点不在柄上时，只按高度缩放会让剑离开拳头。侧对镜头时也要能认出是剑。
10. 城市很密时，先画玩家、武器、敌人，再画城市，角色才挤得进绘制批次。
11. 所有下载走直连。清空 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 及其小写形式。`curl` 加 `--noproxy "*"`。不走本机 `127.0.0.1:7897` 或其他代理。
12. 大文件下载前先测主机速度。这台机器上优先用高于约 200 KB/s 的直连主机。慢主机上的大 zip 会把整天耗掉。
13. FBX 旁路贴图先看加载器肯不肯收这个名字。Bones 会丢掉超过两级 `..` 的相对路径。只把 TGA 放到模型旁边不够。

### 5.1 删除资产

1. 删除前先列出场景和代码的引用。真源和引擎副本一起处理。分清当前主线和冻结场景。
2. 当前主线仍引用的文件，先替换再删。用户明确要求淘汰、且当前主线已不引用的，才直接删。
3. 删完复查当前主线：引用缺失为 0，`bones scene check` 为 0 errors。冻结场景若仍写旧路径，也要在报告里点名，不能写成全项目都不缺文件。
4. 清理报告写清删了什么、留了什么、释放多少、许可和来源在哪里查。下载 zip 和淘汰模型不留在场景目录里占位置。

---

## 6. 地图、坐标、镜头

步行地图以 `view/assets/world_wasteland_city.scene` 为准。旧的 36 m 圆环场景留在盘上，给已冻结的观察者用。两张图分开存放。

规则：

1. 出生点、地标、敌人位置，编步行程序前重读场景。
2. HUD 地名钉写在步行 Blood 的 `place_pos` 里。场景挪了楼，就要改钉。
3. 出生点要落在本街区。不要落进别的地标到达半径。
4. 第三人称镜头会撞楼、贴地、丢角色。改碰撞、路宽或地标后，要再走一遍并截图。
5. 先定镜头要看清什么，再定路宽和楼距。

### 6.1 可进屋建筑与地下空间

1. 用户要“能走进去”的建筑，用 `town` 的 `building` 或真实室内几何。外壳、几个块、远景立面都不算。
2. 建筑完成要看两张证据：人跨过门洞，以及室内截图。室内要有地板、墙、门窗或家具。室外全景不能代替。
3. 地形是连续高度场。地下空间不能靠把盒子埋在地形下。用 `dungeon.Recipe` 生成，配合 `town.Edit.Pad`、`phys.World.reheight` 和 `worlds.lid` 留洞，再把迷宫碰撞加进关卡。
4. 第三人称地下空间用 `d.shape(dungeon.Look {})`，`cut` 保持 `0.0`。`cut > 0` 会截短墙并去掉天花板，只适合俯视。
5. 地下完成要同时看见入口、低于地面的位置日志，以及地下室内图。只在地面走到洞口，不算完成。

---

## 7. Blood 写这个游戏时会反复撞上的限制

1. `Game` 里场景关卡已经叫 `level`。RPG 等级用别的名字，例如 `rank`。
2. `u32` 没有 `.min()`。比较后手写。
3. `let u = g.k.ui` 会移走界面。先把要用的值取出来，再拿 `ui`。
4. `kit.Kit.open` 的 `assets:` 指向同步后的 `games/theword_walk/assets`。
5. 步行包入口是 `theword_walk.main`。

---

## 8. 参照目录

完整分解在仓库外，只读，不把 GPL 源码拷进本仓库：

- Veloren：`C:\World\refs\veloren-map\`，先读 `INDEX.md` 和 `GAPS.md`
- OpenMW：`C:\World\refs\openmw-map\`，先读 `INDEX.md` 和 `GAPS.md`
- Bones 玩法：`C:\World\refs\bones-play-map\`，先读 `INDEX.md` 和 `GAPS.md`
- Bones 城镇地下：`C:\World\refs\bones-world-map\`，先读 `INDEX.md` 和 `GAPS.md`
- 原仓：`C:\World\refs\veloren`、`C:\World\refs\openmw`、`C:\World\bones-games-engine`。地图里若只有头文件或摘录，回原仓读实现

规则：

1. 每次派任务，正文必须写具体参照文件、具体完成目标、验收用的截图或日志。只写「去对照别人」不够。
2. 先读该目录的 `README.md`，再读 `src/` 或原仓源文件，最后对照我们自己的代码。读完就改，不在对照上耗着。

3. 武器挂点和动作至少对照这些目录：
   - 持武：`bones-play-map\kit-hero-grip`、`bones-play-map\start-top-grip-sword`、`veloren-map\assets-pipeline`、`veloren-map\animation`、`openmw-map\mwanimation`、`openmw-map\mwworld-inventory`
   - 动作状态：`bones-play-map\mechanics-combo-guard-pursuit`、`veloren-map\character-states`、`veloren-map\combat-melee`、`veloren-map\combat-block-parry`、`openmw-map\mwmechanics-combat`
4. 地图和镜头至少对照：`bones-world-map\town-streets-interiors`、`bones-world-map\isle-crypt-underground`、`bones-world-map\camera-collision`、`veloren-map\world-sites-structures`、`veloren-map\world-caves`、`openmw-map\mwworld-cells`、两边的 `camera`
5. 旧目录 `C:\World\refs\catalog\` 只是抽样，不能代替全图。

---

## 9. 每天怎么做

1. 读本文，再读 [`MODULES.md`](MODULES.md)，确认今天的模块编号和文件边界。
2. 把用户命令转成技能任务：先读 Bones 技能，再写模块、文件边界、技能命令、参照、目标和验收图。
3. 从 [`AGENTS.md`](AGENTS.md) 对应分类里挑选已经做过同类任务的子代理。不新开子代理。
4. 从最新 `main` 拉 `mod/<编号>-<短名>`。
5. 只改该模块名下的文件。同一文件同一时刻只给一路改。
6. 场景归场景，步行 Blood 归步行。一方改了出生或地标，另一方必须重读场景再编。
7. 派工时附上第 8 节对应的参照文件，并写清完成目标和验收图。
8. 做完本模块的完成定义：同步、编译、取证、把该模块文档改到当前磁盘。主会话打开截图验收。
9. 合并回 `main`。用户要求上传时再推送。
10. 前一个模块没合并，不开下一个。一天做不完，第二天继续同一模块。

交回时写清：改了哪些路径，跑了哪条命令，截图或日志在哪，还剩什么。

---

## 10. 开工检查单

1. 读本文、`MODULES.md`、`AGENTS.md`、Bones 技能。
2. 把用户命令转成技能任务。
3. `git status`，确认分支。
4. 重读该模块相关的源码、场景、exe 时间戳。
5. 打开第 8 节里该任务对应的参照目录。
6. 先 `api` / `guide` / `check`，再改真源。
7. 核对手柄、编译变量、同步副本、MCP 环境。
8. 做完后按第 3 节取证。
9. 按第 9 节交回。

---

## 11. 总结和交接

1. 总结写错误现象、根因、怎么克服、以后怎样更快更准、最少验收证据。完成功能清单和工作量不是总结。
2. 每份总结写清覆盖时段和核对磁盘的时刻。早上、凌晨收束、晚上不能互相冒充。
3. 规则类总结写进本文。某一时刻的产品现状写进 `docs/reports/<日期>/MASTER.md`。前者是以后反复用的规则，后者是当时磁盘，不互相代替。
4. 合并总结要等最后一批子代理交回后再更新。早期稿里已经过时的状态，要加注并指向新稿，不把旧句子继续当结论。
5. 合并稿也按错误和规则组织。计划、已经完成的实现、尚未验收的清理分开写，但不拿完成清单代替教训。
6. 用户交付的是合并后的正文和路径。只给链接、只给十行摘要，不算把总结交完。

---

## 12. 今天用返工换来的规则

### 12.1 把动画当状态

错：轻重共用现成挥砍，没有前摇，弹反也只有按住吸收。

因：把播动画当成动作状态，把按键按住当成整个输入。

解：动作先写阶段表，伤害在出手帧结算。按下沿和按住分开处理。

规：先阶段，后动画。时间窗同时验成功、普通、早按失败、按住共存。

### 12.2 把外壳当建筑

错：摆了低模楼壳和几个块，用户要的却是能走进去的建筑。

因：按物件数量验收，没有按用户说的“走进去”验收。

解：改用 `town` 的 `building`，跨进门洞，打开室内图。

规：从用户的动词反推完成定义。跨门洞和室内证据缺一不可。

### 12.3 把埋盒当地下

错：把盒子放在地形下，人仍在 `y=0`，场景检查报 buried。

因：以为摆网格就能切开连续高度场。

解：`dungeon.Recipe` 生成，配合地形重整和 `worlds.lid` 留洞，再加迷宫碰撞。

规：地下先做高度场开口，再放地下实体。验入口、`y<0`、地下室内图。

### 12.4 跨镜头抄参数

错：`dungeon.Look { cut: 2.7 }` 让第三人称地下只剩矮墙和浮板。

因：没看参数用途，把俯视切割搬进第三人称。

解：`dungeon.Look {}`，`cut` 保持 0。

规：先 `api` 看默认值和适用镜头，再改参数。用目标镜头验收。

### 12.5 按目录删资产

错：按“低模目录”删，可能踩到冻结场景；第一轮还漏了低模角色包。

因：没有先按引用分类，真源和引擎副本也没有一起核。

解：列引用，分当前主线和冻结场景，真源和副本一起删，最后复查当前主线。

规：按引用删，不按文件名猜。当前主线缺失 0 不等于全项目无缺。

### 12.6 把工作清单当总结

错：总结写成做了哪些功能、多少文件、多少截图。

因：把进度盘点当成经验交接。

解：每条改成错误、根因、克服、规则、最少证据。

规：以后先问“这个错误下次怎么不再发生”。答不上来，这条不写进总结。

### 12.7 没收齐就合并

错：子代理还在写，合并稿就先下了结论。

因：只看启动状态，没有等实际文件和交回。

解：等最后一批人交回，再改合并稿。

规：合并前核文件时间和正文。早稿加注，不继续当现状。

### 12.8 在低收益抛光里耗住

错：握持反复改图，挥砍可见被当成柄已在拳头里。

因：没有新的测量，也没有停手条件。

解：先量包围盒和柄心；做不动就停，转主线。

规：同一问题两轮没有新证据，就停或换方法。侧背视和挥砍图分开验收。

### 12.9 拿旧图和旧文档当现状

错：截图文件名没变，文档时间还是旧的，却当成新结果。

因：没有先重读源码、场景、exe 和实际图片。

解：每次先读磁盘和时间戳，再打开新图。

规：结论前面写核对时刻。旧稿只作档案。

### 12.10 上传前不看暂存区

错：为了“全部上传”，把 `_dl`、`_probe`、`_tools`、`adopt` 和数 GB 资产一起暂存，推送很久。

因：把本地有什么等同于应该上传什么。

解：先 `git add -u` 和明确路径，再核暂存区。大文件、缓存、私钥分别排除。用户说不传资产后，把完整资产提交留在本地备份分支，`main` 改成无资产包快照。

规：上传前同时看四件事：分支基点、暂存文件名单、单文件大小、用户到底要哪类文件。
