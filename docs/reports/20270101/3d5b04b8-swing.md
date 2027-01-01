# 步行挥砍分阶段

- 报告编号：`3d5b04b8-swing`
- 写于：2027-01-01 0:46 前后（UTC+8）
- 范围：玩家轻击、重击分成 buildup / strike / recover。轻重不再共用同一条观感。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有做握持、弹反、Boss。没有提交 git。

---

## 1. 读过的参照

- `C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- `docs/GOLDEN_RULES.md` 第 2.1、3、8 节
- `docs/reports/20270101/3d5b04b8-actions.md` 第 3、6 节
- `C:\World\refs\bones-play-map\start-top-grip-sword\src\23_start_top.blood`：`acting()` 跨过 `CUT` 才 `cut()`
- `C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\src\14_chain.blood`：busy / open
- `C:\World\refs\veloren-map\combat-melee\src\01_common__src__states__basic_melee.rs`：Buildup / Action / Recover
- `view/walk/theword_walk.blood`、`README.md`

Bones 工具：

- `bones api kit.Hero.learn_whole kit.Hero.act kit.Hero.acting kit.Hero.doing anim.move_names kit.SLASH`
- `bones api anim.MOVES`
- `bones docs` 查内置动作名
- `bones guide --game theword_walk "light heavy swing"`
- `bones check theword_walk`

内置动作有 `punch`、`jab`、`kick`、`guard`、`roll` 等，没有第二条挥剑名。轻击继续 `kit.SLASH`。重击改用更慢、幅度更大的 `HEAVY_SWING` 配方。

---

## 2. 改动

文件：

- `view/walk/theword_walk.blood`
- `view/walk/README.md`

规则：

1. `learn_whole("light", kit.SLASH)`，`learn_whole("heavy", HEAVY_SWING)`。
2. 起手写 buildup。`acting()` 到 `LIGHT_LANDS` 0.22 或 `HEAVY_LANDS` 0.34 写 strike，并结算伤害。动作结束进入收招时写 recover。
3. 每段每次挥砍只写一次。
4. 轻击收招后 `COMBO_WINDOW` 内再轻击仍是 `combo=2`。
5. 收招期间仍不能再滚再砍。挥砍期间仍停步。
6. 敌人轻击没有改。

---

## 3. 编译与磁盘

只同步了 `view/walk/*.blood`。没有覆盖城市场景。

`blood check theword_walk.main` 通过。`blood build theword_walk.main --release -o build\theword_walk.exe` 通过。`SDL3.dll` 在 exe 旁。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 00:45:04**，26780160 字节。

`theword_walk` 浏览器截图本轮没有跑。验收跑的是 Windows exe。

---

## 4. 日志

`C:\World\bones-games-engine\build\theword_walk_swing_phases.log`：

```
walk: light swing combo=1
walk: swing light buildup
walk: swing light strike
walk: swing light recover
walk: light swing combo=2
walk: swing light buildup
walk: swing light strike
walk: swing light recover
walk: heavy swing cost=24.0
walk: swing heavy buildup
walk: swing heavy strike
walk: swing heavy recover
```

六行阶段日志都在。`combo=2` 还在。

---

## 5. 截图

打开过：

- `C:\World\bones-games-engine\build\theword_walk_swing_light.png`（00:45:43）：角色和右手剑还在。日志已过 light strike。镜头偏背后，剑抬在身后。
- `C:\World\bones-games-engine\build\theword_walk_swing_heavy.png`（00:45:56）：角色和右手剑还在。日志已过 heavy strike。剑举得更竖，和轻击不是同一帧姿势。

握持仍停着。这两张图只证明挥砍时角色和剑还在，不证明柄在拳头里。

---

## 6. 还剩什么

- 弹反、Boss 招式表、跳跃落地、跳砍还没做。
- 握持仍停着。
- 侧视镜头还可以再转正一点，本轮验收以阶段日志和角色带剑为准。
