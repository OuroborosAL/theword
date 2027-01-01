# 步行地下迷宫

- 报告编号：`3d5b04b8-maze`
- 写于：2027-01-01 3:19 前后（UTC+8）
- 范围：在诊所东侧埋一座可走的 Bones `dungeon` 地下迷宫。本轮按退回意见重画完整迷宫并重拍。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有做握持、跳跃落地、跳砍。没有提交 git。

---

## 1. 读过的参照

- `C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- `docs/GOLDEN_RULES.md` 第 2.1、3、8 节
- `docs/AGENTS.md`
- `docs/reports/20270101/02250879-enterable.md`
- `C:\World\refs\bones-world-map\INDEX.md`、`GAPS.md`
- `C:\World\refs\bones-world-map\isle-crypt-underground\README.md`
- `C:\World\refs\bones-world-map\isle-crypt-underground\src\show.blood`
- `crypt.blood`、`dungeon.blood`、`proof.blood`
- `view/walk/theword_walk.blood`、`package.blood`、`README.md`
- 场景只读：`clinic_chapel` `(20, 74)`，旧入口 `(28, 56)`，出生 `start at=0,0.26,92`

Bones 工具：

- `bones api dungeon.Look dungeon.Dungeon.shape`
- `bones api dungeon.Recipe dungeon.Dungeon dungeon.STYLES worlds.lid kit.Level kit.Level.also`
- `node tools/bones check theword_walk`

`dungeon.Look`：`cut` 默认 `0.0`。`cut` 大于 0 时墙只到该高度，并且没有天花板，给俯视镜头用。isle 的 `show.blood` 用 `dungeon.Look {}`。本轮步行第三人称同样用 `dungeon.Look {}`，`cut` 为 0，画面和碰撞都走完整墙、地板、天花板和台阶。

---

## 2. 改动

文件：

- `view/walk/theword_walk.blood`
- `view/walk/package.blood`
- `view/walk/README.md`

做法：

1. `dungeon.Recipe { style: "sewer", rooms: 6, loops: 0.45, gate: Stair up=5.5 }` 生成 6 室、有走廊和分叉的迷宫。
2. 入口放在 `(28, 56)`。不挡出生点 `(0, 92)`，不挡主路。HUD 钉没有挪。
3. 场景地形不能挖洞。步行里按 isle 的做法：挖坑、`worlds.reheight` 换高度场、盖 `worlds.lid` 并留洞，再把迷宫实体和碰撞放进 `kit.Level.world`。
4. `d.shape(dungeon.Look {})` 画出完整迷宫。`shape.model` 进画面，`shape.solid` 进碰撞。
5. 地下补了迷宫灯。人在地下时镜头收到角色身后并略抬高、拉开，视野稍宽，用来看见两侧墙和天花板。

---

## 3. 编译与磁盘

同步了 `view/walk/theword_walk.blood` 和 `package.blood`。没有覆盖城市场景。引擎副本场景哈希仍与真源一致。真源与引擎副本 `theword_walk.blood` 哈希一致。

`blood check theword_walk.main` 通过。`node tools/bones check theword_walk` 通过。`blood build theword_walk.main --release -o build\theword_walk.exe` 通过。`SDL3.dll` 在 exe 旁。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 03:17:24**，27463168 字节。

---

## 4. 日志

`C:\World\bones-games-engine\build\theword_walk_maze.log`：

```
walk: maze Clinic Undercroft: sewer, 6 rooms on 1 storeys, 494 m2, 13 gates, 0 locked, 2 foes, 4 chests, 22 lamps, 60 m to the goal
walk: maze buried gate=28.0 0.0 56.0 floor=-5.5 rooms=6 style=sewer
walk: maze underground y=-1.0497265 x=21.887363 z=58.50365
walk: tick=2000 x=21.90299 y=-5.9848 z=61.82918 here=地下诊所
walk: tick=2500 x=22.14716 y=-5.9848 z=73.41543
walk: tick=3100 x=28.41889 y=-5.9848 z=76.3743
```

最低 `y=-5.9848`。人从灰港走到入口后下到地下，并在地下从 `z=61.8` 走到 `z=76.4`。

---

## 5. 截图

- `C:\World\bones-games-engine\build\theword_walk_maze_gate.png`（03:17:45）：诊所东侧地面入口。石阶井和向下的口可读，人站在井边。`tick=1910 y=0.019`
- `C:\World\bones-games-engine\build\theword_walk_maze_in.png`（03:18:05）：地下房间。左侧砖墙、右侧砖墙、天花板和角色都可读。`tick=2150 y=-5.9848`

---

## 6. 还剩什么

- 跳跃落地、跳砍还没做。
- 握持仍停着。
- 迷宫里的 dungeon 敌人数据这轮没有刷成步行敌人。
