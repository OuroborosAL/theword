# RPG 与战斗参照源码

日期：2026-12-31。给步行切片对照用。

分题目录见 [`README.md`](README.md) 和 `C:\World\refs\catalog\`。本文件保留总表。

参照仓在仓库外，不把对方源码拷进本仓库：

- Veloren：`C:\World\refs\veloren`，提交 `7dc1175`，GPL-3.0
- OpenMW：`C:\World\refs\openmw`，提交 `ad93aae`，GPL-3.0

读这些文件，按它们的规则改我们自己的 `view/walk/theword_walk.blood`。不要粘贴对方代码。

当前切片已经有：生命、耐力、魂、药瓶、篝火、翻滚、后撤、轻击、重击、锁定、死亡掉魂。缺的是更完整的动作阶段、耐力回复曲线、受击硬直。

---

## 1. 先读这些文件

### Veloren：动作状态机

| 文件 | 看什么 |
| --- | --- |
| `common/src/comp/character_state.rs` | 角色状态闭集：Idle、Wielding、Roll、BasicMelee、BasicBlock、Stunned |
| `common/src/states/roll.rs` | 翻滚分三段：buildup、movement、recover。翻滚期间有攻击免疫 |
| `common/src/states/basic_melee.rs` | 近战分 buildup、swing、recover。`hit_timing` 决定何时结算 |
| `common/src/states/wielding.rs` | 持武时才能攻击、格挡 |
| `common/src/states/basic_block.rs` | 格挡是独立状态 |
| `common/src/states/stunned.rs` | 受击硬直 |
| `common/src/states/combo_melee2.rs` | 连击 |

### Veloren：RPG 数值

| 文件 | 看什么 |
| --- | --- |
| `common/src/comp/health.rs` | 生命变化带原因、时间和是否精确命中 |
| `common/src/comp/energy.rs` | 耐力。回复从 0 开始加速，不是固定每秒加同一值 |
| `common/src/comp/poise.rs` | 架势。打空后进入硬直 |
| `common/src/comp/combo.rs` | 连击计数 |
| `common/systems/src/melee.rs` | 近战命中后同时改生命、耐力、架势、击退 |
| `common/src/combat.rs` | 伤害公式与攻击选项 |
| `common/systems/src/character_behavior.rs` | 每 tick 推进当前状态 |
| `common/systems/src/controller.rs` | 输入如何切状态 |

### OpenMW：RPG 与战斗结算

| 文件 | 看什么 |
| --- | --- |
| `apps/openmw/mwmechanics/creaturestats.hpp` | 生命、法力、疲劳 |
| `apps/openmw/mwmechanics/npcstats.hpp` | NPC 技能与属性 |
| `apps/openmw/mwmechanics/combat.cpp` | 命中、格挡、伤害、击倒 |
| `apps/openmw/mwmechanics/combat.hpp` | `getHitChance`、`blockMeleeAttack` |
| `apps/openmw/mwmechanics/character.cpp` | 走、跑、攻击动画状态 |
| `apps/openmw/mwmechanics/movement.hpp` | 移动意图 |
| `apps/openmw/mwrender/camera.cpp` | 第三人称镜头碰撞 |
| `apps/openmw/mwinput/actions.hpp` | 动作闭集：走、跑、跳、休息、切换视角 |

---

## 2. 对照我们现在的代码

| 我们现在 | 参照里对应的做法 | 这次可调的方向 |
| --- | --- | --- |
| 翻滚只有 `ROLL=0.55` 一段计时 | Veloren 翻滚分起步、位移、收招 | 收招期间不能立刻再滚、再砍 |
| 轻击 `LIGHT_LANDS=0.22`，重击 `HEAVY_LANDS=0.34` | Veloren 近战分 buildup / swing / recover，命中落在 swing 的某一比例 | 出伤后留 recover，不要立刻接下一下 |
| 耐力回复固定 `STAM_REGEN=26` | Veloren `Energy.regen` 从 0 加速 | 停手后先慢后快，跑和砍时不回 |
| 耐力不够就不能出招 | OpenMW 疲劳项影响命中、格挡和多数动作 | 低耐力时重击更亏，或直接拒绝 |
| 受击只扣 `hp`，没有硬直 | Veloren `Stunned`，OpenMW `getHitRecovery` / `getKnockedDown` | 被打中后短暂停步、打断当前攻击 |
| 没有架势 | Veloren `Poise` | 可先做简化：连续挨打进入短硬直 |
| 锁定后 `face_lock` | 第三人称动作游戏都在锁定时面向目标 | 保持，攻击中也面向锁定目标 |
| 药瓶、篝火、掉魂已有 | OpenMW 休息恢复，Veloren 死亡处理 | 保持现有魂类第一圈 |

---

## 3. 代理怎么用

1. 先读本文件，再打开上表里的源文件。
2. 只改 `view/walk/`。不改城市场景，不把 GPL 源码写进本仓库。
3. 一次只补当前切片用得上的规则：动作阶段、耐力回复、受击硬直。
4. 改完同步、编译、无窗验收，再开窗。
5. 交回时写清：读了哪些参照文件，改了哪几条规则，日志或截图在哪。
