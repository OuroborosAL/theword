# 完成计划：魂类步行主线

日期：2027-01-01 晚。读者：一个人加编码代理。本文件只规划。改计划时不改 `crates/` 与 `view/` 源码。

后文步骤从**当前磁盘状态**接着做。已经完成的装配、50 回合离线局、观察者窗口、导演切片，当作已有实验结果冻结。

开工先读 [`GOLDEN_RULES.md`](../GOLDEN_RULES.md)、[`MODULES.md`](../MODULES.md)、[`AGENTS.md`](../AGENTS.md)。阶段顺序与细计划以已批准执行计划 [`EXECUTION-PLAN-APPROVED.md`](../reports/20270101/EXECUTION-PLAN-APPROVED.md) 为准（[`NEXT.md`](NEXT.md) 已标注以 2027-01-01 路线图为准），现场缺口以 [`CONTINUE.md`](CONTINUE.md) 为准。计划句子不是磁盘。

## 产品定义

当前只推进玩家操作的魂类步行。观察者和本地 LLM 推演一起搁置，不再推进。

- **入口 A：观察者 / 导演。** 搁置。`theword_view.exe`、inject / rewind、观察者 HUD 和圆环图留在盘上，当作已有实验结果。本阶段不改观察者，不重跑观察者验收，不打观察者交付包。
- **入口 B：玩家操作的魂类切片。** 当前唯一主线。程序是 `theword_walk.exe`。玩家进入赛博朋克都市废土地面，默认手柄。**作品标签（用户 2027-01-01 明确）：黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情**；设定为高科技文明在末日之后的黑暗奇幻世界，美术追求精致高模、真实建筑、机械生物、怪兽、龙。
- **入口 C：本地 LLM 模拟。** 搁置。不安装、不拉起、不编写推理服务。本阶段不把 `--offline` 对照局再当主线去推进。

共用底座：

- 世界真源：`C:\World\theword-git`。确定性回合。落盘 `events.jsonl`、`state.json`、`material_pack.json`，以及画面只读件 `opening.json`、`view_pack.json`。
- 画面与建模：`C:\World\bones-games-engine`。游戏文件可以放在引擎目录外。观察者画面层源码在 `view/`。步行源码在 `view/walk`。
- 两套设定，各 **8 个地点、8 个人**：
  1. **高科技都市的废土末日**（废土）
  2. **黑暗奇幻中世纪**（奇幻）

离线规则模拟、观察者窗口、inject / rewind 冻结为实验结果，不再推进。地点数和人数保持 8 / 8。画面层只读。不提交 git，除非用户另外明确要求。

玩法说明见 [`PLAY.txt`](PLAY.txt)。步行源码说明见 [`view/walk/README.md`](../../view/walk/README.md)。现场缺口见 [`CONTINUE.md`](CONTINUE.md)。

## 现状（2026-12-31 傍晚对照磁盘；2027-01-01 阶段 0 更新步行 exe 时间与路径事实）

观察者和本地 LLM 推演一起搁置。下面步骤 1 到 8 只作冻结记录，不再推进。当前主线是入口 B 魂类步行。

已完成、当作实验结果保留：

- Windows 编译环境见 `docs/BONES_WINDOWS_TOOLCHAIN.md`。`C:\World\bones-games-engine\build\theword_view.exe` 时间戳 **2026-12-30 18:05:11**（冻结实验）。旧 `app.exe` 时间戳 2026-12-30 18:02:01；`target` 目录已按 2027-01-01 清理删除，该 exe 不在盘上，只作冻结记录。`C:\World\bones-games-engine\build\theword_walk.exe` 时间戳 **2027-01-01 20:41:24**。
- 世界包装在 `worlds/wasteland/` 与 `worlds/darkfantasy/`。
- 废土 8 地点、8 人；奇幻 8 地点、8 人。`worlds/*/cards.yaml` 每人开局 `food: 80`。
- **步骤 1 已完成。** `runs/wasteland_50` 与 `runs/darkfantasy_50` 各 50 回合 `--offline`。`conservation_error == false`，无人死亡，八人停在开局地点，每人剩粮 30。对照局保持 turn 50。
- **步骤 2 已完成。** 观察者窗口能打开两套 50 回合局。
- **步骤 3 观察者画面已接到 18:05，并在 18:40 复看废土场景。** 18:05 截图：
  - `build\theword_view_wasteland_50.png`（18:05:16）：路砖可见，事件 **816**，筛选「全部可见事件」，提示「R 重载本局，F 切换筛选，I 查看账目全表」
  - `build\theword_view_darkfantasy_50.png`（18:05:17）：事件 **835**，雾夜，同样的筛选与提示
  观察者仍加载旧的 36 m 圆环图。步行已改走城市场景。两张图分开存放。观察者 exe 仍是 18:05:11。
- **步骤 4 已完成窗口复验。** 记录在 `docs/settings/DIRECTOR_SLICE.md`。当前 `app.exe` 在 `inject` / `rewind` 成功后自动重导出素材包。dir3 副本截图仍在。`--at-hour` 仍不把事件推迟到该小时。本阶段不再推进导演切片。
- **步骤 5 观察者界面已收束到当时截图。** 阵营、缺文件报错、F 三种筛选都在。
- **步骤 6 声音已写入 `view/theword_view.blood`。** 无窗截图不能证明音量。
- `docs/settings/PLAY.txt` 已写。观察者交付包不再作为主线。

入口 B 当前磁盘：

- 真源仓库 `C:\World\theword-git`：主干 `main` @ `b1f16ec`（2027-01-01 21:32:51 +0800）；历史已本地瘦身为单一根提交 `8c6d342`，本地 `main` 暂无 upstream 跟踪，瘦身后与远端无共同祖先，旧全历史备份 `C:\World\theword-full-history-20270101.bundle`。真源到引擎副本一键同步：`view/walk/sync-to-engine.ps1`（`-Build` 跑 `blood check` + release build）。
- 源码在 `view/walk/`：`theword_walk.blood`、`package.blood`、`start.blood`、`README.md`。
- `theword_walk.exe` 时间戳 **2027-01-01 20:41:24**（27,463,168 字节）。`SDL3.dll` 在同一目录。
- 默认手柄：左杆行走，推满奔跑，右杆镜头，L3 奔跑，A 翻滚，B 后撤，X/RT 轻击，Y 重击，LB 锁定，RB 药瓶，Back 篝火休息，R3 加生命，LT 弹反/格挡，Start 打开 Bones 手柄设置。键盘鼠标是后备。
- 步行加载 `world_wasteland_city`。出生在灰港。15 栋 Bones `building` 能走进去。
- 玩家是 Rocketbox male adult 02，身高 1.82 m，右手 Heavy Sword。日志写 `walk: wore rocketbox-male-adult-02 ... height=1.82`。
- 轻重挥砍分 buildup / strike / recover。弹反有完美、普通、早按失败、按住普通格挡。灰港西南狼人两招三阶段，半血第二阶段。
- 诊所东侧 `(28, 56)` 有地下迷宫入口。人已下到 `y=-5.9848`。迷宫敌人和箱子尚未接入。
- RPG 第一圈已写入：耐力、魂、药瓶、篝火、掉魂、升级。
- Xbox 360 Controller 已被游戏读到。开窗游玩即可。无窗验收要加 `BONES_PADS=1`。
- 走到地点只改 HUD「你在：…」，不写运行目录，不调用 `move_agent`。
- 城市场景 745 entity，`city/hires` 66 个 GLB、177 处引用。低模淘汰包已删，仍被引用的 Kenney 路和街具留到替换后删。

入口 A 观察者搁置。入口 C 本地 LLM 模拟搁置。两者一起不再推进。

## 目录约定

```text
C:\World\theword-git\
  docs\GOLDEN_RULES.md
  docs\MODULES.md
  docs\reports\20261231\MASTER.md
  docs\settings\PLAN.md
  docs\settings\PLAY.txt
  docs\settings\CONTINUE.md
  docs\settings\DIRECTOR_SLICE.md
  worlds\wasteland\
  worlds\darkfantasy\
  runs\wasteland_50\            50 回合对照，搁置
  runs\darkfantasy_50\
  view\                         观察者画面层（搁置）
  view\walk\                    废土步行源码
  view\assets\world_wasteland.scene          观察者旧圆环图
  view\assets\world_wasteland_city.scene     步行城市场景
  view\assets\city\             城市场景子集，含 hires
  view\assets\souls-cast\       Rocketbox 身体与 Heavy Sword
  view\assets\kenney\
  view\assets\ui\strings.zh.txt
  view\assets\sounds\

C:\World\bones-games-engine\build\theword_view.exe
C:\World\bones-games-engine\build\theword_walk.exe
```

观察者同步和观察者启动命令冻结为档案，本阶段不再执行。

不要对 `runs/wasteland_50` 或 `runs/darkfantasy_50` 再 `chain`。不要 inject / rewind。

## 共用命令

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

## 步骤 2 — 观察者窗口（搁置）

已有窗口和 18:05 截图冻结为实验结果。本阶段不再打开、不再改、不再验收。

---

## 步骤 3 — 观察者地点画面（搁置）

已完成：Kenney 建筑 GLB 进观察者圆环场景。废土 18:05 截图能看见路砖，事件 816。奇幻 18:05 截图事件 835。

观察者画面保持只读。本阶段不推进观察者场景。

**不要：** 为验收去编 `model_demo`；把地点扩过 8 个。

---

## 步骤 4 — 导演切片（搁置）

已完成：dir3 在不手动 export 的情况下，窗口能看见导演句和回退回合。对照局未改。`--at-hour` 仍立刻落盘。本阶段不再推进。

---

## 步骤 5 — 观察者界面收束（搁置）

已有筛选、账目全表、阵营和缺文件报错冻结为实验结果。本阶段不再改。

---

## 步骤 6 — 观察者声音（搁置）

`view/theword_view.blood` 已接入设定环境声和短提示。本阶段不再推进。

---

## 步骤 7 — 观察者交付包（搁置）

留作以后的包装工作。

---

## 步骤 8 — 本地 LLM 模拟入口（搁置）

和观察者一起搁置，不再推进。不安装、不拉起、不编写推理服务。不跑不带 `--offline` 的 `chain` / `resume`。

---

## 步骤 9 — 废土步行切片（当前主线）

入口 B。玩家操作魂类步行。程序是 `C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 2027-01-01 20:41:24。源码在 `view/walk`。当前加载 `world_wasteland_city`，灰港出生。玩家是 Rocketbox male adult 02，1.82 m，右手 Heavy Sword。敌人仍是 Punk / Witch / Soldier。RPG 第一圈已写入。

已验收：

- 出生截图 HUD「你在：灰港」
- 车站截图 HUD「你在：中央车站」
- 侧视能认出 Rocketbox 身体和 Heavy Sword 的剑面、护手
- 八个地标都已有走到 HUD 的截图
- Xbox 360 Controller 已被游戏读到

仍记下的事实：城市场景还在铺装，`city/hires` 已在现场景里。换装后的贴墙镜头、Witch / Soldier 打倒，以及手柄和 RPG 的开窗实按，仍按 `CONTINUE.md` 和 `MASTER.md` 看。摇杆和按键手感仍要玩家开窗按一遍。

地点数保持 8。画面层与步行层都不写观察者运行目录。

---

## 步骤 10 — 完成定义

1. 8 / 8 与两套 50 回合离线局。已满足，现已冻结。
2. 入口 A 观察者搁置，不再推进。
3. 导演切片搁置，不再推进。
4. 入口 B：城市魂类步行是当前主线。按 `MODULES.md` 的 D / E 模块推进。
5. 入口 C 本地 LLM 模拟搁置，和观察者一起不再推进。
6. 画面层只读。保持。
7. 不提交 git，除非用户另外明确要求。

---

## 明确不要做的事

- 源码留在 theword，编译和运行留在 Bones。
- 验收看 Windows exe。
- 观察者与本地 LLM 推演保持冻结。
- 入口 B 当前做废土城市魂类步行。背包、法术、多人以后再开。
- 步行层不写运行目录。
- 不提交 git，除非用户另外明确要求。

## 建议顺序

观察者和本地 LLM 推演一起搁置，不再推进。当前只按 [`MODULES.md`](../MODULES.md) 做魂类步行和城市模块。阶段顺序以已批准执行计划 [`EXECUTION-PLAN-APPROVED.md`](../reports/20270101/EXECUTION-PLAN-APPROVED.md) 为准，细账以 [`CONTINUE.md`](CONTINUE.md) 和 [`NEXT.md`](NEXT.md) 为准。

下一步（已批准阶段顺序）：

1. 阶段 0 文档收口（本次，`mod/0-docs-sync`；改动待主会话验收提交）
2. 阶段 1 脚本回归 + 清 decal/悬空警告
3. 阶段 3 交互系统 + 迷宫敌人箱子
4. 阶段 6.1 外壳/死亡重生、6.3 存档
5. 阶段 2 E5 城市换装（换掉仍被引用的 Kenney 路和街具，再删文件）
6. 阶段 4 室内
7. 阶段 5 落地/跳砍/握持
8. 阶段 6.2 音频
9. 阶段 7 内容与打包
10. 入口 A（观察者）、入口 C（本地 LLM）继续搁置

一人加代理时，代理每次只领一步，交回：改了哪些路径、跑了哪条命令、截图或 `inspect` 摘录、未完成项。
