# 第三期收束：战斗晨间切片之后的城市与合并

> 归档注：本稿写于 03:30，是凌晨收束，不是今天晚上的总结。晚上的错误与规则见 [`SUMMARY-EVENING.md`](SUMMARY-EVENING.md)。
> 本稿第 6 节写的“低模清理尚未验收”已过时。最终清理是 690,894,684 字节，见 [`99dabf31-lowpoly-purge.md`](99dabf31-lowpoly-purge.md)。

写于 2027-01-01 03:30 前后（UTC+8）。日历上的傍晚还没开始。本稿是第三期总结，覆盖战斗晨间切片之后、直到合并进 `main` 的隔夜与凌晨工作。

对照文件：`docs/GOLDEN_RULES.md`、`docs/AGENTS.md`、`docs/reports/20270101/02250879-enterable.md`、`docs/reports/20270101/3d5b04b8-maze.md`、`docs/reports/20270101/3d5b04b8-boss.md`、`view/walk/README.md`。本稿只写这一份，没有改游戏源码、场景或资产，没有提交 git。

当前分支：`main`，HEAD `4196f04`，相对 `origin/main` 超前 2 个提交。工作区仍有未跟踪的下载缓存和 adopt 产物。

---

## 1. 用户要求：去掉低模积木楼，改用可走进去的真建筑

战斗晨间切片停在动作、挥砍、弹反和最小 Boss 招式表。`3d5b04b8-actions.md`、`3d5b04b8-swing.md`、`3d5b04b8-parry.md`、`3d5b04b8-boss.md` 记的是那一段。之后用户点名：步行城里不要再靠低模积木楼撑场面，改用能走进去的真建筑。

城市工人 `02250879` 按这个要求改 `view/assets/world_wasteland_city.scene`。`02250879-enterable.md` 写明：步行城市场景不再引用 Kenney commercial 楼、废墟 FBX 楼、公寓外壳。观察者旧图仍引用部分 Kenney 楼，所以磁盘上的 `view/assets/kenney/wasteland/city-kit-commercial/` 这轮没有删。

本稿打开了验收图。出生街、车站、商场里已经能看见带门窗的砖楼和殖民楼，不再是灰板积木。路仍是 Kenney `city-kit-roads` 路砖，这一点后面单列。

---

## 2. 十五栋 Bones 建筑、出生点修正、室内截图

场景里现在有 15 处 `building kind=`。名单在 `02250879-enterable.md`：灰港住宅和旅馆、诊所礼拜堂、车站塔楼和旅馆、商场旅馆和两侧住宅、z=48 北侧住宅、工业铁匠铺、黑市旅馆。室内验收走进的是灰港 `haven_inn_e1`。

出生点原先 `start at=0,8,92`，离地 8 米，落到地面后又卡进路砖 `rd_22`。现为 `entity start at=0,0.26,92`，平面仍是灰港 `(0, 92)`。`bones scene check` 不再报 `spawn-blocked`。

打开后的画面：

- `C:\World\bones-games-engine\build\theword_walk_city_nolow.png`（02:36:30）：HUD「你在：灰港」。右侧是带门、窗、老虎窗的砖楼。角色站在路砖上。Kenney 路砖仍在。
- `C:\World\bones-games-engine\build\theword_walk_city_inside.png`（02:36:45）：人在室内。木地板、桌椅、木桶、楼梯、窗和砖墙都可读。这张图证明能走进去。
- `C:\World\bones-games-engine\build\theword_walk_city_station.png`（02:37:12）：HUD「你在：中央车站」。砖塔门和殖民旅馆体量可读。
- `C:\World\bones-games-engine\build\theword_walk_city_mall.png`（02:39:19）：HUD「你在：废弃商场」。砖楼门和体量完整可读。

`02250879-enterable.md` 写场景时间 02:35:51，五张图都晚于场景。当时 exe 仍是 01:52:53，因为那一轮只同步场景。迷宫落地后 exe 已重编，见下一节。

---

## 3. 地下迷宫：先失败的埋盒，再 dungeon + lid

第一轮地下没有做成。`02250879-enterable.md` 写：地形不能挖洞，当时不能改步行 Blood，埋在地下的假 `maze_*` 盒被拿掉。人走到诊所东侧日志仍是 `y=0.0`。`theword_walk_city_maze.png` 只证明人还在地面。

随后步行工人 `3d5b04b8` 改 `view/walk/`。`3d5b04b8-maze.md` 写的做法是：

1. `dungeon.Recipe { style: "sewer", rooms: 6, loops: 0.45, gate: Stair up=5.5 }`
2. 入口放在诊所东侧 `(28, 56)`，不挡灰港出生点，不挡主路
3. 按 isle 的做法挖坑、`worlds.reheight`、盖 `worlds.lid` 留洞，再把迷宫实体和碰撞放进 `kit.Level.world`

日志 `build\theword_walk_maze.log`：

```
walk: maze Clinic Undercroft: sewer, 6 rooms on 1 storeys, 494 m2, 13 gates, 0 locked, 2 foes, 4 chests, 22 lamps, 60 m to the goal
walk: maze buried gate=28.0 0.0 56.0 floor=-5.5 rooms=6 style=sewer
walk: tick=2000 x=21.90299 y=-5.9848 z=61.82918 here=地下诊所
```

最低 `y=-5.9848`。人已经下到地下。

打开后的画面：

- `C:\World\bones-games-engine\build\theword_walk_maze_gate.png`（03:17:45）：HUD「你在：地下诊所」。石阶井和向下的口可读，人站在井边。
- `C:\World\bones-games-engine\build\theword_walk_maze_in.png`（03:18:05）：地下室内。左右砖墙、天花板、地面和角色都可读。这张图才是迷宫室内验收。

当前 exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 03:17:24**，27463168 字节。迷宫图晚于这次重编。

`view/walk/README.md` 已写：入口在 `(28, 56)`，地下是 Bones dungeon 下水道风格迷宫，至少六间房，人下到地下后日志 `y` 会低于 0。

---

## 4. 提交 4196f04，并快进合并进 main

提交：

```
4196f04 Replace low-poly city shells with walk-in buildings and land the combat slice.
```

完整哈希：`4196f04ac0149c7e1047c3f8cd80867a233449f7a059a2cdd520b189dfe35c35`  
时间：2027-01-01 03:23:13 +0800

`git reflog` 显示：先在 `mod/gaps-hires-assets` 提交 `4196f04`，再 checkout 到 `main`，然后 `merge mod/gaps-hires-assets: Fast-forward`。现在 `main` 与 `mod/gaps-hires-assets` 都停在 `4196f04`。

这一提交把可进屋建筑、出生点修正、战斗晨间切片和地下迷宫一并落到主干。本稿没有再提交。

---

## 5. 收束时仍开放

- 迷宫配方日志写了 `2 foes, 4 chests`。`3d5b04b8-maze.md` 写明：迷宫里的 dungeon 敌人数据这轮没有刷成步行敌人。箱子也还不是可交互的步行物件。
- 步行城仍在用 Kenney `city-kit-roads` 路砖。出生街、车站、商场截图里路心仍是这套路砖。部分 Kenney 道具也还在。低模 commercial 楼文件仍在磁盘上，因为观察者旧图还引用。
- 跳跃已经写进 `view/walk/README.md`（十字键上或 V）。跳跃落地、跳砍仍未做。握持这轮仍停着；README 里已有 Heavy Sword / 盾的装备说明，但迷宫报告仍把握持列为未做完的动作项。
- 无窗日志能读到手柄名。开窗实按确认仍未做。黄金规则写明：无窗截图不能证明摇杆手感。
- 车站图里角色旁边仍有敌对单位，画面比空街验收更挤。这不影响“可进屋建筑已经换上”的结论，但说明城市验收图不是空场。

---

## 6. 低模磁盘清理

写本稿时再次查看：`docs/reports/20270101/99dabf31-lowpoly-purge.md` **不存在**。`docs/reports/20270101/` 里只有战斗与城市分路稿，没有清理结果稿。

因此只能写：低模磁盘清理已经下令，结果尚未验收。`02250879-enterable.md` 当时写 Kenney commercial 楼文件仍在，因为观察者旧图还引用。本稿核对时该目录仍在。清理是否已经删掉步行城不再引用的低模文件，要以之后的清理报告和磁盘为准，不能在这里写成已经完成。

---

## 7. 这一期站住的

- 用户要的可进屋真建筑已经进步行城，15 栋，室内图能看见家具。
- 出生点能站住。
- 地下迷宫从失败的埋盒，改成 dungeon + lid，人能下到 `y=-5.9848`，室内图可读。
- `4196f04` 已快进合并进 `main`。
- 低模磁盘清理尚未用报告验收。
