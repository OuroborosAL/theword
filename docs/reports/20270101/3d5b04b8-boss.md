# 步行最小 Boss 招式表

- 报告编号：`3d5b04b8-boss`
- 写于：2027-01-01 1:56 前后（UTC+8）
- 范围：灰港西南狼人走最小招式表。两招、三阶段、半血第二阶段。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有做握持、跳跃落地、跳砍。没有新模型，没有行为树。没有提交 git。

---

## 1. 读过的参照

- `C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- `docs/GOLDEN_RULES.md` 第 2.1、3、8 节
- `docs/AGENTS.md`
- `docs/reports/20270101/3d5b04b8-actions.md` 第 5、6 节
- `docs/reports/20270101/3d5b04b8-parry.md`
- `C:\World\refs\veloren-map\combat-melee\README.md`
- `C:\World\refs\veloren-map\combat-melee\src\01_common__src__states__basic_melee.rs`
- `C:\World\refs\veloren-map\combat-melee\src\02_common__src__states__charged_melee.rs`
- `C:\World\refs\veloren-map\combat-melee\src\07_common__src__states__combo_melee2.rs`
- `C:\World\refs\openmw-map\mwmechanics-combat\README.md`
- `C:\World\refs\openmw-map\mwmechanics-combat\src\aicombat.cpp`
- `C:\World\refs\bones-play-map\mechanics-combo-guard-pursuit\src\04_encounter.blood`（遇敌表，不当 Boss AI）
- `C:\World\refs\bones-play-map\start-top-grip-sword\src\12_king.txt`（只是更大更多心）
- `view/walk/theword_walk.blood`、`README.md`

Bones 工具：

- `bones api kit.Hero.act kit.Hero.doing kit.Hero.acting kit.Hero.learn_whole`
- `bones api anim.move_names anim.MOVES kit.SLASH`
- `bones api --find "built-in moves punch kick"`
- `bones guide --game theword_walk "boss attack windup strike recover"`
- `bones docs` 查 `BONES_SCRIPT` / `BONES_HEADLESS` / `BONES_SHOT`
- `bones check theword_walk`

---

## 2. 改动

文件：

- `view/walk/theword_walk.blood`
- `view/walk/README.md`

规则：

1. 狼人 `foe 3` 记为 `boss_i`。`teach_boss` 登记 `slash`=`BOSS_SLASH`、`heavy`=`BOSS_HEAVY`。其他人形敌人仍 `act("light")`。
2. 招式表：
   - `slash`：前摇 0.28 s，出手 0.12 s，收招 0.38 s，伤害 1，距离 2.05
   - `heavy`：前摇 0.64 s，出手 0.16 s，收招 0.78 s，伤害 2，距离 2.25
3. 自管 `boss_clock` 推进 windup / strike / recover。出手帧才 `foe_strike_player`。前摇和收招期间不追、不开新招。两招轮换。
4. 生命降到一半或以下写一次 `walk: boss phase 2`。第二阶段前摇乘 0.72，休息从 1.15 s 收到 0.55 s。
5. 弹反窗按这一招自己的前摇 `open(logic.ticks(windup))`。格挡、侧面 miss、完美弹反硬直仍走原来的来击结算。
6. HUD 敌人上限改成该敌人真实上限。狼人是 6。

---

## 3. 编译与磁盘

同步了改过的 `view/walk/theword_walk.blood`。没有覆盖城市场景。

`blood check theword_walk.main` 通过。`blood build theword_walk.main --release -o build\theword_walk.exe` 通过。`SDL3.dll` 在 exe 旁。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2027-01-01 01:52:53**，26796032 字节。

`theword_walk` 浏览器截图本轮没有跑。验收跑的是 Windows exe。

---

## 4. 日志

`C:\World\bones-games-engine\build\theword_walk_boss_moves.log`：

```
walk: boss move slash windup
walk: boss move slash strike
walk: boss move slash recover
walk: boss move heavy windup
walk: boss move heavy strike
walk: block absorb hp=4 stam=79.916595 foe=3
walk: boss move heavy recover
walk: hit foe 3 hp=5 dmg=1 combo=1 kind=light
walk: boss phase 2
walk: hit foe 3 hp=3 dmg=2 combo=2 kind=light
walk: boss move slash windup
walk: boss move slash strike
walk: boss move slash recover
walk: boss move heavy windup
walk: boss move heavy strike
walk: boss move heavy recover
```

两招都完整走完三阶段。`walk: boss phase 2` 只出现一次。半血后两招又各走完一轮。对狼人来击出现过 `block absorb`。

---

## 5. 截图

- `C:\World\bones-games-engine\build\theword_walk_boss_windup.png`（01:55:15）：镜头对着狼人。狼人正在重击前摇，武器抬起。HUD 敌人 6/6。
- `C:\World\bones-games-engine\build\theword_walk_boss_strike.png`（01:55:30）：同一只狼人出手，姿势和前摇图不同。玩家身上有受击光，生命 2/5。

锁定时鼠标轨道几乎不动，所以脚本先锁定再解锁，然后侧转镜头。这只为截图。

---

## 6. 还剩什么

- 跳跃落地、跳砍还没做。
- 握持仍停着。
- 完美弹反狼人这轮没有单独重拍；来击结算仍走原来的弹反/格挡/侧面 miss。
- 森林怪和巨鼠仍走旧轻击。
