# 步行与战斗：动作参照研究

- 报告编号：`3d5b04b8-actions`
- 写于：2027-01-01 0:10 前后（UTC+8）
- 范围：只读参照，对照当前切片的奔跑、跳跃、挥砍、弹反、Boss/复杂动作。
- 本轮没有改 `view/walk/`，没有改城市场景，没有提交 git。没有把 GPL 源码拷进本仓库。握持任务仍停着。

---

## 0. 本轮怎么查

先读 Bones 技能，再用工具问引擎，不先读 `engine/`、`library/`：

- `C:\World\theword-git\.cursor\skills\bones\SKILL.md`
- `bones api kit.Hero.step kit.Hero.learn_whole kit.Hero.act kit.Hero.doing kit.Hero.acting anim.move_names`
- `bones api anim.move_names kit.Hero.landing kit.Hero --more`
- `bones guide --game theword_walk "run jump attack parry"`
- `bones check theword_walk`：通过

项目规则：`docs/GOLDEN_RULES.md` 第 2.1、8 节；`docs/AGENTS.md`。真源是 `view/walk/theword_walk.blood` 与 `README.md`。引擎副本在 `games/theword_walk/`。本轮没有同步，因为没有改代码。

引擎给出的动作接口：

- `Hero.step(world, go, fast, jump, turn)`：`go` 长度最多 1；`fast` 用 `Hero.run`
- `Hero.learn_whole(name, words, hold)`：`words` 可以是 `anim.move_names()` 里的名字，或配方
- `Hero.act` / `doing` / `acting`
- `Hero.landing()`：落地冲击；`start_third` 在 `body.landed > 3.0` 时调用
- `Hero.run` 默认 5.4；切片写成 `RUN_SPEED` 6.3
- 跳跃高度看 `h.body.d.jump_height`，默认 1.1 m

`guide` 指出切片跳跃在 `theword_walk.blood` 的 `hero.step(..., jump, ...)`，奔跑常量是 `STAM_RUN`、`RUN_SPEED`、`STICK_RUN`。

---

## 1. 奔跑

### Bones

`start_third`：`C:\World\refs\bones-play-map\start-third-camera-walk\src\13_start_third.blood`

- 输入：`k.bind("run", ..., KEY_LSHIFT, PAD_X)`，`held("run")`
- 速度：`hero.step(..., held("run"), jump, true)`。`fast=true` 时用 `Hero.run`
- 耐力：这个样本不扣耐力
- 动画：`Hero.step` 里按真实位移填 `anim.Move`，走跑由腿部步态跟速度，不另播一条“run”全身动作

`mechanics-health-stamina`：`.../src/02_stamina.blood` 的 `LampMiner.tick`

- 跑时 `breath.burn`，有呼吸则速度 6.0，否则 3.0
- 这是样本自己的 Meter，没有接进切片

### Veloren

- 输入进 `Controller.inputs.move_dir`：`C:\World\refs\veloren-map\controller-physics\src\05_common__src__comp__controller.rs`
- 每 tick `handle_move` → `ground_move`：`character-states/src/48_common__src__states__utils.rs`。加速度乘 `move_speed_modifier`、地面摩擦、当前 `StageSection` 的移速修正
- `Idle` 状态里潜行把效率降到 0.4：`character-states/src/23_common__src__states__idle.rs`
- 动画由 `CharacterState` 和速度选：`animation/src/02_voxygen__anim__src__character__mod.rs` 的 `RunAnimation`；`figure/mod.rs` 按状态播
- 耐力在 Veloren 是 Energy，主要给技能，不是切片这种持续跑扣条

### OpenMW

- `CharacterController` 按移动选 `CharacterState`，刷新 `refreshMovementAnims`：`mwanimation/src/character.hpp`
- 疲劳影响战斗命中，不在本切片公式里
- 物理胶囊由 `mwphysics` 的 `Actor` / `MovementSolver` 推进

### 我们现在

`view/walk/theword_walk.blood`：

- 走 3.3，跑 6.3。左杆推满或 L3 / Shift，且耐力 > 0.5，才 `running=true`
- `hero.run` 在翻滚时临时 9.5，否则 `RUN_SPEED`
- 跑扣 `STAM_RUN` 13/s，日志 `walk: stamina ... run drain`
- 挥砍、格挡、硬直、收招时 `go` 为零，不能跑
- `Hero.step(..., running, jump, ...)`

缺什么：

- 没有单独的跑步全身动作名；依赖 Bones 步态
- 没有 Veloren 那种按攻击阶段改移速（切片是直接把 `go` 清零）
- 没有 OpenMW 的走/跑动画组切换表
- 耐力空了只是不能进入 `running`，没有“力竭减速”的单独状态

一句话：奔跑已经能从输入走到速度、扣耐力和 Bones 步态；缺的是阶段移速和力竭状态，不是再绑一个跑键。

---

## 2. 跳跃

### Bones

`start_third` 第 49–61 行：

- `pressed("jump")`，着地才 `hear("jump")`
- `hero.step(..., jump, ...)`
- 落地 `body.landed > 3.0` 时 `k.hit("land", hero.landing())`

`Hero.step` 用向上速度判断是跳还是掉，再走 `anim.Leap` 姿势。`kit-hero-grip` 摘录写了这一点。

`mechanics-combo-guard-pursuit/src/13_airmoves.blood`：空中可再跳一次、可冲刺；落地或捡到坚果才恢复。这是平台动作样本，不是魂类跳砍。

### Veloren

`handle_jump`：`character-states/src/48_common__src__states__utils.rs`

- 只在 `physics.on_ground` 时给冲量；水中除非贴墙，否则不跳
- `Idle` 每 tick 调用 `handle_jump`
- 另有 `handle_walljump`
- 动画：`JumpAnimation`，`JumpingState` 在 OpenMW 一侧也分成空中/落地

跳砍：`combat-melee/src/05_common__src__states__leap_melee.rs`

- `StageSection::Buildup` → `Movement`（`ForcedMovement::Leap`）→ `Action` → `Recover`
- 这是技能跳斩，不是普通跳跃附带一刀

### OpenMW

- `CharacterController::JumpingState`：`None` / `InAir` / `Landing`
- `refreshJumpAnims`
- 物理在 `mwphysics` 推胶囊；地图副本的 `actor.hpp` 没有单独导出跳跃函数名，跳跃状态在角色控制器里

### 我们现在

- 十字键上 / `V`。着地，且没有翻滚、挥砍、硬直才跳
- `Hero.step` 第四参 `jump`
- 离地写 `walk: jump y=...`，空中写 `walk: jump air y=...`，落地写 `walk: jump land peak=...`
- 已验收峰值约 `y=1.0616168`，站立 `y=0.0`
- 空中仍可被现有 `Hero.step` 带着走；没有跳砍
- 没有调用 `hero.landing()`，没有落地硬直或落地伤害
- 跳跃中 `doing()` 仍可能是空，轻击条件没有单独禁空中挥砍以外的完整空中状态机

缺什么：

- 落地反馈：`start_third` 的 `landed` / `landing()`
- 空中状态名，便于禁跑砍或允许跳砍
- Veloren `leap_melee` 那种跳斩
- 墙跳、二段跳。魂类切片不必先做

一句话：普通跳跃已经能起跳、离地、落地回站立高度；缺落地处理和跳砍，不缺再抬跳跃高度。

---

## 3. 挥动武器

### Bones

`start_top`：`start-top-grip-sword/src/23_start_top.blood`

- `learn("slash", kit.SLASH)`，不是 `learn_whole`
- `buffered("strike")` 且不在挥砍中则 `act("slash")`
- `STROKE` 0.36 s 内算 striking，移速降到 2.0，不能转向
- `acting()` 从小于 `CUT` 0.07 跨到大于等于 0.07 时 `cut()` 结算
- 命中看距离、朝向、墙

`kit-hero-grip`：`learn_whole` / `act` / `acting` / `doing`。`hold=true` 会停在最后一帧。

`chain.blood`：一招有 `busy` 和 `open`。busy 期间按键会记下，结束后再出。下一招必须 `after` 对上当前招。这是连段表。

`combo.blood`：限时加分，不是出招表。

### Veloren

`basic_melee.rs`：`buildup_duration` → `swing_duration`（`hit_timing` 比例出手）→ `recover_duration`。阶段名 `StageSection::{Buildup, Action, Recover}`。

`combo_melee2.rs`：每段自己的 buildup/swing/recover，打完一段再进下一段 Buildup。`comp/combo.rs` 的 `Combo` 计数，7.5 s 后开始衰减。

动画：`figure/mod.rs` 把 `BasicMelee`、`ComboMelee2`、`FinisherMelee` 等状态映射到不同动画。

### OpenMW

`CharacterController::UpperBodyState`：`AttackWindUp` → `AttackRelease` → `AttackEnd`。

`calculateWindUp()` 给出蓄力。命中在动画文字键回调里进 `combat.cpp` 的命中与 `getHitChance`。

攻击类型由移动方向选 slash/chop/thrust：`getMovementBasedAttackType`。

### 我们现在

`teach_hero`：

- `learn_whole("light"/"heavy", kit.SLASH, false)`：轻重同一条 SLASH
- 轻击 `LIGHT_LANDS` 0.22 s 结算，重击 `HEAVY_LANDS` 0.34 s
- 动作结束后进入 `LIGHT_RECOVER` 0.26 / `HEAVY_RECOVER` 0.40
- 轻击收招后 `COMBO_WINDOW` 0.48 s 内再轻击，`combo=2`，伤害更高
- 收招期间 `ready_act()` 为假，不能再滚再砍
- 右手空手则 `try_hit` 直接 `walk: light missed unarmed`

缺什么：

- 没有前摇阶段。现在是一开始就算 striking，到点才结算
- 轻重共用 `kit.SLASH`，没有第二条挥砍动作
- 连段只有第二下轻击，没有 `chain.blood` 那种招式表
- 没有 Veloren 的 `hit_timing` 比例，也没有 OpenMW 的动画命中键
- 输入在 busy 时直接丢掉，没有 chain 的愿望缓存

一句话：挥砍已经能登记、按 `acting()` 出手、收招上锁、打出第二段轻击；缺前摇、轻重分动作、连段表。

---

## 4. 弹反

### Bones

`mechanics-combo-guard-pursuit/src/10_window.blood`：

- `rule.Window { before: 10, best: 3 }`：来击前 10 tick 内举盾算挡住，最后 3 tick 算完美
- 早按 `.Early`，不按 `.Missed`，刚好 `.Good`，最后一刻 `.Perfect` 并把对手打倒 1.5 s
- 连打键会判早，不能靠锤键

切片没有接 `rule.Window`。

### Veloren

`combat-block-parry/src/01_common__src__states__basic_block.rs`：

- 格挡自己也走 Buildup / Action / Recover
- `can_hold` 为真时 Action 可一直举着
- `ParryWindow { buildup, recover }`：只在前摇或收招段 `is_parry` 为真
- 成功弹反回 Energy：`energy_regen`

`riposte_melee.rs`：弹反成功后才从 Buildup 进入 Action 反击；Buildup 结束仍未弹反则直接 Recover。空挥用更长的 `whiffed_recover_duration`。

### OpenMW

`combat.cpp` 的 `blockMeleeAttack`：

- 必须左手 `Slot_CarriedLeft` 是盾
- `isReadyToBlock`
- 来向要落在 `fCombatBlockLeftAngle` 到 `fCombatBlockRightAngle`
- 再用 Block 技能、敏捷、幸运和对方挥砍力度掷命中
- 这是技能格挡，不是魂类完美弹反窗口

### 我们现在

- 按住 LT / Ctrl 进入 `blocking`，`learn_whole("block", "guard", true)`
- 正面、耐力够则 `walk: block absorb`，扣 `BLOCK_HIT` 16
- 侧面写 `block miss angle`
- 没有记录格挡开始后的经过时间
- 没有完美窗口，没有弹反硬直，没有反击招
- 左手无盾仍可举剑格挡，只是不挂盾

缺什么：

- 按下格挡后的短窗口，而不是按住期间一律吸收
- 完美/普通两档
- 弹反成功后的反击或敌人硬直
- 锤键惩罚

一句话：现在只有按住正面格挡；弹反缺的是时间窗和成功后的反击，不是再做一个按住键。

---

## 5. Boss / 复杂动作

### Veloren

行为树在 `server/agent`：

- `action_nodes.rs` 的 `attack` / `attack_inner` 按身体和技能选动作
- `attack.rs` 的 `handle_simple_melee`：近了就 `push_basic_input(Primary)`，远了 `path_toward_target`，人形偶尔 `Roll`
- 真正的多段、前摇、出手、收招仍落在角色状态：`basic_melee`、`combo_melee2`、`leap_melee`、`leap_shockwave`
- `leap_shockwave.rs` 同样有 movement/buildup/swing/recover，并带伤害、架势伤害、冲击波角度
- 阶段切换靠换 `CharacterState` 和技能表，不靠切片这种单一 `light`

### OpenMW

- `AiSequence`：栈顶包每帧跑，完成弹出。包类型含 Combat、Pursue、Cast
- `AiCombat`：pursue / follow / attack。进入打击距离后 `mAttack=true`，`calculateWindUp()` 蓄力，再释放
- `AiCombatStorage` 有 `mAttackCooldown`、`mReadyToAttack`、`mCurrentAction`
- 没有单独名叫 Boss 的类；复杂敌人仍走同一套 Combat 包加角色攻击状态

### Bones

- `encounter.blood` 是走路遇敌表，不是 Boss 招式表
- `start_top` 的 king 只是更大、更多心的果冻，跳跃节奏仍是 crouch/leap/land/hop
- 切片敌人 `step_one_foe`：18 m 内追，1.85 m 内 `act("light")`，出手 0.22 s，收招 0.42 s。狼人等额外敌人也走同一套轻击

### 我们若做最小 Boss，先搭哪一层

先搭**动作阶段层**，不要先做行为树或新模型。

最小一层只要：

1. 一张招式表：名字、前摇、出手、收招、伤害、距离
2. 当前招 + `acting()` 或自管计时，按阶段推进
3. HUD/日志写出 `windup` / `strike` / `recover`
4. 生命低于一半换第二招或缩短前摇

Veloren 的状态机、OpenMW 的 Combat 包，都可以后加。没有阶段层，Boss 只会重复现在的敌人轻击。

一句话：三边都把复杂动作拆成前摇、出手、收招；我们缺的是这张阶段表，不是先做完整 AI。

---

## 6. 下一步实现顺序

只改 `view/walk/`。握持继续停。每一步都要有完成定义和验收图或日志。

### 第一步：玩家挥砍分阶段

先做这个。后面的弹反和 Boss 都要前摇/出手/收招。

- 轻击、重击分开登记动作；至少重击不要再和轻击共用同一条观感
- 用 `acting()` 分成 buildup / strike / recover
- 出手帧仍结算伤害
- 完成定义：日志出现 `walk: swing light buildup`、`walk: swing light strike`、`walk: swing light recover`；重击同样三行
- 验收：侧视挥砍图一张；连段仍能打出 `combo=2`

### 第二步：弹反窗口

- 格挡改为按下后的短窗，不再只靠按住
- 窗内正面来击：普通格挡或完美弹反
- 完美弹反让敌人进入短硬直，并可接一次反击
- 完成定义：日志 `walk: parry perfect` 或 `walk: parry good`；早按或窗外仍受伤
- 验收：弹反成功图、失败挨打图；LT 仍能格挡，但不取消弹反窗

### 第三步：最小 Boss 招式表

- 选一名现有敌人或新单位，给两招：普通砍、慢重击
- 每招走同一套三阶段
- 半血换招或缩短前摇
- 完成定义：日志 `walk: boss move ... windup/strike/recover`，半血出现 `walk: boss phase 2`
- 验收：前摇可读的一张图、出手一张图

### 第四步：跳跃落地

- 落地调用现有 `Hero.landing()` 或至少写 `walk: land`
- 大落地可短硬直
- 完成定义：跳跃日志之外再有落地行
- 验收：落地瞬间图

### 第五步：跳砍

- 空中按轻击进入跳砍，落地收招
- 完成定义：日志 `walk: jump attack`
- 验收：空中挥砍图

奔跑先不动。它已经能跑、能扣耐力。等阶段层做好，再决定挥砍时是停步还是减速。

---

## 7. 读过的路径

Bones 技能与工具：技能 `SKILL.md`；`api` / `guide` / `check`。

Bones 玩法图：

- `C:\World\refs\bones-play-map\INDEX.md`、`GAPS.md`
- `start-third-camera-walk\README.md`、`src\13_start_third.blood`、`src\15_third.md`
- `start-top-grip-sword\README.md`、`src\23_start_top.blood`
- `kit-hero-grip\README.md`、`src\01_hero_grip_draw_excerpt.blood`
- `mechanics-combo-guard-pursuit\README.md` 与 `01_combo`、`04_encounter`、`10_window`、`13_airmoves`、`14_chain`
- `mechanics-health-stamina\README.md`、`src\02_stamina.blood`

Veloren：

- `INDEX.md`、`GAPS.md`
- `animation\README.md` 与 `src`
- `character-states\README.md` 与 `idle`、`roll`、`utils`、`leap_melee`
- `combat-melee\README.md` 与 `basic_melee`、`combo_melee2`、`riposte_melee`
- `combat-block-parry\README.md` 与 `basic_block`
- `rpg-combo\README.md` 与 `combo.rs`
- `controller-physics\README.md` 与 `controller.rs`、`controller` 组件
- `ai-agents\README.md` 与 `lib.rs`、`attack.rs`、`action_nodes.rs`
- `combat-ranged-magic\README.md` 与 `leap_shockwave.rs`

OpenMW：

- `INDEX.md`、`GAPS.md`
- `mwanimation\README.md` 与 `character.hpp`、`npcanimation.hpp`
- `mwmechanics-combat\README.md` 与 `combat.cpp`、`aicombat.hpp/.cpp`
- `mwmechanics-ai-actors\README.md` 与 `aisequence.hpp`、`character.hpp`
- `mwphysics\README.md` 与 `actor.hpp`

我们的切片：`view/walk/theword_walk.blood`、`view/walk/README.md`。

旧缺口页有过时句子，例如仍写切片没有跳跃、没有背包、没有格挡。本报告以当天 `theword_walk.blood` 为准。
