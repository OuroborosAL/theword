# 步行弹反窗口

- 报告编号：`3d5b04b8-parry`
- 写于：2027-01-01 1:32 前后（UTC+8）
- 范围：短窗弹反 + 按住仍能普通格挡。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有做握持、Boss 招式表、跳跃落地、跳砍。没有提交 git。

---

## 1. 读过的参照

- `C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- `docs/GOLDEN_RULES.md` 第 2.1、3、8 节
- `docs/AGENTS.md`
- `docs/reports/20270101/3d5b04b8-actions.md` 第 4、6 节
- `docs/reports/20270101/3d5b04b8-swing.md`
- `C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\README.md`
- `C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\src\10_window.blood`
- `C:\World\refs\veloren-map\combat-block-parry\README.md`
- `C:\World\refs\veloren-map\combat-block-parry\src\01_common__src__states__basic_block.rs`
- `C:\World\refs\veloren-map\combat-block-parry\src\02_common__src__states__riposte_melee.rs`
- `C:\World\refs\openmw-map\mwmechanics-combat\src\combat.cpp` 的 `blockMeleeAttack`
- `view/walk/theword_walk.blood`、`README.md`

Bones 工具：

- `bones api rule.Window rule.Timing kit.Hero.act kit.Hero.doing kit.Hero.acting`
- `bones api rule.Window.open rule.Window.press rule.Window.step rule.Window.caught logic.ticks`
- `bones guide --game theword_walk "block parry"`
- `bones docs` 查 `BONES_SCRIPT` / `BONES_HEADLESS` / `BONES_SHOT`
- `bones check theword_walk`

---

## 2. 改动

文件：

- `view/walk/theword_walk.blood`
- `view/walk/README.md`
- `view/walk/package.blood`（加上 `rule` 依赖，才能用 `rule.Window`）

规则：

1. `Game.parry = rule.Window { before: 10, best: 3 }`。敌人开始轻击时 `open(logic.ticks(LIGHT_LANDS))`，约 13 tick 后出手。
2. 非篝火按下 Ctrl / LT 时 `press()`。每 tick 在按下之后、敌人结算之前 `step()`。每次来击只判一次按下。锤键会判早。
3. 窗内正面且 `caught()`：`.Perfect` 写 `walk: parry perfect`，不扣血，敌人硬直 1.5 s，开反击窗；窗内轻击写 `walk: parry riposte`。`.Good` 写 `walk: parry good`，不扣血。
4. 早按、不按、窗外：若仍正面按住且耐力够，写 `walk: block absorb`。否则扣血，写 `walk: player hp=`。
5. 侧面仍写 `walk: block miss angle`。耐力空仍格挡失败。按住不取消已打开的弹反窗。普通格挡不算完美弹反。
6. 已有弹反窗未关时，后来的敌人轻击不重开窗，避免抢走当前来击。
7. HUD 可显示 `弹反窗` / `弹反` / `反击`。键位未改。篝火旁 LT 仍是加耐力。

---

## 3. 编译与磁盘

只同步了 `view/walk/*.blood`。没有覆盖城市场景。

`blood check theword_walk.main` 通过。`blood build theword_walk.main --release -o build\theword_walk.exe` 通过。`SDL3.dll` 在 exe 旁。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 01:28:43**，26783232 字节。

`theword_walk` 浏览器截图本轮没有跑。验收跑的是 Windows exe。

---

## 4. 日志

成功：`C:\World\bones-games-engine\build\theword_walk_parry_ok.log`

```
walk: block start
walk: parry perfect
walk: foe 0 recover 1.4833333
```

该次锁定后来击生命仍是 4，没有再写 `walk: player hp=`。

失败：`C:\World\bones-games-engine\build\theword_walk_parry_fail.log`

```
walk: block start
walk: block end
walk: poise 50.0 / 100.0
walk: hit stun 0.32
walk: player hp=3
```

早按后松开，没有 `parry perfect` / `parry good`。

按住格挡：`C:\World\bones-games-engine\build\theword_walk_parry_hold.log`

```
walk: block absorb hp=4 stam=78.51657 foe=0
```

按住没有写成弹反。

反击另跑：`C:\World\bones-games-engine\build\theword_walk_parry_riposte.log`

```
walk: parry perfect
walk: light swing combo=1
walk: parry riposte
```

出生后第一次来击仍会扣血到 `hp=4`，因为当时还在篝火半径里，举剑不开。验收看的是离开篝火并锁定后的那一次。

---

## 5. 截图

- `C:\World\bones-games-engine\build\theword_walk_parry_ok.png`（01:31:26）：侧前方能看到玩家和正面持斧敌人。玩家举剑，HUD 有格挡 / 弹反 / 反击，生命 4/5。
- `C:\World\bones-games-engine\build\theword_walk_parry_fail.png`（01:31:50）：同一侧前方。玩家身上有受击光，生命 3/5，敌人正在出手。

锁定时鼠标轨道几乎不动，所以脚本先锁定转身，再解锁后侧转镜头。这只为截图，不改操作。

---

## 6. 还剩什么

- Boss 招式表、跳跃落地、跳砍还没做。
- 握持仍停着。
- 侧面 `block miss angle` 和耐力空失败沿用旧规则，本轮没有单独重拍。
- 普通弹反 `walk: parry good` 代码已接上，本轮验收日志拿到的是 `parry perfect`。
