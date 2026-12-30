# 完成计划：双入口

日期：2026-12-30 18:42。读者：一个人加编码代理。本文件只规划。改计划时不改 `crates/` 与 `view/` 源码。

后文步骤从**当前磁盘状态**接着做。已经完成的装配、50 回合离线局、观察者窗口、导演切片、18:05 路砖截图、声音接线、废土步行切片，当作已有实验结果保留。

## 产品定义

本阶段有两个可玩入口。两套世界内容共用同一套模拟栈。

- **入口 A：观察者 / 导演。** 程序是 `theword_view.exe`，用 `THEWORD_RUN` 指向一局导出。打开一局、拨事件、跟角色、读事件。导演手段是已有 CLI：`inject`、`rewind`、`inspect`。画面层永不写运行目录。
- **入口 B：玩家操作的魂类切片。** 玩家进入赛博朋克都市废土地面，默认手柄：走路、转镜头、锁定、轻击/重击。程序是 `theword_walk.exe`。当前切片含出生点附近一名敌人。键盘鼠标是后备。
- **入口 C：本地 LLM 模拟。** 本阶段搁置。不安装、不拉起、不编写推理服务。本阶段 `chain` / `resume` 只带 `--offline`。

共用底座：

- 世界真源：`C:\World\theword-git`。确定性回合。落盘 `events.jsonl`、`state.json`、`material_pack.json`，以及画面只读件 `opening.json`、`view_pack.json`。
- 画面与建模：`C:\World\bones-games-engine`。游戏文件可以放在引擎目录外。观察者画面层源码在 `view/`。步行源码在 `view/walk`。
- 两套设定，各 **8 个地点、8 个人**：
  1. **高科技都市的废土末日**（废土）
  2. **黑暗奇幻中世纪**（奇幻）

离线规则模拟、观察者窗口、inject / rewind，作为已有实验结果保留。日常推进继续用 `chain --offline` / `resume --offline`。规划走规则回退，裁决走 `RuleAsk`。

地点数和人数保持 8 / 8。画面层只读。观察者交付包不再作为主线。不提交 git，除非用户另外明确要求。

玩法说明见 [`PLAY.txt`](PLAY.txt)。步行源码说明见 [`view/walk/README.md`](../../view/walk/README.md)。

## 现状（2026-12-30 18:42 对照磁盘）

已完成、当作实验结果保留：

- Windows 编译环境见 `docs/BONES_WINDOWS_TOOLCHAIN.md`。`C:\World\bones-games-engine\build\theword_view.exe` 时间戳 **2026-12-30 18:05:11**。`C:\World\theword-git\target\debug\app.exe` 时间戳 **2026-12-30 18:02:01**。`C:\World\bones-games-engine\build\theword_walk.exe` 时间戳 **2026-12-30 18:53:56**。
- 世界包装在 `worlds/wasteland/` 与 `worlds/darkfantasy/`。
- 废土 8 地点、8 人；奇幻 8 地点、8 人。`worlds/*/cards.yaml` 每人开局 `food: 80`。
- **步骤 1 已完成。** `runs/wasteland_50` 与 `runs/darkfantasy_50` 各 50 回合 `--offline`。`conservation_error == false`，无人死亡，八人停在开局地点，每人剩粮 30。对照局保持 turn 50。
- **步骤 2 已完成。** 观察者窗口能打开两套 50 回合局。
- **步骤 3 观察者画面已接到 18:05，并在 18:40 复看废土场景。** 18:05 截图：
  - `build\theword_view_wasteland_50.png`（18:05:16）：路砖可见，事件 **816**，筛选「全部可见事件」，提示「R 重载本局，F 切换筛选，I 查看账目全表」
  - `build\theword_view_darkfantasy_50.png`（18:05:17）：事件 **835**，雾夜，同样的筛选与提示
  18:34 起，废土场景给路砖、车辆和小型配景加上 `tags=ghost`，方便步行胶囊穿过圆环。地点建筑保持实体。三份废土场景此刻一致：`view/assets`、`games/theword_view/assets`、`games/theword_walk/assets`。18:40:21 的 `build\theword_view_after_walk_scene.png` 仍显示路砖和事件 816。奇幻场景写入了几块 `modular-dungeon-kit`。地点仍在半径 36 m 圆环上。加载器仍不读 `roads.yaml`。洞穴包 `modular-cave-kit` 没有 colormap，场景注明暂不使用。观察者 exe 仍是 18:05:11。
- **步骤 4 已完成窗口复验。** 记录在 `docs/settings/DIRECTOR_SLICE.md`。当前 `app.exe` 在 `inject` / `rewind` 成功后自动重导出素材包。dir3 副本：
  - `build\theword_view_wasteland_dir3_inject.png`：净水站主泵导演句，回合 50，事件 830
  - `build\theword_view_wasteland_dir3_rewind.png`：回合 40，事件 675
  - `build\theword_view_darkfantasy_dir3_inject.png`：夜禁钟导演句，回合 50，事件 850
  - `build\theword_view_darkfantasy_dir3_rewind.png`：回合 40，事件 684
  `runs/wasteland_50_dir3` 与 `runs/darkfantasy_50_dir3` 回退后都停在 turn 40。对照局仍是 turn 50。`--at-hour` 仍不把事件推迟到该小时，这是行为与说明不一致的缺口。
- **步骤 5 观察者界面已收束到当前截图。** 阵营、缺文件报错、F 三种筛选都在。
- **步骤 6 声音已写入 `view/theword_view.blood`。** 废土循环 `desert_wind_loop`，奇幻循环 `campfire_loop`。Tab / F / R 用 `ui_tick`；死亡用 `player_death`；导演或 inject 句用 `ui_success`。账目行不发声。18:05 无窗截图不能证明音量。
- **步骤 9 废土步行切片已接到当前截图与脚本日志。** 见下文入口 B。
- `docs/settings/PLAY.txt` 已写。观察者交付包不再作为主线。

入口 B 当前磁盘：

- 源码在 `view/walk/`：`theword_walk.blood`、`package.blood`、`start.blood`、`README.md`。引擎目录 `games/theword_walk/` 的 Blood 与源码一致。
- `theword_walk.exe` 时间戳 **18:53:56**。`SDL3.dll` 在同一目录。
- 默认手柄：左杆行走，右杆镜头，A 翻滚，B 后撤，X/RT 轻击，Y 重击，LB 锁定，Start 打开 Bones 手柄设置。键盘鼠标是后备。
- 出生截图 `build\theword_walk_wasteland.png`（18:54:24）：第三人称，敌人在前方，HUD 生命 5/5、敌人 4/4，底栏先写手柄提示。日志 `walk: no pad`。
- 战斗截图 `build\theword_walk_combat.png`（18:53:59）：敌人已倒下，玩家生命 4/5。
- 净水站截图 `build\theword_walk_water.png`（18:54:00）：HUD「你在：净水站」，镜头仍看见角色。
- 路砖和小型配景带 `tags=ghost`。实体建筑仍挡住胶囊：中央车站停在 `z≈-30.63`，地点原点 `z=-36`，大约再隔 5.4 m；净水站停在 `z≈32.61`，地点原点 `z=36`，大约再隔 3.4 m。HUD 到达半径 14 m，所以地名已经换成该地点。
- 源码写明：WASD 行走，鼠标转视线，Shift 奔跑，空格跳跃。走到地点只改 HUD「你在：…」，不写运行目录，不调用 `move_agent`。八个地点坐标落在 36 m 圆环上。这次脚本只走到中央车站和净水站。

入口 C 本地 LLM 模拟搁置。

## 目录约定

```text
C:\World\theword-git\
  docs\settings\PLAN.md
  docs\settings\PLAY.txt
  docs\settings\DIRECTOR_SLICE.md
  worlds\wasteland\
  worlds\darkfantasy\
  runs\wasteland_50\            50 回合对照，不要 inject
  runs\darkfantasy_50\
  runs\wasteland_50_dir2\       导演副本，已 rewind 到 40
  runs\darkfantasy_50_dir2\
  runs\wasteland_50_dir3\       自动导出复验副本，已 rewind 到 40
  runs\darkfantasy_50_dir3\
  view\                         观察者画面层
  view\walk\                    废土步行源码
  view\assets\world_wasteland.scene
  view\assets\world_darkfantasy.scene
  view\assets\kenney\           场景正在用的 Kenney GLB
  view\assets\packs\env-kits\   13 包 / 1364 GLB，未全部接入
  view\assets\ui\strings.zh.txt
  view\assets\sounds\

C:\World\bones-games-engine\build\theword_view.exe
C:\World\bones-games-engine\build\theword_walk.exe
```

同步观察者画面层：

```powershell
Copy-Item C:\World\theword-git\view\*.blood C:\World\bones-games-engine\games\theword_view\ -Force
Copy-Item C:\World\theword-git\view\package.blood C:\World\bones-games-engine\games\theword_view\ -Force
Copy-Item C:\World\theword-git\view\assets\* C:\World\bones-games-engine\games\theword_view\assets\ -Recurse -Force
```

不要对 `runs/wasteland_50` 或 `runs/darkfantasy_50` 再 `chain`。导演动作只打副本。当前 `inject` / `rewind` 会自动重导出素材包，然后按 `R`。

## 共用命令

入口 A，观察者：

```powershell
cd C:\World\bones-games-engine
$env:THEWORD_RUN = "C:\World\theword-git\runs\wasteland_50"
.\build\theword_view.exe
```

```powershell
$env:BONES_HEADLESS = 1
$env:BONES_FRAMES = 90
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_view_wasteland_50.png"
$env:THEWORD_RUN = "C:\World\theword-git\runs\wasteland_50"
.\build\theword_view.exe
```

入口 B，步行：

```powershell
cd C:\World\bones-games-engine
.\build\theword_walk.exe
```

经济货名继续用 `钱` / `粮食` / `物料`。50 回合局里八人未走路，是已知现象。不要为了刷移动去改判定闭集。

---

## 步骤 1 — 50 回合离线局（已完成）

不要重跑。

---

## 步骤 2 — 观察者窗口（已完成）

窗口能打开两套 50 回合局。18:05 截图停在最后非账本事件 816 / 835。

---

## 步骤 3 — 观察者地点画面（已接到 18:05）

已完成：Kenney 建筑 GLB 进场景，奇幻雾夜，废土 18:05 截图能看见路砖，事件 816。奇幻 18:05 截图事件 835。18:40 观察者复看截图仍看见路砖和事件 816。

仍记下的画面事实：

1. 地点仍是 36 m 圆环。加载器不读 `roads.yaml`。路砖按邻接铺在圆环地点之间，地点本身没有按路网重摆。
2. `modular-cave-kit` 仍未进场景。
3. 18:34 废土场景给路砖和小型配景加了 `tags=ghost`。观察者 exe 仍是 18:05 那一版。

观察者画面保持只读。本阶段不把重摆路网列为当前主线。

**不要：** 为验收去编 `model_demo`；把地点扩过 8 个。

---

## 步骤 4 — 导演切片（已完成）

已完成：dir2 在手动 export 后窗口能看见注入和回退。dir3 在不手动 export 的情况下，截图看见废土净水站导演句（回合 50 / 事件 830）和回退后的回合 40 / 事件 675；奇幻同样看见夜禁句和回合 40 / 事件 684。对照局未改。

仍开放的诚实缺口：

1. `--at-hour` 不推迟事件。事件会立刻进入当前回合时间线。

不要为这一缺口重跑 50 回合局。不要对 `runs/wasteland_50` 或 `runs/darkfantasy_50` 做 inject / rewind。

---

## 步骤 5 — 观察者界面收束（已完成到当前截图）

已完成：F 筛选、I 账目全表、阵营、缺 `THEWORD_RUN` / 缺包 / 坏包报错。

若还要改，只修截图里仍别扭的地方。

---

## 步骤 6 — 声音（源码已接线）

`view/theword_view.blood` 已接入设定环境声和短提示。资源在 `view/assets/sounds/`。18:05 的 `theword_view.exe` 在声音源码之后编出。无窗截图不能证明音量，须在 Windows 窗口里听。

---

## 步骤 7 — 观察者交付包（不再作为主线）

`PLAY.txt` 已有。把观察者 exe、`SDL3.dll`、画面资源、两套 50 回合导出打成一份，留作以后的包装工作。

---

## 步骤 8 — 本地 LLM 模拟入口（搁置）

本阶段搁置。不安装、不拉起、不编写推理服务。不跑不带 `--offline` 的 `chain` / `resume`。已有 50 回合局继续用规则回退结果。

---

## 步骤 9 — 废土步行切片（已接到当前截图）

入口 B。玩家操作魂类步行。第一切片只做废土：

1. 第三人称走路
2. 镜头
3. 走到废土地点

程序是 `C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 18:38:54。源码在 `view/walk`。

已验收：

- 出生截图 HUD「你在：废土旷野」
- 车站截图 HUD「你在：中央车站」
- 脚本走到中央车站和净水站
- 键位与第三人称镜头出现在截图底栏

仍记下的事实：多数地点建筑保持实体，角色会停在建筑前几米；HUD 到达半径 14 m。净水站水塔已改 `tags=ghost`，避免镜头掉到地面。本机这次没有检测到实体手柄。

地点数保持 8。画面层与步行层都不写观察者运行目录。

---

## 步骤 10 — 完成定义

1. 8 / 8 与两套 50 回合离线局。已满足。
2. 入口 A：原生观察者窗口能打开这两局。18:05 截图已满足观察主路径。路砖在废土截图里可见。地点仍在 36 m 圆环。
3. 导演切片：dir3 已在无手动 export 下看见注入和回退。`--at-hour` 仍缺。
4. 入口 B：废土第三人称走路、镜头、到达地点。出生与车站截图已在。脚本到达中央车站和净水站。
5. 入口 B 已有废土上的第一段魂类战斗：锁定、轻击、敌人还击、死亡重开。
6. 入口 C 本地 LLM 模拟搁置。
7. 画面层只读。保持。
8. 观察者交付包不再作为主线。
9. 不提交 git，除非用户另外明确要求。

---

## 明确不要做的事

- 不把 theword 并进 Bones，不把 Bones 整引擎 vendor 进 theword。
- 不恢复 Bevy 画面层。
- 不做浏览器、WASM、Playwright 验收。
- 不把 `model_demo` 检查列为本项目步骤。
- 不把 Bones `residents` 当成第二真源。
- 入口 B 当前只做废土上的第一段魂类战斗，不做奇幻地图、背包、升级、法术或多人。
- 不安装、不编写、不托管推理服务。本阶段不跑不带 `--offline` 的 `chain` / `resume`。
- 不让画面层写运行目录。
- 不为两套设定复制两套模拟内核。
- 不把 8 回合离线局当成 50 回合完成。
- 不重跑已经完成的 50 回合局，除非用户明确要求。
- 不把地点或人数扩过 8 / 8。
- 不提交 git，除非用户另外明确要求。
- 本计划文档工人不改 `view/walk` 的 Blood，不编 `theword_walk.exe`。

## 建议顺序

步骤 1、2、4、5 已接到当前磁盘。步骤 3 观察者画面已接到 18:05。步骤 6 声音已接线。步骤 7 观察者交付包不再作为主线。步骤 8 搁置。步骤 9 已切到 `world_wasteland_city`，灰港出生，KayKit 骑士对骷髅。

未完成项按 [`CONTINUE.md`](CONTINUE.md) 重排。下一步：

1. 打开中央车站可走广场，让胶囊靠近地标。
2. 让右手武器在画面里能认出来。
3. 把过 Q 的 KayKit 身体换成 Quaternius 成人比例角色。
4. 在车站、黑市或数据塔再放敌人。
5. 继续把临街楼换成残楼。室内后做。
6. 手柄等 Windows 列出设备后再做实机验收。
7. 入口 C 继续搁置。

一人加代理时，代理每次只领一步，交回：改了哪些路径、跑了哪条命令、截图或 `inspect` 摘录、未完成项。
