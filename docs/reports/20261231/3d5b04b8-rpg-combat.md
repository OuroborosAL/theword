# 步行战斗对照与生物加载

- 报告编号：`3d5b04b8-rpg-combat`
- 写于：2026-12-31 19:50 前后（UTC+8）
- 范围：按仓库外 Veloren / OpenMW 的规则，给步行切片补动作收招、耐力回复、受击硬直，并加载 `creatures/`。
- 没有把 GPL 源码拷进本仓库。没有改城市场景。没有提交 git。

---

## 1. 读过的参照

项目说明：

- `docs/reference/RPG_COMBAT.md`
- `docs/GOLDEN_RULES.md`
- `view/walk/README.md` 控制约定
- `view/walk/theword_walk.blood`

Veloren：

- `C:\World\refs\veloren\common\src\comp\character_state.rs`
- `C:\World\refs\veloren\common\src\states\roll.rs`
- `C:\World\refs\veloren\common\src\states\basic_melee.rs`
- `C:\World\refs\veloren\common\src\comp\energy.rs`
- `C:\World\refs\veloren\common\src\comp\poise.rs`
- `C:\World\refs\veloren\common\src\comp\health.rs`
- `C:\World\refs\veloren\common\systems\src\melee.rs`

OpenMW：

- `C:\World\refs\openmw\apps\openmw\mwmechanics\combat.cpp`
- `C:\World\refs\openmw\apps\openmw\mwmechanics\combat.hpp`
- `C:\World\refs\openmw\apps\openmw\mwmechanics\character.cpp`
- `C:\World\refs\openmw\apps\openmw\mwmechanics\creaturestats.hpp`

对照后只取这切片用得上的规则：翻滚和近战的起步 / 出手 / 收招，耐力从慢到快回复，受击硬直，简化架势，低耐力时重击更贵。没有做格挡、击倒、完整伤害公式。

---

## 2. 改了哪些规则

文件：`view/walk/theword_walk.blood`、`view/walk/README.md`。

1. **收招。** 翻滚位移 0.55 s 后再留 0.28 s。后撤后留 0.18 s。轻击收招 0.26 s，重击 0.40 s。收招期间不能再滚、再撤、再砍。日志：`walk: swing recover 0.26`。
2. **耐力回复。** 停手后 `stam_rate` 从 0 加速，上限 28/s。跑步、挥砍、硬直时清零。日志可见两次轻击之间耐力从约 72 回到约 90。
3. **受击硬直。** 被打中后硬直 0.32 s，打断当前挥砍。日志：`walk: hit stun 0.32`。
4. **简化架势。** 1.15 s 内连续挨打达到 2 次，硬直改为 0.62 s，日志 `walk: poise stagger`。这次无窗脚本没有打出第二次连续受击。
5. **低耐力重击。** 耐力仍不够就拒绝。耐力低于上限 35% 时，重击额外多耗 10。
6. **锁定。** 攻击和收招期间仍 `face_lock`。攻击日志 `lock=true`。
7. **控制约定未改。** 没有反转轴。W 仍让出生 z 减小。

生物：

- 读到 `creatures/MANIFEST.md`。
- 动物：`Dog.glb`、`Raven.glb`、`Cat.glb`、`Rat.glb`，按实测最长轴缩到成人世界尺寸。
- 怪物：Werewolf、ForestMonster 用各自 `.map` adopt 成功。GiantRat 人形 adopt 不做，隐藏胶囊并显示缩小后的 GLB，作为敌对单位。
- 没有占位方块。

---

## 3. 编译与磁盘

同步了 `view/walk/*.blood` 和 `view/assets/creatures/`。编译器用 `C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe`，`BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe`。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 19:49:08**，26696192 字节。

中间有一次链接失败，因为别的进程占用了 exe。等到没有 `theword_walk` 后再编成功。

---

## 4. 截图与日志

打开看过：

| 截图 | 看见什么 |
| --- | --- |
| `build\theword_walk_rpgc_spawn.png` | 灰港出生。Rocketbox 玩家。左右有缩小后的白鸟。左侧有大型兽形怪物。军事敌人持斧。敌人余 6。 |
| `build\theword_walk_rpgc_walk.png` | 按 W 后角色沿主路向前。左侧狼人清晰。军事敌人仍在。 |
| `build\theword_walk_rpgc_attack.png` | HUD 写锁定。玩家对着军事敌人。右侧白鸟。敌人余 6。 |

关键日志：

```
walk: creatures manifest found
walk: animal loaded creatures/Dog.glb scale=0.097222224
walk: animal loaded creatures/Raven.glb scale=0.34042555
walk: animal loaded creatures/Cat.glb scale=0.19379845
walk: animal loaded creatures/Rat.glb scale=0.14056225
walk: wore werewolf from creatures/Werewolf.glb height=2.05
walk: wore forest-monster from creatures/ForestMonster.glb height=1.75
walk: monster hostile creatures/GiantRat.glb scale=0.06245121 shown as GLB
walk: tick=1 ... z=92.0 ... living=6
walk: tick=120 ... z=87.7349          # W 之后 z 减小
walk: hit stun 0.32
walk: lock on 0
walk: light swing
walk: swing recover 0.26
walk: hit foe 0 hp=3
```

攻击脚本在收招修好后：第一次轻击后进入 recover，紧接着的第二次按键没有立刻再砍；稍后第三次轻击打中 foe 0。

---

## 5. 没有做的事

- 没有粘贴 Veloren 或 OpenMW 代码。
- 没有做格挡、击倒、完整 OpenMW 命中公式。
- 没有改城市场景。
- 没有提交。
- 架势第二次连击没有在这次脚本里打出来。
- 开窗手感仍以玩家实按为准。
