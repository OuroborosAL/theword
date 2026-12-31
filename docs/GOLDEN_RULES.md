# 项目规则与开工引导

日期：2026-12-31。读者：以后每天只攻一个模块的人。

本文只收以后还会反复用到、并且会同时影响多个模块的规则。一次性事故、已经消失的旧路线、通用 git 习惯，不写进这里。

配套文件：

- 当天做什么：[`MODULES.md`](MODULES.md)
- 派谁去做：[`AGENTS.md`](AGENTS.md)
- 怎么玩、怎么启动：[`settings/PLAY.txt`](settings/PLAY.txt)
- 编译环境：[`BONES_WINDOWS_TOOLCHAIN.md`](BONES_WINDOWS_TOOLCHAIN.md)
- 分路旧回顾：`docs/reports/`，只作档案

---

## 1. 当前产品

当前只做一件事：玩家用手柄操作的魂类切片 `theword_walk.exe`。场面是赛博朋克都市废土。地图是 `world_wasteland_city`。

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

步行同步的最小集合：

```powershell
Copy-Item C:\World\theword-git\view\walk\*.blood C:\World\bones-games-engine\games\theword_walk\ -Force
Copy-Item C:\World\theword-git\view\assets\world_wasteland_city.scene C:\World\bones-games-engine\games\theword_walk\assets\ -Force
Copy-Item C:\World\theword-git\view\assets\city C:\World\bones-games-engine\games\theword_walk\assets\city -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\souls-cast C:\World\bones-games-engine\games\theword_walk\assets\souls-cast -Recurse -Force
```

场景若还引用 `kenney`、`wasteland`、`fonts`，按 [`view/walk/README.md`](../view/walk/README.md) 一并同步。

---

## 3. 怎样才算做完

同一改动要同时看到四层：

1. 真源已改
2. 引擎副本已同步
3. exe 时间戳已更新
4. 原生截图或日志能证明新行为

规则：

1. 计划句子、旧 README、旧截图路径，都不能代替当天磁盘。
2. 截图要打开看。文件名还在、画面仍是上一版，等于没验收。
3. 验收看 Windows exe 的运行结果。无窗截图用 `BONES_HEADLESS=1`、`BONES_FRAMES`、`BONES_SHOT`。
4. 这台 Windows 上，Bones 的 `tools/bones screenshot` 和 `bones character adopt` 会走浏览器构建。取证改跑 exe。角色映射用 `build\character.exe`。进游戏用运行时 `cast.adopt`。
5. 每帧要走到 `k.speak()` 和 `k.show()`，无窗截图和按帧退出才会发生。
6. 中断后续做，先重读磁盘。

完成定义必须能被一张图、一条日志证伪。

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
3. Bones 读 GLB 时，不会自动带上旁边的 `Textures/colormap.png`。场景用到的 GLB 要把贴图嵌进去。FBX 才会带旁边贴图。
4. 贴图边长不超过 2048。
5. DAE、BLEND 要先转换，再写进 `.scene`。
6. 模型进城市后要按世界尺寸看。Kenney 默认大约 1 米，进城要放大。放大后的楼是实体，会挡路，也会挡镜头。
7. 路、车、灯、小垃圾可以 `tags=ghost`。地标楼保持实体。主路要留出能走、能转镜头的宽度。
8. 角色进游戏后看截图比例和身高。adopt 日志成功，只证明映射跑过。当前切片用成人身体。
9. 武器挂在 `Hero.grip` 上。网格高度和朝向要按第三人称截图来收。侧对镜头时也要能认出是剑。
10. 城市很密时，先画玩家、武器、敌人，再画城市，角色才挤得进绘制批次。
11. 所有下载走直连。清空 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 及其小写形式。`curl` 加 `--noproxy "*"`。不走本机 `127.0.0.1:7897` 或其他代理。

---

## 6. 地图、坐标、镜头

步行地图以 `view/assets/world_wasteland_city.scene` 为准。旧的 36 m 圆环场景留在盘上，给已冻结的观察者用。两张图分开存放。

规则：

1. 出生点、地标、敌人位置，编步行程序前重读场景。
2. HUD 地名钉写在步行 Blood 的 `place_pos` 里。场景挪了楼，就要改钉。
3. 出生点要落在本街区。不要落进别的地标到达半径。
4. 第三人称镜头会撞楼、贴地、丢角色。改碰撞、路宽或地标后，要再走一遍并截图。
5. 先定镜头要看清什么，再定路宽和楼距。

---

## 7. Blood 写这个游戏时会反复撞上的限制

1. `Game` 里场景关卡已经叫 `level`。RPG 等级用别的名字，例如 `rank`。
2. `u32` 没有 `.min()`。比较后手写。
3. `let u = g.k.ui` 会移走界面。先把要用的值取出来，再拿 `ui`。
4. `kit.Kit.open` 的 `assets:` 指向同步后的 `games/theword_walk/assets`。
5. 步行包入口是 `theword_walk.main`。

---

## 8. 每天怎么做

1. 读本文，再读 [`MODULES.md`](MODULES.md)，确认今天的模块编号和文件边界。
2. 从 [`AGENTS.md`](AGENTS.md) 对应分类里挑选已经做过同类任务的子代理。不新开子代理。
3. 从最新 `main` 拉 `mod/<编号>-<短名>`。
4. 只改该模块名下的文件。同一文件同一时刻只给一路改。
5. 场景归场景，步行 Blood 归步行。一方改了出生或地标，另一方必须重读场景再编。
6. 做完本模块的完成定义：同步、编译、取证、把该模块文档改到当前磁盘。
7. 合并回 `main`。用户要求上传时再推送。
8. 前一个模块没合并，不开下一个。一天做不完，第二天继续同一模块。

交回时写清：改了哪些路径，跑了哪条命令，截图或日志在哪，还剩什么。

---

## 9. 开工检查单

1. 读本文、`MODULES.md`、`AGENTS.md`。
2. `git status`，确认分支。
3. 重读该模块相关的源码、场景、exe 时间戳。
4. 核对手柄、编译变量、同步副本。
5. 做完后按第 3 节取证。
6. 按第 8 节交回。
