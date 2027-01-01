# 步行战斗与 RPG 加深

- 报告编号：`3d5b04b8-deepen`
- 写于：2026-12-31 20:14 前后（UTC+8）
- 范围：对照 Veloren / OpenMW 全图，给步行切片补格挡、轻击连段、可见架势、敌人追击收招、最小背包，以及篝火力量升级。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有提交 git。没有把 GPL 源码拷进本仓库。

---

## 1. 读过的参照

Veloren 全图，没有只读旧的 11 个抽样目录：

- `C:\World\refs\veloren-map\INDEX.md`
- `C:\World\refs\veloren-map\GAPS.md`
- `C:\World\refs\veloren-map\combat-block-parry\README.md`
- `C:\World\refs\veloren-map\combat-melee\README.md`
- `C:\World\refs\veloren-map\rpg-poise\README.md`
- `C:\World\refs\veloren-map\rpg-combo\README.md`
- `C:\World\refs\veloren-map\rpg-inventory-loadout\README.md`
- `C:\World\refs\veloren-map\ai-agents\README.md`

OpenMW 全图：

- `C:\World\refs\openmw-map\INDEX.md`
- `C:\World\refs\openmw-map\GAPS.md`
- `C:\World\refs\openmw-map\mwmechanics-combat\README.md`
- `C:\World\refs\openmw-map\mwmechanics-ai-actors\README.md`
- `C:\World\refs\openmw-map\mwworld-inventory\README.md`

对照后只取这切片用得上的规则：正面格挡耗耐力、轻击第二段、可见 Poise、敌人追击后收招、最小背包、篝火力量。没有做联网、法术书、OpenMW 命中率公式、完整装备栏。

---

## 2. 新规则

文件：`view/walk/theword_walk.blood`、`view/walk/README.md`。

1. **格挡。** 非篝火按住 LT / L2 或键盘 Ctrl 举剑。正面来伤挡住，扣 16 耐力，举着时再按 7/s 耗耐力。耐力空了格挡失败。篝火旁 LT 仍加耐力。日志：`walk: block start`、`walk: block absorb hp=4 stam=78.51657 foe=0`。
2. **轻击连段。** 第一段 `combo=1`，伤害 1。收招结束后 0.48 s 内再轻击进入第二段 `combo=2`，伤害 2。日志写出 `combo=1` / `combo=2`。
3. **可见架势。** 上限 100。每次挨打扣 50。HUD 有「架势」条。架势空了硬直 0.62 s，日志 `walk: poise break 0.62`。
4. **敌人追击。** 玩家进入 18 m 后追、近身砍、砍完收招 0.42 s。打倒仍给 40 魂。日志：`walk: foe 0 chase`、`walk: foe 0 swing`、`walk: foe 0 recover 0.42`。
5. **最小背包。** HUD 写 `背包  Heavy Sword   药瓶 3 / 3   魂`。没有完整装备栏。
6. **篝火力量。** 升级仍只在篝火。键盘 3 或手柄 Guide 加力量。力量提高轻击 / 重击伤害。第一次仍要 60 魂。日志：`walk: level strength=2 rank=2 souls=20`。
7. **控制约定。** README 补上格挡和连段。轴没有反转。出生按 W，z 从 92.0 降到 88.79。

绑定：

| 动作 | 键盘 | 手柄 |
| --- | --- | --- |
| 格挡 | Ctrl | LT / L2，非篝火按住 |
| 轻击连段 | J / 鼠标左键 | X / RT |
| 加力量 | 3 | Guide |
| 加耐力 | 2 | 篝火旁 LT / L2 |
| 加生命 | 1 | R3 |

新动作都走了 `k.bind`，同时给键和手柄。

---

## 3. 编译与磁盘

同步了 `view/walk/*.blood` 和 `view/assets/creatures/`。没有覆盖城市场景。编译器用 `C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe`，`BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe`，`BLOOD_STD_STORE=C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store`。

`blood check theword_walk.main` 通过。`blood build theword_walk.main --release -o build\theword_walk.exe` 通过。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 20:12:40**，26703872 字节。

重建前关掉了「废土行者」窗口。编完后已重新打开，进程 `theword_walk` 于 20:13:49 启动。

---

## 4. 日志摘录

追击，玩家站在出生点：

```
walk: tick=1 ... z=92.0 foe=2.398889 86.50255 ... poise=100.0 flasks=3
walk: foe 0 chase gap=5.50164 x=2.2003605 z=86.957535
walk: foe 0 chase gap=2.1014209 x=0.8405086 z=90.07399
walk: foe 0 swing gap=1.8464028
walk: poise 50.0 / 100.0
walk: hit stun 0.32
walk: player hp=4
walk: foe 0 recover 0.42
```

格挡。先走开篝火，再按住 Ctrl。未格挡时挨打 hp 从 5 到 4；格挡后两次来伤 hp 仍是 4：

```
walk: player hp=4
walk: block start
walk: foe 0 swing gap=1.826306
walk: block absorb hp=4 stam=78.51657 foe=0
walk: block absorb hp=4 stam=54.349762 foe=0
walk: block end
walk: player hp=3
```

轻击连段：

```
walk: light swing combo=1
walk: hit foe 0 hp=3 dmg=1 combo=1 kind=light
walk: swing recover 0.26
walk: combo window 0.48
walk: light swing combo=2
walk: hit foe 0 hp=1 dmg=2 combo=2 kind=light
walk: foe 0 down souls=40
```

架势打空：

```
walk: poise 50.0 / 100.0
walk: poise 8.799957 / 100.0
walk: poise 0.0 / 100.0
walk: poise break 0.62
walk: player hp=2
```

篝火升级：

```
walk: foe 0 down souls=40
walk: rested at bonfire souls=40 rank=1 hp=5 stam=100.0 flasks=3
walk: foe 0 down souls=80
walk: level strength=2 rank=2 souls=20
```

出生按 W：

```
walk: tick=1 ... z=92.0
walk: tick=40 ... z=90.44499
walk: tick=70 ... z=88.79498
```

---

## 5. 截图

打开看过：

| 截图 | 看见什么 |
| --- | --- |
| `build\theword_walk_deepen_spawn.png` | 灰港出生。HUD 有架势 100/100、背包 Heavy Sword、药瓶 3/3、魂 0。篝火提示含 3 加力量。底栏写 LT / Ctrl 格挡和连段。 |
| `build\theword_walk_deepen_combo.png` | 锁定后打倒灰港敌人。魂 40。HUD 仍有架势和背包。敌人 0/4。 |
| `build\theword_walk_deepen_block.png` | 离开篝火后锁定。生命 3/5，耐力约 47，架势 50。背包和 Heavy Sword 仍在。 |
| `build\theword_walk_deepen_level.png` | 力量 2，等级 2，魂 20。篝火提示升级需 80 魂。 |
| `build\theword_walk_deepen_poise.png` | 连续挨打后架势 0.0/100.0，生命 2/5。背包仍显示 Heavy Sword 和药瓶。 |

日志：

- `build\theword_walk_deepen_spawn.log`
- `build\theword_walk_deepen_chase.log`
- `build\theword_walk_deepen_block.log`
- `build\theword_walk_deepen_combo.log`
- `build\theword_walk_deepen_level.log`
- `build\theword_walk_deepen_poise.log`
- `build\theword_walk_deepen_w.log`

---

## 6. 没有做的事

- 没有粘贴 Veloren 或 OpenMW 代码。
- 没有做联网、完整法术书、OpenMW 命中率公式、完整装备栏。
- 没有写 `runs/`，没有开观察者或 LLM。
- 没有改城市场景。
- 没有提交。
- 开窗手感仍以玩家实按为准。无窗脚本用键盘 Ctrl / J / 3，没有在无窗里实按手柄 LT。
