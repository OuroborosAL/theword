# 后续计划书

> **以路线图与已批准执行计划为准**：本文件以 2027-01-01 路线图（[`docs/reports/20270101/PROJECT-AUDIT-ROADMAP.md`](../reports/20270101/PROJECT-AUDIT-ROADMAP.md)）与已批准执行计划（[`docs/reports/20270101/EXECUTION-PLAN-APPROVED.md`](../reports/20270101/EXECUTION-PLAN-APPROVED.md)）为准；阶段顺序、文件边界、验收标准有冲突时，一律以执行计划为准。第 1 节“当前磁盘”已于 2027-01-01 阶段 0 按命令核对更新。

日期：2027-01-01 晚（阶段 0 文档收口，核对时刻 2027-01-01 21:35）。读者：主会话和按名册派工的人。

本文件只规划。改计划时不改 `crates/` 与 `view/` 源码。已经完成的观察者、导演、本地 LLM 推演继续冻结。

开工先读 [`GOLDEN_RULES.md`](../GOLDEN_RULES.md)、[`MODULES.md`](../MODULES.md)、[`AGENTS.md`](../AGENTS.md)。当天磁盘以本文件第 1 节为准（阶段 0 已核对）。[`PLAN.md`](PLAN.md) 与 [`CONTINUE.md`](CONTINUE.md) 已在阶段 0 改到当前磁盘，可当现状页；[`MODULES.md`](../MODULES.md) 是模块现状表。

---

## 1. 当前磁盘

- 主干：`main`，最新提交 `b1f16ec`（`docs: handover for new-session start with approved execution plan`，2027-01-01 21:32:51 +0800；核对时刻 2027-01-01 21:35）。历史已在 2027-01-01 晚本地瘦身为单一根提交 `8c6d342`；本地 `main` 暂无 upstream 跟踪；瘦身后与远端无共同祖先（普通 `git push` 会被拒，推送须用户确认后 `--force-with-lease`；`backup/assets-ab1964a` 永不推送）。旧全历史备份在 `C:\World\theword-full-history-20270101.bundle`（3.07 GB，16 ref，已校验）。
- 步行程序：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 20:41:24**（27,463,168 字节）。真源 `view/` → 引擎副本用 `view/walk/sync-to-engine.ps1` 一键同步（`-Build` 跑 `blood check` + release build）。
- 地图：`view/assets/world_wasteland_city.scene`。场景约 745 个 entity。15 栋 Bones `building` 可以走进去。出生点 `start at=0,0.26,92`。
- 地下：诊所东侧 `(28, 56)` 埋了 6 室下水道迷宫。人能下到 `y=-5.9848`。迷宫日志写了 2 个 foes、4 个 chests，步行里还没有把它们刷成可打的敌人和可捡的箱子。
- 战斗：轻击/重击已分 buildup / strike / recover。弹反窗有完美、普通、早按失败、按住仍普通格挡。灰港西南狼人有 slash / heavy，半血进第二阶段。
- 城市外观：低模楼壳已经从步行城拿掉。主路仍是 Kenney `city-kit-roads`。街上还留着一批 Kenney 车、工业件和 `city/kenney` 道具。`city/hires` 现有 66 个 GLB，场景引用 177 处。
- 还没做：跳跃落地反馈、跳砍、握持重开、开窗手柄实按、室内篝火和室内玩法。

这还不是做完的魂类游戏。

---

## 2. 原则

1. 一天只攻一个模块。前一个模块没合并，不开下一个。
2. 用户命令先转成 Bones 技能任务。先读技能，再 `api` / `guide` / `check`，不先读 `engine/`。
3. 步行 Blood 只派 `3d5b04b8`。城市场景只派 `02250879`。资产删除和清单派 `157b3ac7` 或 `99dabf31`。
4. 同一文件同一时刻只给一路改。场景改了出生或地标，步行必须重读场景再编。
5. 验收看 Windows exe、截图和日志。子代理自己写“已经看见”不算通过。
6. 低模楼不再进城。剩下的 Kenney 路和道具，先换成高精度或引擎件，再从盘上删。
7. 不提交、不推送，除非用户另外明确要求。

---

## 3. 建议顺序

> 执行顺序以已批准执行计划 [`docs/reports/20270101/EXECUTION-PLAN-APPROVED.md`](../reports/20270101/EXECUTION-PLAN-APPROVED.md) 第 2 节为准：**阶段 0 文档收口 → 1 脚本回归+清 decal/悬空警告 → 3 交互系统+迷宫敌人箱子 → 6.1 外壳/死亡重生 → 6.3 存档 → 2 城市换装 → 4 室内 → 5 落地/跳砍/握持 → 6.2 音频 → 7 内容与打包**。下面九步是 2027-01-01 晚的旧顺序，只作存档参考，冲突时以执行计划为准。

按依赖排。每一步写清模块、派谁、改哪些文件、完成定义、验收看什么。

### 第一步：清掉已淘汰的低模下载

**已做。** 2027-01-01 删掉 690,894,684 字节。报告：[`docs/reports/20270101/99dabf31-lowpoly-purge.md`](../reports/20270101/99dabf31-lowpoly-purge.md)。上午和晚上新提炼的规则已经补进 [`GOLDEN_RULES.md`](../GOLDEN_RULES.md)。

已删：不用的 Kenney 楼壳、`city/buildings`、`city-kit-commercial`、下载 zip、未再引用的低模 staging 包。

仍留：步行城还在引用的 Kenney 路砖和剩余道具。这些放到第二步换完再删。

### 第二步：把剩下的 Kenney 路和街具换掉

模块 E5。派 `02250879`。只改 `view/assets/world_wasteland_city.scene` 和 `view/assets/city/`。

现在主路还是 Kenney 路砖，放大到 `scale=12`。车、桶、工业罐也还有低模。高精度包里已有路障、井盖、路灯、盖布车、卷帘，但没有成套路砖。

做法：

1. 先盘点 `hires-urban`、`hires-env/packed` 里还能进城的路面、路缘、车辆。
2. 没有现成路砖时，用引擎路面或高精度地材铺主路，不再新下 Kenney。
3. 街上剩余 Kenney 车和工业件，能换高精度的先换；换不了的先撤，不留低模块。
4. 换完后从盘上删除不再引用的 Kenney 路和道具。

完成定义：灰港南北路、`z=48` 横路、车站广场不再出现 Kenney 路砖剪影。出生街截图能看见连续铺装和角色。

验收图：

- 灰港出生街
- 灰港南北路
- `z=48` 横路
- 车站广场

参照：`C:\World\refs\bones-world-map\town-streets-interiors`，`C:\World\refs\veloren-map\world-sites-structures`。

### 第三步：地下迷宫接上战斗和拾取

模块 D3 / D4。派 `3d5b04b8`。只改 `view/walk/`。

迷宫已经能走。`dungeon` 日志写了 2 foes、4 chests，人下去后还是空房间。

做法：

1. 把迷宫里的敌人刷成步行敌人，能锁定、能打倒、能掉魂。
2. 箱子能打开，至少掉药瓶或魂。
3. 地下 HUD 继续读「地下诊所」。出洞后回到灰港。
4. 篝火复位时，迷宫敌人一起复位。

完成定义：地下日志出现锁定和打倒；开箱后背包或魂变化；出洞后 `y` 回到地面。

验收：

- 地下遇敌图
- 打倒或开箱日志
- 出洞回到地面的日志

参照：`C:\World\refs\bones-world-map\isle-crypt-underground`，`C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit`。

### 第四步：室内接到玩法

模块 E6 之后接 D4。先派 `02250879` 标室内点，再派 `3d5b04b8` 接篝火或拾取。同一时刻不要两路一起改场景和 Blood。

15 栋楼已经能走进去。现在进屋只证明门、房间、桌椅在。还没有室内篝火、室内敌人、室内拾取。

先做一处：灰港 `haven_inn_e1`。

完成定义：走进旅馆后能看见一处可交互点；休息或拾取有日志。

验收：室内交互图一张，日志一行。

参照：`C:\World\refs\bones-world-map\town-streets-interiors`，`C:\World\refs\openmw-map\mwworld-cells`。

### 第五步：跳跃落地

模块 D。派 `3d5b04b8`。动作研究里的第四步。

现在能跳，最高约 1.06 m。落地没有 `Hero.landing()`，也没有 `walk: land`。

完成定义：跳跃日志之外再有落地行。大落地可短硬直。

验收：落地瞬间图一张。

参照：`C:\World\refs\bones-play-map\start-third-camera-walk`，`bones api kit.Hero.landing`。

### 第六步：跳砍

模块 D。派 `3d5b04b8`。动作研究里的第五步。落地做完再做。

完成定义：空中按轻击进入跳砍，日志 `walk: jump attack`，落地收招。

验收：空中挥砍图一张。

参照：`C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\src\13_airmoves.blood`。

### 第七步：开窗实按

模块 D1 / D4。程序已经能读 Xbox 360 Controller。无窗脚本已经跑通过花耐力、喝药、休息、掉魂捡魂、升级、跳跃、装备和卸下。还缺玩家开窗按一遍。

完成定义：左杆、右杆、A/B/X/Y/LB/RB/LT/RT、十字键各有日志或玩家确认。开窗能走完一圈 RPG。

这一步要人坐到窗口前，代理不能代替实按。

### 第八步：握持重开

握持仍停着。侧视能认出 Heavy Sword，格挡背视里左手盾仍不够清楚。前面七步站住后再开。

派 `3d5b04b8`，必要时 `dc20361d` 只动武器网格。先量包围盒和柄心，再改挂点。

验收：右手剑、左手盾、敌人斧，背视和侧视各一张。

参照：`C:\World\refs\bones-play-map\kit-hero-grip`，`C:\World\refs\veloren-map\animation`。

### 第九步：文档收到当天磁盘

模块 G。派 `235abcbc` 改 `PLAN.md` / `CONTINUE.md`，派 `368750c7` 改 `PLAY.txt`。`MODULES.md` 已在 1 月 1 日晚先收到当前场景和资产。

完成定义：启动命令、exe 时间戳、键位、地下入口、弹反和 Boss 与当前程序一致。

---

## 4. 先不要做

- 观察者、导演、本地 LLM 推演
- 法术、多人
- 再下载 Kenney 或其它低模包
- 把 `pbr_textured_building` 整栋摆进城。它大约 391 m × 408 m，会盖住街区
- 在路还没换完之前，把仍被步行城引用的 Kenney 路砖删掉

---

## 5. 交回格式

每一步交回：

1. 改了哪些路径
2. 跑了哪条命令
3. 截图或日志在哪
4. 还剩什么

主会话打开截图和日志验收。失败就按同一参照和同一目标退回。
