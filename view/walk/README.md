# theword_walk

黑暗奇幻 · 类魂 · 废土末日（高科技文明在末日之后）上的第三人称 ARPG 切片；HUD 标题写「黑暗奇幻 · 废土末日 · 类魂」。默认用手把玩。键盘鼠标是后备。玩家操作一个新角色，不是八个模拟居民。走到地点只改 HUD「你在：…」，不写运行目录，不调用 `move_agent`。观察者和本地 LLM 推演一起搁置，不再推进。

步行程序加载城市场景 `world_wasteland_city`。出生点以场景里的 `spawn who=player` 为准，当前是灰港 `(0, 92)`。开局 HUD 写「你在：灰港」。中央车站 HUD 钉在 `(0, -156)`，广场可走到车站跟前。第三人称镜头跟角色。前方 5 m 内有墙时，`keep_shot` 会把镜头转到更空的一侧，保持大约 6.6 m，让角色仍可读。贴得太近或镜头被挡住时，才会抬高并收回。

玩家外观是 Rocketbox male adult 02，身高 1.82 m，右手挂 `HeavySword-grip.glb`。这份握持网格柄心在原点，`+Y` 沿刃，全长 2.10 m，薄轴是 Z。武器和盾经 `load_blade` 读入后先 `gltf.turn`，和关卡模型一样，把 glTF 的 `+Z` 转到 Bones 的 `-Z`。`Hero.draw` 之后乘 `Hero.grip`，原点不动；背后看见的是刃口，所以只绕物件 `+Y` 转 90 度露出剑面。握持文件不在时才退回旧的 `HeavySword.glb`，并用柄心 `(-0.082, -1.990, 0.008)`。敌人右手挂 `Axe-grip.glb`，同样 `Hero.grip` 再绕 `+Y` 转面。格挡时左手挂 `KiteShield.glb`：先把转身後的背面握点 `(0, 0.020, 0.015)` 移到原点，再交给 `left_grip`。锁定会找最近的活敌人。三处都能锁定并打倒。

## 绑定控制约定

这是步行操作的约束。代码和验收都按这几条核对。

1. 手柄优先。键盘鼠标是后备。
2. 移动相对当前看见的镜头，不相对角色朝向，也不单独用 `rig.heading()`。
3. 左杆上推或键盘 W，永远走向镜头前方，也就是离开眼前镜头、远离眼睛。
4. 左杆半推是走，速度 3.3 m/s。推满左杆边缘或按住 L3 / Shift 是跑，速度 6.3 m/s。跑消耗耐力。
5. 右杆绕角色转镜头。右推镜头向右转，上推不反向。
6. LB 或 Q 锁定最近的活敌人。再按一次解除。
7. A 或 Space 翻滚。B 或 C 后撤。
8. X / RT / J 轻击。Y / K 重击。轻击走 `kit.SLASH`。重击走更慢、幅度更大的 `HEAVY_SWING` 配方。每次挥砍按 `acting()` 分成 buildup / strike / recover，日志写 `walk: swing light buildup` 这类行。出手帧仍结算伤害。轻击收招结束后短时间内再轻击，进入第二段连击。
9. 非篝火时 LT / 手柄 L2 或键盘 Ctrl 举剑格挡。按下后有一段弹反窗：窗内正面来击可普通弹反或完美弹反。完美弹反让敌人短硬直，并开一小段反击窗，窗内轻击算反击。早按、不按或窗外仍可能受伤；连按不能弹反。按住仍能普通格挡，正面来伤挡住并耗耐力。侧面来击挡不住。耐力空了格挡失败。
10. RB 或 F 喝药瓶。Back 或 E 在篝火休息。篝火旁 R3 或 1 加生命，L2 / LT 或 2 加耐力，Guide 或 3 加力量。篝火旁 LT 仍是加耐力，不举剑。
11. 十字键上或键盘 V 跳跃。只在着地、且没有翻滚、挥砍、硬直时起跳。Bones 默认跳高约 1.1 m，能过低路缘或台阶，上不了公寓或厂房屋顶。A 和 Space 仍是翻滚。落地有落地反馈（`walk: land ...`），整跳这种大落地给 0.12 s 短硬直（`walk: land heavy ...`），小落地不给。在空中按轻击（J / `PAD_X` / RT）是跳砍：耐力只扣一次，出手帧仍在空中，落地后 0.26 s 内不能再砍。详见「落地反馈、大落地短硬直与跳砍（阶段 5）」。
12. 十字键右或键盘 5 装备。十字键左或键盘 4 卸下。开局右手已装备 Heavy Sword，左手空着，Kite Shield 在背包里。装备先补右手剑，再装左手盾。卸下先收右手剑，再收左手盾。右手空手时挥砍不造成持剑伤害。左手无盾时格挡不挂盾。
13. 不反转左右或上下轴。
14. 贴墙时镜头可以暂时让开。离开墙或不再拥挤后，必须把镜头交还跟随距离，不能停在拉近的位置。

验收：出生后按 W，角色应离开镜头、灰港出生时 z 减小。同样时间内跑的位移要大于走。贴墙后再走开，镜头距离要回到大约 5.8 m 一带。

魂类 RPG 第一圈：生命、耐力、架势、魂、药瓶、灰港篝火。翻滚和攻击耗耐力。翻滚和挥砍分起步、出手、收招。轻击、重击各自登记动作。收招期间不能立刻再滚或再砍。挥砍期间停步。轻击收招后再轻击打出 combo=2，第二段伤害高于第一段。耐力回复从慢到快，跑、砍、格挡时不回。非篝火按下 LT 或 Ctrl 先开弹反窗，按住仍可普通格挡。正面来伤挡住并扣耐力。完美弹反写 `walk: parry perfect`，普通弹反写 `walk: parry good`。被打中会短硬直并打断当前挥砍；架势是可见数值，连续挨打扣架势，架势空了进入较长硬直。低耐力时重击更耗耐力。锁定后攻击中仍面向目标。人形敌人靠近后会追、会砍，砍完有收招。狼人按招式表出 slash / heavy，半血后进入第二阶段。打倒敌人得 40 魂。倒下后魂掉在原地，走回去捡；再死一次未捡的魂会丢。篝火休息回满生命、耐力、架势、药瓶，并让敌人复位。篝火旁 R3 或键盘 1 加生命上限，LT 或键盘 2 加耐力上限，Guide 或键盘 3 加力量。力量提高轻击和重击伤害。第一次升级要 60 魂。玩家有一个小背包：格子里放药瓶、魂和未装备的 Heavy Sword / Kite Shield。喝药从背包扣一瓶并回血。篝火休息把背包里的药瓶补满。背包变化写 `walk: bag ...`。装备栏与背包分开：右手武器槽、左手盾槽。开局右手 Heavy Sword，左手无盾。HUD 另写一行 `装备 右手 … 左手 …`。装备变化写 `walk: loadout right=... left=...`。

街上会加载 `creatures/` 里的狗、渡鸦、猫、鼠。狼人、森林怪和巨鼠作为额外敌对单位。巨鼠按成人世界尺寸缩小后显示 GLB。灰港西南的狼人是最小 Boss：招式表有普通砍 `slash` 和慢重击 `heavy`，每招按 windup / strike / recover 推进，出手帧才结算。重击前摇和收招都长过普通砍。生命降到一半或以下进入第二阶段，日志写一次 `walk: boss phase 2`，之后换招更勤、前摇更短。人形敌人仍走旧轻击。弹反窗跟当前这一招自己的出手时刻。

地下迷宫入口在诊所东侧 `(28, 56)`，靠近旧地下诊所钉，不挡灰港出生点 `(0, 92)`，也不挡主路。从灰港沿街走到诊所东侧，走进地面洞口的台阶就能下去。地下是 Bones `dungeon` 生成的下水道风格迷宫，至少六间房，有走廊和分叉。人下到地下后日志 `y` 会低于 0。HUD 地名钉没有挪。

地下诊所（模组 D · 阶段 3）：地下进入 2.4 m 内会提示「按 G 打开箱子」，键盘按 `G` 或手柄十字键下就开箱，HUD 另起一行写「迷宫箱子 N / 4」。迷宫配方里的 4 只箱子按序给出 60 魂、1 瓶药、80 魂、备用 Heavy Sword；背包满时折成魂。抽到的箱子写 `walk: chest open i=… reward=… souls=…->… flasks=…->… opened=…/4`。地下还有 2 个迷宫敌人（索引 6、7，配方里的 `rocketbox-military-male-02` / `rocketbox-military-female-01`），套路跟街上的人形敌人一样：能锁定（`walk: lock on maze foe …`）、能打倒（`walk: foe 6 down souls=40`、`walk: foe 7 down souls=80`）。地面与地下共用 x、z，所以锁定、追击、挥砍、挨打都先看高度差：y 差超过 2.5 m 就当作另一层，互不干扰。篝火是同一套交互物件：走近写「按 G 在篝火休息」，按 `G` 或 `E`/`Back` 休息；休息回满状态、补药瓶，并把迷宫敌人与箱子复位（`walk: maze foe N back …`、`walk: maze reset foes=2 chests=4 reopened=…`，第一次休息后 `reopened` 会报出被关回去的箱子数）。地下时 HUD 地名固定写「你在：地下诊所」，出洞后随地面上近的钉恢复（如 `walk: 你在：灰港`）。

## 室内玩法（模组 E6 · 阶段 4）

城市场景 `world_wasteland_city.scene` 末尾有 5 个 `indoor_*` 实体（全部 `tags=ghost`，只读坐标，步行不搬动它们）。关卡与地下迷宫立起来之后（`frame()` 里 `g.bury_maze()` 之后、`g.apply_save()` 之前），步行用 `kit.Level.find` 逐个读出坐标，塞进和地下箱子同一套 `g.interactables`（`Game.add_indoor_spots`，每个世界构建只做一次，`build_maze_spots` 清表后 `indoor_on` 复位会再读一遍）：

| 实体 | 坐标 | 建筑 | `action` / `label` | 日志里的名字 |
| --- | --- | --- | --- | --- |
| `indoor_haven_fire` | −16.2, 0.09, 86.2 | `haven_inn_e1` 灰港旅馆 taproom | `indoor_bonfire` / `在室内篝火休息` | `haven` |
| `indoor_haven_pickup` | −19.6, 0.12, 81.6 | `haven_inn_e1` 灰港旅馆 taproom | `pickup_flask` / `拾取药瓶` | `i=0` |
| `indoor_station_fire` | 22.1, 0.45, −158.3 | `station_inn` 中站旅馆 | `indoor_bonfire` / `在中站旅馆篝火休息` | `station` |
| `indoor_road48_fire` | 37.0, 0.05, 62.1 | `road48_inn_n` 48 号路旅馆 | `indoor_bonfire` / `在 48 号路旅馆篝火休息` | `road48` |
| `indoor_smith_fire` | 18.4, 0.05, 102.6 | `haven_smith_e2` 铁匠铺 forge | `indoor_bonfire` / `在铁匠铺炉火旁休息` | `smith` |

交互键照旧是 `G` / 十字键下，靠近 2.3 m（`INDOOR_REACH`）时 HUD 出「按 G …」提示（沿用 `spot_label`），进出范围各写一行 `walk: interact nearby=<索引|none> label=… action=…`。

- 每个 `indoor_*` 读到就写 `walk: indoor spot name=… action=… slot=… label=… at x=… y=… z=… radius=…`；缺了写 `walk: indoor spot missing name=…`；收尾一行 `walk: indoor spots total=… fires=4 pickups=1 …`。
- **室内篝火**（`indoor_bonfire`，可反复用，不置 `opened`）：按 `G` 写 `walk: interact use=<索引> action=indoor_bonfire label=… slot=<0..3> spot=<名字>`，然后走 `rest_now("indoor")`（回满生命 / 耐力 / 架势、补满药瓶、敌人与迷宫复位、写存档），随后写 `walk: indoor rest spot=<名字> hp=…/… stam=…/… poise=… flasks=… label=…`。`rest_now` 自己那几行照旧：`walk: rested at bonfire by=indoor …`、`walk: bag rest …`、`walk: save ok slot=walk version=1 why=indoor …`。
- **室内篝火不挪重生点**：`fire_x / fire_z` 仍是 `(0, 88)` 的灰港街边篝火，所以死亡重生位置与 `at_fire()`（篝火旁加生命/耐力/力量、`E` 休息）都不变；室内只提供休息，不提供升级。原来的 `(0, 88)` 篝火交互物（`action="bonfire"`，半径 4.2）未改动。
- **室内拾取点**（`pickup_flask`）：按 `G` 写 `walk: interact use=<索引> action=pickup_flask label=拾取药瓶`，用 `kit.Level.take(英雄脚下, 3.0)` 取走场景里的 `pickup what=flask worth=1`（取走即消失，日志 `walk: pickup took what=flask worth=1 at x=… y=… z=…`），药瓶进背包：`walk: pickup flask i=0 got=1 left=<场景里剩余 pickup 数> souls=…->… flasks=…->… opened=true`，再写 `walk: bag pickup …`。药瓶叠满（3 瓶）时折成 40 魂，和箱子一个规则。取走后 `opened=true`，提示消失（`walk: interact nearby=none`）；每轮重开（`restart()` → `Level.reset()`）会把场景 pickup 放回来，`reopen_pickups()` 同时把它重新可拾取。
- 室内点位在 `interactables` 里排在篝火（索引 0）与地下箱子（1..4）之后，所以箱子的 `slot`、`chest_bits`、`apply_save` 判定不受影响；室内点位用 `action` 区分，`reset_maze` 只复位 `chest`，`slot` 只对箱子有意义。
- 验收脚本与日志在引擎 `build\` 下：`theword_walk_stage4.script`（走到 `haven_inn_e1` taproom 室内篝火按 `G` 休息，最后把镜头摆到篝火一侧）→ `theword_walk_stage4.log` / `theword_walk_stage4.png`；`theword_walk_stage4_pickup.script`（先 `F` 喝一瓶，再从北侧绕到 `indoor_haven_pickup` 按 `G` 拾取）；`theword_walk_stage4_smith.script`（灰港出生点直奔铁匠铺 forge，`indoor_smith_fire` 休息，`walk: indoor rest spot=smith`）。


## 落地反馈、大落地短硬直与跳砍（阶段 5）

### 落地（`Game.step` 里 `g.hero.step` 之后）

`phys.Character.landed` 只在落地那一 tick 非 0，值是落地速度（m/s）。这一块每 tick 最多写一行 `walk: land ...`。

| 条件 | 做什么 | 日志 |
| --- | --- | --- |
| `landed > LAND_SEEN_SPEED`（0.2） | 记一次落地 | `walk: land peak=<跳跃峰值> drop=<峰值−落地 y> landed=<落地速度> y=<落地 y>` |
| `landed > LAND_HIT_SPEED`（3.0） | `g.k.hit("land", g.hero.landing())`：引擎内置 land 命中，脚边尘土、声音、镜头推、手柄震 | 同上（`Kit.hit` 不写日志） |
| `drop >= LAND_HEAVY_DROP`（0.9）或 `landed >= LAND_HEAVY_SPEED`（5.0） | 大落地：`g.recover = g.recover.max(LAND_RECOVER)`（0.12 s） | `walk: land heavy drop=.. landed=.. recover=0.12` |
| 正处在跳砍中（`g.air_swing`） | 落地收招：`g.recover = g.recover.max(LIGHT_RECOVER)`（0.26 s），出手帧已过时再补 `walk: swing light recover` | `walk: jump attack land recover=0.26` |

要点：

- 硬直走 `g.recover`，**不用 `g.stun`**。`ready_act()` 与 `recovering` 已经读 `recover`，所以 0.12 s 内只挡翻滚与挥砍，人还能走、能转身，不会像 `stun` 那样完全不能动。
- 普通小落地下不硬直：从 0.3 m 路缘走下来 `landed≈2.7`、不算跳跃时 `drop` 为 0，不写 `land heavy`，也不加 `recover`。
- 一整个默认跳（跳高 1.1 m）峰值 1.0967、落地 y 0.0352，`drop≈1.06`、`landed≈4.51`，所以每次整跳都算大落地，写 `walk: land heavy ... recover=0.12`。
- 落地后把 `jump_peak` / `jump_from` 归到落地 y，下一次非跳跃落地 `drop` 算 0，只看 `landed`。
- 原有 `walk: jump land peak=.. from=.. y=..` 与 `walk: jump / jump air` 一行未改，新增行都是加法。

### 跳砍（`Game.step` 攻击输入处）

- 条件：`g.jumping && !g.hero.body.grounded`（空中）且按轻击（J / 鼠标左键 / `PAD_X` / RT），再要 `ready_act()`、翻滚与后撤冷却已过、`spend_stam(STAM_LIGHT)` 成功。耐力只扣一次（14.0）。地面轻击的条件与分支没改，只是被 `else if` 落到后面。
- 动作：`g.hero.act("light")`、`g.light_armed = true`、`g.swing_phase = 1`、`g.combo = 1`、`g.last_swing_heavy = false`，新字段 `g.air_swing = true`（`restart()` 里复位）。日志 `walk: jump attack y=.. from=.. cost=14.0` + `walk: swing light buildup`。
- 出手帧沿用原逻辑：`acting() >= LIGHT_LANDS`（0.22 s）写 `walk: swing light strike` 并 `try_hit(g.light_dmg(), "light")`；命中写 `walk: hit foe N hp=.. dmg=1 combo=1 kind=light`，打空写 `walk: light missed`。整跳的空中时间约 53 tick（0.88 s），起跳后 12 tick 按 J，出手帧仍在空中（约 y=1.09 处）。
- 落地收招：落脚那一 tick `g.air_swing` 还开着就给 `LIGHT_RECOVER`（0.26 s），写 `walk: jump attack land recover=0.26`。落地 0.26 s 内再按轻击不会出第二刀；之后恢复成普通地面轻击（`walk: light swing combo=1`）。

### 握持终轮（阶段 5 复核，未改代码）

- 重新量的 `view/assets/souls-cast/HeavySword-grip.glb`：`bones assets info` 报 0.3566 × 2.1000 × 0.0924 m（X 护手宽、Y 沿刃全长、Z 薄轴）；GLB 的 `POSITION` 包围盒是 X −0.1775..+0.1791、Y −0.1469..+1.9531、Z −0.0469..+0.0455，节点没有位移，所以原点确实在柄上（距柄尾 0.147 m），刃从原点沿 +Y 出 1.953 m。`seated_pose()` 只做 `Hero.grip(alpha)` 再绕物件 +Y 转 90°（`BLADE_FACE`），不需要再补平移或缩放，`HEAVY_GRIP_*` 只给旧 `HeavySword.glb` 用。
- 新拍两张：`theword_walk_stage5_grip_side.png`（鼠标绕镜头 −650 ≈ 1.625 rad 到玩家右侧，侧视）与 `theword_walk_stage5_grip_back.png`（默认跟随镜头的背视）。侧视里护手卡在手边、剑面整片朝镜头、刃朝前；背视剑从右手侧伸出。**结论：握持不需要再改，这一轮停手**（GOLDEN_RULES §12.8：同一问题两轮没有新证据就停）。

### 阶段 5 证据（引擎 `build\` 下）

| 文件 | 跑的是什么 | 关键行 |
| --- | --- | --- |
| `theword_walk_stage5.script` / `.log` / `.png` | 主脚本 700 帧：整跳落地 → 空中跳砍 → 落地收招挡住第二刀 → 地面轻击 → 再跳砍（末帧在空中出手） | `walk: jump land ..`、`walk: land peak=.. drop=1.06 landed=4.51 ..`、`walk: land heavy .. recover=0.12`、`walk: jump attack y=.. cost=14.0`、`walk: swing light buildup/strike/recover`、`walk: jump attack land recover=0.26` |
| `theword_walk_stage5_land.script` / `.log` / `.png` | 481 帧，停在落地那一 tick | `walk: land peak=1.0966638 drop=1.0614638 landed=4.5103583`、脚边有 `land` 命中尘土 |
| `theword_walk_stage5_jump_attack.script` / `.log` / `.png` | 533 帧，停在空中出手帧 | `walk: jump attack`、`walk: swing light strike`（人离地、剑甩出、护手可见） |
| `theword_walk_stage5_foehit.script` / `.log` / `.png` | 锁定 `foe 3` 后追近跳砍 | `walk: lock on 3`、`walk: jump attack`、`walk: swing light strike`、`walk: hit foe 3 hp=5 dmg=1 combo=1 kind=light` |
| `theword_walk_stage5_grip_side` / `_grip_back` | 握持侧视 / 背视 | — |
| `theword_walk_stage5_regress_stage1.log` / `_stage3.log` | 用 `theword_walk_stage1_regress.script`（900 帧）与 `theword_walk_stage3.script`（6400 帧）回归，各用新的 `BONES_SAVE` | 与阶段 4 基线逐行计数一致：`walk: roll start` 1/1、`walk: light swing combo=1` 1/6、`walk: heavy swing cost=24.0` 1/1、`walk: jump land` 1/2、`walk: maze foe 0 at` 1/1、`walk: lock on maze foe 6` 0/1、`walk: chest open` 0/2、`walk: maze reset` 1/6、`walk: rested at bonfire` 0/5，`mistake:`/`walk: missing` 0 |

## 同步与编译

源码在本目录。场景与资产真源是 `C:\World\theword-git\view\assets\`。编之前同步到 Bones 检出：

```powershell
$src = 'C:\World\theword-git\view\assets'
$game = 'C:\World\bones-games-engine\games\theword_walk'
New-Item -ItemType Directory -Force -Path "$game\assets" | Out-Null
Copy-Item C:\World\theword-git\view\walk\*.blood $game -Force
Copy-Item "$src\world_wasteland_city.scene" "$game\assets\" -Force
foreach ($d in 'city','souls-cast','kenney\wasteland','wasteland','fonts','creatures','sounds') {
  if (Test-Path "$src\$d") { robocopy "$src\$d" "$game\assets\$d" /E /R:1 /W:1 /NFL /NDL /NP }
}
```

目录同步用 `robocopy /E` 合并内容。不要用 `Copy-Item <目录> <已存在的同名目录> -Recurse -Force`：Windows PowerShell 5.1 会把源目录再套一层，复制成 `assets\city\city`、`assets\souls-cast\souls-cast` 这类同名嵌套副本（2027-01-01 从引擎副本清出约 1.15 GB）。robocopy 退出码 0–7 都算成功（1=复制了文件，2=目标有多余文件，3=两者都有），只有 ≥8 才是错误。

若 `creatures/MANIFEST.md` 或约定 GLB 已同步，步行会加载几只环境动物和至少一只敌对怪物。文件不在时只写日志，继续开局，不放占位方块。

在 Bones 检出目录编译 Windows 程序。`SDL3.dll` 放在 exe 旁边。

```powershell
cd C:\World\bones-games-engine
blood check theword_walk.main
blood build theword_walk.main --release -o build\theword_walk.exe
```

开窗：

```powershell
cd C:\World\bones-games-engine
.\build\theword_walk.exe
```

无窗截图：

```powershell
$env:BONES_HEADLESS = "1"
$env:BONES_FRAMES = "50"
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_walk_adult_spawn.png"
.\build\theword_walk.exe
```

## 手柄（默认）

| 操作 | Bones 名 |
| --- | --- |
| 行走 | 左摇杆，按眼前镜头方向走；半推是走 |
| 镜头 | 右摇杆；跑动时镜头稍稍后拉，离开墙后回到跟随距离 |
| 奔跑 | 左摇杆推满，或按住 `PAD_L3`，耗耐力 |
| 翻滚 | `PAD_A` |
| 后撤 | `PAD_B` |
| 轻击 | `PAD_X` 或 `PAD_R2`；收招后再轻击进入连段第二段 |
| 重击 | `PAD_Y` |
| 格挡 | 非篝火按住 `PAD_L2` / LT；篝火旁 LT 仍加耐力 |
| 锁定 | `PAD_LB` |
| 药瓶 | `PAD_RB` |
| 篝火休息 | `PAD_BACK` |
| 篝火加生命 | `PAD_R3` |
| 篝火加耐力 | `PAD_L2` / LT |
| 篝火加力量 | Guide |
| 跳跃 | 十字键上；键盘 `V` |
| 卸下 | 十字键左；键盘 `4` |
| 装备 | 十字键右；键盘 `5` |
| 交互（开箱 / 篝火 / 室内篝火 / 室内拾取） | 十字键下；键盘 `G` |
| 暂停菜单 | `PAD_START` 或键盘 `Esc`；每帧 `k.pads_page()` |
| 死亡结算确认 | `PAD_A`；键盘 `Enter`（`Space` 同样算确认） |

键盘后备：WASD 行走，鼠标镜头，Shift 奔跑，Space 翻滚，C 后撤，J 或鼠标左键轻击，K 重击，Ctrl 格挡，Q 锁定，F 药瓶，E 休息，V 跳跃，4 卸下，5 装备，G 交互，1 加生命，2 加耐力，3 加力量，Enter 死亡结算确认。

`confirm` 动作绑键盘 `app.KEY_ENTER` 与 `kit.PAD_A`。死亡时翻滚键不做事，所以 `Space` / `PAD_A` 同时充当确认。

无窗运行默认不读实体手柄。要在无窗日志里看到手柄，加 `BONES_PADS=1`。开窗游玩会直接读手柄。

Bones 会先按手柄 Feel 做圆死区（默认 inner 0.15）。步行日志再忽略小于 0.08 的摇杆漂移。左杆、右杆推动时各写一行；A/B/X/Y/LB/RB/Back/L3/RT/Start/十字上 按下时各写一行，例如 `walk: pad left stick`、`walk: pad A dodge`、`walk: pad Up jump`。起跳离地时写 `walk: jump y=...`。HUD 先写手柄名和左右杆读数。手感以开窗实按为准。

轻击可打倒当前锁定或最近的敌人。敌人能打玩家。敌人倒下后保持倒下，直到重开。

## 外壳：标题、暂停、设置（阶段 6.1）

外壳全部走引擎 `kit` 自带的页面，不自造框架：

- `KitDesc` 多了 `more: ["退出"]` 与 `more_paused: ["退出游戏"]`。`k.picked == .Some(0)` 与 `k.picked_paused == .Some(0)` 就是这两项被选，代码写 `walk: title item more=0 action=quit` / `walk: pause item more=0 action=quit`，先存设置再 `k.app.quit = true`。标题上按 `Esc` 也能退出（`KitDesc.back_leaves` 默认开）。
- **标题屏**：`开始`（Play，新游戏）；磁盘上有 `walk` 存档时 `k.saved = true`，标题改出 `继续`（保持当前状态）与 `重开`（新游戏）；另有 `退出` 与 `设置`。引擎自带的键位表会列出全部 `k.bind`。
- **暂停菜单**：`PAD_START` / `Esc`（`Pause.Stops`，暂停时 tick 停）。菜单项是引擎给的「继续 / 重开 / 设置 / 退出（回标题）」加本游戏的「退出游戏」。每帧仍调 `k.pads_page()`。
- **设置页**：引擎的 `u.settings_screen`（音量 / 键位重绑 / 画质）。键位存档由引擎自己写 store 的 `settings` 键。
- 每次 `menu` 变化写一行日志：开机 `walk: menu boot=title|play|settings|pause|over title=play|continue+restart more=退出 paused_more=退出游戏`，之后 `walk: menu title -> play`、`walk: menu settings -> title` 这类行。
- 无窗 / 工具运行照旧直接进游戏（引擎 `plain` 模式 `k.menu = .Play`）。要截标题、暂停或设置页，用引擎环境变量 `KIT_MENU=title|pause|settings`。

## 死亡结算、掉魂规则与篝火重生（阶段 6.1）

`hp` 到 0 不再 1.6 秒自动重开：

1. `Game.foe_strike_player` 掉魂：`walk: player down drop=N x=.. z=.. hp=0 at 灰港`，`g.drop_on / drop_souls / drop_x / drop_z` 记在原地，包里魂扣到 0。
2. `walk: death settle title=你已倒下 drop=N souls=.. rank=.. place=.. drop_x=.. drop_z=.. hint=按确认在最后篝火重生`。画面上是 `u.dialog("death")`：大标题「你已倒下」、倒下的地点与掉落的魂数、等级 / 药瓶 / 背包魂、掉落坐标与「重生后走回去捡回，再倒下就没了」、以及「按 Enter 在最后点燃的篝火重生」。
3. 结算页前 0.45 s（`DEATH_READ`）不收输入，免得致死那一击顺手确认。之后 `pressed("confirm")` 或 `pressed("dodge")`（即 `Enter`、`Space`、`PAD_A`）才重生：`walk: death confirm wait=.. by=confirm`。
4. `Game.respawn`：`g.rested = true` → `g.restart()`（`spawn_hero` 用 `fire_x, fire_z + 3`，初始灰港篝火 `(0, 88)` 的后面 3 m，即 `(0, 91)`；敌人、生物、迷宫敌人与箱子复位；生命、耐力、架势回满，药瓶补满）→
   `walk: respawn at bonfire x=.. y=.. z=.. fire=.. .. place=.. rank=.. vigor=.. endurance=.. strength=.. hp=../.. stam=.. souls=.. flasks=.. drop_on=.. drop_souls=.. drop_x=.. drop_z=..`，`walk: bag respawn ...`，再写一次存档 `walk: save ok ... why=respawn`。
5. 捡魂：复活后走回掉魂处（`DROP_REACH = 2.6 m`）→ `walk: recovered souls N now=M`。**再死一次没捡回来**：`walk: lost unrecovered souls N at x=.. z=.. by=foeI`，旧的那堆作废，新掉落按当时的魂重算。

## 存档与读档（阶段 6.3）

存档只走引擎 `logic.save` / `logic.load`（写引擎自己的存档目录：`BONES_SAVE` 环境变量，否则 `SDL_GetPrefPath("bones", "废土行者")`），代码里没有 `C:\World` 之类的绝对路径。

| slot | 结构 | 版本 | 什么时候写 |
| --- | --- | --- | --- |
| `walk` | `@derive(logic.State) struct WalkSave` | `SAVE_VERSION = 1` | 篝火休息（`rest_now`，`why=rest` / `why=interact`）、死亡重生（`why=respawn`）、新开局（`why=new game`） |
| `walk_settings` | `@derive(logic.State) struct ShellSettings` | `SETTINGS_VERSION = 1` | 离开设置页（`why=leave settings`）与退出游戏（`why=quit`） |

`WalkSave` 字段：`rank / vigor / endurance / strength / hp / stamina / poise / souls / bag_flask / bag_sword / bag_shield / right_hand / left_hand / fire_x / fire_z / rested / at_x / at_z / place / chest_opened / chest_bits / maze_foes / maze_foe_bits / maze_chests / maze_locks / drop_on / drop_souls / drop_x / drop_z`。迷宫那组是按位记的：`chest_bits` 每位是一个箱子的 `slot`，`maze_foe_bits` 每位是 `maze_foes` 里一个已倒的敌人；`maze_locks` 记打开的门（当前下水道配方 `locks: 0`，所以总是 0，字段先留着）。

`ShellSettings` 字段：`master / music / effects / voices / quality`。键位不在这里，由引擎自己存。

日志：

- 写：`walk: save ok slot=walk version=1 why=rest rank=.. vigor=.. endurance=.. strength=.. hp=.. stam=.. souls=.. flasks=.. bag_sword=.. bag_shield=.. right=.. left=.. rested=.. fire=.. at x=.. z=.. place=.. chest_opened=N/M chest_bits=.. maze_foes=.. maze_foe_bits=.. drop_on=.. drop_souls=..`；失败写 `walk: save failed ... error=...`。
- 设置写：`walk: settings saved why=leave settings slot=walk_settings version=1 master=.. music=.. effects=.. voices=.. quality=..`。
- 开机读：`walk: load ok slot=walk version=1 away=.. rank=.. souls=.. flasks=.. bag_sword=.. bag_shield=.. right=.. left=.. rested=.. fire=.. at x=.. z=.. place=.. chest_opened=N/M chest_bits=.. maze_foes=.. maze_foes_down=.. drop_on=.. drop_souls=..`；没有存档写 `walk: load none slot=walk reason=there is no save 'walk'`。设置同样：`walk: settings loaded version=.. ...` / `walk: settings none ...`。
- 存档版本低于 `SAVE_VERSION` 时写 `walk: load migrate from=X to=1 old fields kept as they are`（迁移挂点；现在只有版本 1，所以只记录不改数据）。新增字段在旧存档里取默认值（`@derive(logic.State)` 按字段名读）。
- 真正套用到游戏：等关卡与地下迷宫立起来之后、第一帧 tick 之前，`walk: load applied version=.. rank=.. souls=.. flasks=.. ... chest_opened=N/M chest_bits=.. maze_foes_down=N/M drop_on=.. drop_souls=.. at x=.. y=.. z=.. place=..`，随后 `walk: bag load ...`、`walk: loadout load right=.. left=..`。读到的状态整份盖在干净世界之上（先 `restart()`，再按存档还原属性、背包、装备、魂、篝火、掉落魂、迷宫箱子与敌人、位置）。
- 有存档时标题出「继续」，`k.saved = true` 让 `Continue` 保持已装好的状态（`ticks` 不走 1）；`重开` 走新游戏（`walk: new game ...`）。

无窗存档注意：`walk` 槽在篝火休息、重生和新开局时都会写，所以在同一个存档目录里重复跑同一条脚本会变成「继续上次的存档」。做回归请每次换一个新的 `BONES_SAVE` 目录，或者先清掉它（`walk-a.sav` / `walk-b.sav`）。

## 音频接线（阶段 6.2）

真源是 `view/assets/sounds/` 里的 11 个 `.sfx` 配方（只读，步行不改它们）。**不新增下载**。同步脚本 `sync-to-engine.ps1` 把 `sounds` 也 robocopy 到 `games/theword_walk/assets/sounds/`，步行用 `load_text(k, "sounds/<名字>.sfx")` 读文本、`mixer.Recipe.parse` 解析、`k.add_sound(名字, r)` 注册。

### 启动时注册（`init`，`teach_sfx`）

11 个名字与配方一一对应，绝不覆盖原有的 `step` / `jump` / `roll` / `swing` / `hurt` 五个 `k.sound(...)` 描述钩子：

| 名字 | 文件 |
| --- | --- |
| `player_death` | `sounds/player_death.sfx` |
| `ui_success` | `sounds/ui_success.sfx` |
| `ui_tick` | `sounds/ui_tick.sfx` |
| `door_creak` | `sounds/door_creak.sfx` |
| `church_bell` | `sounds/church_bell.sfx` |
| `campfire_loop` | `sounds/campfire_loop.sfx` |
| `desert_wind_loop` | `sounds/desert_wind_loop.sfx` |
| `howling_wind_loop` | `sounds/howling_wind_loop.sfx` |
| `factory_loop` | `sounds/factory_loop.sfx` |
| `electric_hum_loop` | `sounds/electric_hum_loop.sfx` |
| `tavern_loop` | `sounds/tavern_loop.sfx` |

每个写一行 `walk: sfx taught name=<名字> file=sounds/<文件>.sfx`，收尾 `walk: sfx taught total=11 of 11 from sounds/*.sfx`。文件缺失写 `walk: sfx absent name=… file=…`、解析失败写 `walk: sfx bad name=… file=… why=…`，都不挡开局。`Game.sfx_n` 记教了几个。

### 第一批：事件短音（`Game.sfx(name, event, gain, pitch)`）

`k.find_sound(name)` 取 `mixer.Sound` → `k.mix.play(s, mixer.Play { bus: mixer.EFFECTS, gain, pitch, most: 3, within: 0.5 })`：`most`/`within` 防连发叠音。每次触发写一行 `walk: sfx name=<名字> event=<事件> gain=.. pitch=.. playing=<true|false>`；没教过写 `walk: sfx name=… event=… missing=true`。

| 声音 | 触发（代码处） | 日志 `event=` |
| --- | --- | --- |
| `player_death` | `Game.show_death()`（hp 到 0 的死亡结算，一局一次） | `death` |
| `ui_success` | `bag_tell("level")` 三个分支（力量/生命/耐力升级） | `level` |
| `ui_success` | `Game.open_chest()` 开箱成功 | `chest` |
| `ui_success` | `Game.take_pickup()` 拾取药瓶成功 | `pickup` |
| `ui_tick` | `shell_menu()` 菜单切换（标题/暂停/设置/死亡页） | `menu` |
| `ui_tick` | 交互提示出现（`spot != spot_i` 且 `spot >= 0`） | `prompt` |
| `ui_tick` | `Game.use_spot()` 按下交互键使用任何点位 | `use` |
| `door_creak` | `amb_switch()`：跨进 `haven`/`station`/`road48` 旅馆或 `smith` 铁匠铺的室内脚印 | `enter house=<区>` |
| `door_creak` | 同上，离开室内回到街面 | `leave house zone=<区>` |
| `church_bell` | `step_bell()`：靠近 `clinic_chapel` (20, 74) 或教堂地标 (36, −80) 12 m 内，每轮只响一次 | `chapel` / `church` |

教堂钟另写 `walk: bell ring at x=.. z=.. spot=clinic_chapel|church_landmark`。`restart()` 会复位 `bell_rung`。

### 第二批：区域环境循环（两条通道，`Game.step_amb(feet)` 每 tick）

`Game` 新增两个 `Option<mixer.Voice>` 字段：`amb_area`（区域）与 `amb_fire`（火堆）。`mixer.Voice` 是 `(slot, gen)` 纯值，`agent.rewind` 的快照复制安全。`restart()` 里 `amb_reset()` 停掉两条 voice 并清空区号（重生/新开局不会留下僵尸循环）。

- **防抖**：区号/最近火堆必须先连续稳定 `AMB_SETTLE = 0.35 s` 才切换（`amb_zone_now` / `amb_fire_want`），站在边界不会抖。
- **不叠音**：`amb_switch` 先 `amb_stop_area()`（`mix.stop(旧 voice, 0.35)` 淡出 + 记 `amb off`）再开新的；`amb_fire_switch` 对同一个火堆直接 return。同一区域反复触发不会新开 voice。
- **距离衰减**：带位置的循环用 `mixer.Play { bus: mixer.AMBIENCE, looped: true, gain, fade_in: 0.5, place: Option.Some(mixer.Place { pos, near, far }) }`；不带位置的（整片室外风 / 地下）`place: None`。
- 日志：`walk: amb on name=<名字> area=<区> gain=.. near=.. far=.. placed=<true|false> playing=<true|false> voices=<N> mixed=<M>`、`walk: amb off name=<名字> area=<区>`。

区域判定 `amb_zone_of(feet)`（首个命中）：

| 区 `area=` | 条件 | 循环音 | `place` / `near` / `far` / `gain` |
| --- | --- | --- | --- |
| `underground` | `feet.y < -0.4`（地下迷宫） | `electric_hum_loop` | 无位置 · 2 / 24 · 0.34 |
| `inn:haven` | `haven_inn_e1` taproom 脚印 x −21.85..−14.15, z 80.8..88.0 | `tavern_loop` | (−16.2, 86.2) · 2 / 14 · 0.42 |
| `inn:station` | `station_inn` taproom x 20.45..27.55, z −161.7..−154.86 | `tavern_loop` | (22.1, −158.3) · 2 / 14 · 0.42 |
| `inn:road48` | `road48_inn_n` taproom x 34.15..41.17, z 60.35..67.65 | `tavern_loop` | (37.0, 62.1) · 2 / 14 · 0.42 |
| `smith` | `haven_smith_e2` forge x 15..21, z 100..108 | `factory_loop` | (18.4, 102.6) · 2 / 14 · 0.32 |
| `mouth` | 地下迷宫入口 (28, 56) 16 m 内 | `electric_hum_loop` | (28, 56) · 3 / 18 · 0.42 |
| `bridge` | 封锁桥 `place_pos(7)` (−96, −168) 46 m 内 | `howling_wind_loop` | 封锁桥 · 6 / 55 · 0.5 |
| `industry` | 数据塔 `place_pos(3)` (−156, −48) 60 m 内 | `factory_loop` | 数据塔 · 6 / 60 · 0.42 |
| `outer` | `|x| > 90` 或 `z < −100`（东西外围、南缘/高处） | `howling_wind_loop` | 无位置 · 4 / 70 · 0.36 |
| `outside` | 其余室外（灰港/主路开阔区） | `desert_wind_loop` | 无位置 · 4 / 80 · 0.42 |

火堆通道 `amb_fire_pick(feet)`：五堆火（灰港街边 `street` (0, 88)、`haven`、`station`、`road48`、`smith` 四堆室内火）14 m（`FIRE_AMB_REACH`）内取最近的一堆 → `campfire_loop`，`place` 在火堆、`near 1.5` / `far 14` / `gain 0.45`；离开 14 m 或换堆写 `amb off name=campfire_loop area=fire:<名字>`。

### 第三批：战斗音（`Game.sfx_at(name, event, gain, pitch, pos)` 带位置 `near 1.5 / far 30`）

| 事件 | 声音 | pitch / gain | 日志 `event=` | 代码处 |
| --- | --- | --- | --- | --- |
| 命中敌人 | `ui_tick` | 0.62 / 0.5 | `hit` | `try_hit()`，`k.hit(...)` 之后（`at x=.. z=..` 是敌人位置） |
| 击杀敌人 | `ui_success` | 0.85 / 0.4 | `kill` | `try_hit()` 的 `foe_hp == 0` 分支 |
| 完美弹反 | `ui_success` | 1.3 / 0.5 | `parry_perfect` | `foe_strike_player()` 的 `parry perfect` |
| 普通弹反 | `ui_tick` | 1.15 / 0.45 | `parry_good` | `foe_strike_player()` 的 `parry good` |
| 格挡吸收 | `door_creak` | 1.35 / 0.35 | `block` | `foe_strike_player()` 的 `block absorb` |
| 玩家受伤 | `ui_tick`（低音） | 0.45 / 0.4 | `hurt` | `foe_strike_player()` 受伤分支，引擎 `k.hear("hurt")` 保留 |
| 玩家死亡 | `player_death` | 1.0 / 0.7 | `death` | `show_death()` |

原有 `k.hear("roll")`（2 处）、`k.hear_at("swing", …)`（3 处 + Boss/敌人 2 处）、`k.hear("jump")`、`k.hear_at("step", …)`、`k.hear("hurt")` 全部保留原样，新音都是加法。

### 无窗能证明什么

headless 下 mixer 仍运行（渲染/混音照常，只是不出声卡）：日志里的 `playing=true` 是 `k.mix.playing(voice)` 的返回值，`voices=N mixed=M` 是 `k.mix.counts()`（正在响的 voice 数、上一块真正混进去的 voice 数，**无窗下 `mixed>0` 说明引擎确实在混这段循环**）。音频是否真的能听见仍需用户开窗确认（GOLDEN_RULES §4）。

### 阶段 6.2 证据（引擎 `build\` 下，最终 exe 2027-01-02 12:27:13 重跑）

| 文件 | 跑的是什么 | 关键行 |
| --- | --- | --- |
| `theword_walk_stage62.script` / `.log` / `.png` | 主脚本 2300 帧：`stage6_levelsave` 打怪/休息/升级 → 站着被砍倒下（按 Enter 重生）→ `stage4` 走位进 `haven_inn_e1` taproom，按 `G` 在室内篝火休息 | `walk: sfx taught total=11 of 11`、`walk: sfx name=ui_success event=level .. playing=true`、`walk: sfx name=player_death event=death .. playing=true`、`walk: amb on name=desert_wind_loop area=outside … voices=2 mixed=1`、`walk: amb off name=desert_wind_loop area=outside`、`walk: sfx name=door_creak event=enter house=inn:haven`、`walk: amb on name=tavern_loop area=inn:haven …`、`walk: amb on name=campfire_loop area=fire:haven …`、`walk: indoor rest spot=haven` |
| `theword_walk_stage62_stage1.log` | `theword_walk_stage1_regress.script` 900 帧回归 | 与基线逐项一致：`roll start` 1、`light swing combo=1` 1、`heavy swing cost=24.0` 1、`jump land` 1、`maze foe 0 at` 1、`maze reset` 1；`mistake:`/`walk: missing` 0 |
| `theword_walk_stage62_stage3.log` | `theword_walk_stage3.script` 6400 帧回归 | 与基线一致：`roll start` 1、`combo=1` 6、`heavy 24.0` 1、`jump land` 2、`chest open` 2、`maze reset` 6、`rested at bonfire` 5；另有 `walk: bell ring … spot=clinic_chapel` + `walk: sfx name=church_bell event=chapel playing=true`、`walk: amb on name=electric_hum_loop area=mouth/underground` |
| `theword_walk_stage62_stage4.log` | `theword_walk_stage4.script` 1415 帧回归（进旅馆休息） | `walk: indoor rest spot=haven`、`amb off desert_wind_loop area=outside` → `amb on tavern_loop area=inn:haven` |
| `theword_walk_stage62_smith.log` / `.png` | `theword_walk_stage4_smith.script` 620 帧（铁匠铺） | `walk: sfx name=door_creak event=enter house=smith`、`walk: amb on name=factory_loop area=smith … playing=true voices=6 mixed=4`、`walk: indoor rest spot=smith` |
| `theword_walk_stage62_wind.script` / `.log` / `.png` | 主路向南跑到 z < −100（W + Shift，4500 帧） | `walk: amb off name=desert_wind_loop area=outside`、`walk: amb on name=howling_wind_loop area=outer gain=0.36 near=4.0 far=70.0 … playing=true voices=5 mixed=4` |

11 个配方在最终日志里全部至少出现一次（短音看 `walk: sfx name=…`，循环看 `walk: amb on name=…`）。

未加任何调试用环境变量开关；无窗取证只用引擎自己的 `BONES_HEADLESS` / `BONES_FRAMES` / `BONES_SCRIPT` / `BONES_SHOT` / `BONES_SAVE` / `KIT_MENU`。

路砖、车辆、霓虹和小型配景带 `tags=ghost`。地标楼和街区填充楼保持实体。

---

## 阶段 7：内容深度与发布（新武器 / 迷宫怪 / Boss 新招 / 商人 / 打包）

### 新武器与切换（`cycle_weapon`）
- `equip` 键（键 5 / 手柄十字键右）循环右手武器：**Heavy Sword → Short Sword → Claymore → Heavy Sword**；`loadout` 日志与 HUD「装备 右手 …」同步更新。
- 数值（源码 `const`）：Heavy Sword 轻击耗 14 / 重击耗 24 / 轻击伤害 1 / 重击伤害 2；Short Sword 轻击耗 10 / 重击耗 16 / 轻击伤害 1 / 重击伤害 1 / 连击倍率 1.5；Claymore 轻击耗 16 / 重击耗 30 / 轻击伤害 2 / 重击伤害 3。HUD 额外显示「轻击 X 重击 Y 轻击耐力 Z」。
- 模型：`souls-cast/HeavySword-grip.glb`（2.10 m）、`souls-cast/ShortSword-grip.glb`（0.75 m）、`souls-cast/Claymore-grip.glb`（1.40 m）。
- 日志：`walk: loadout cycle right=Short Sword left=Kite Shield`、`walk: weapon cycle right=… mesh=… light_cost=… heavy_cost=… light_dmg=… heavy_dmg=… combo=…`。
- 证据：`build\theword_walk_stage7_weapon.log`、`theword_walk_stage7_weapon_{heavy,short,claymore}.png`。

### 迷宫专属怪
- 在地下迷宫追加 2 只怪 + 1 个石像鬼（都在 `view/assets/creatures/` 已有）：
  - `VampireBat.glb`（index=8，`walk: maze monster n=1 label=vampire-bat …`）
  - `SwampLimule.glb`（index=9，`walk: maze monster n=2 label=swamp-limule …`）
  - `Gargoyle.glb`（静态，`walk: maze gargoyle file=creatures/Gargoyle.glb … static`）
- 它们休眠在房间侧壁（不在房间中心挡路），玩家靠近或攻击时唤醒：`walk: maze monster wake m=1 index=9 hp=3 gap=1.18`，可锁定（`walk: lock on maze foe 9 slot=3`）、可打倒（`walk: hit foe 9 …`），复用受击/死亡/掉魂。
- 篝火休息复位时一并复位（`walk: maze reset …`）。
- 证据：`build\theword_walk_stage7_maze.log` / `.png`。

### Boss 新招 `sweep`
- 狼人 Boss 从 2 招扩到 3 招：`slash`、`heavy`、**`sweep`**（横扫）。常量：`BOSS_SWEEP_WINDUP=0.44`、`BOSS_SWEEP_STRIKE=0.20`、`BOSS_SWEEP_RECOVER=0.60`、`BOSS_SWEEP_DMG=1`、`BOSS_SWEEP_REACH=2.85`；`BOSS_MOVES=3`（`BOSS_MOVE_SLASH/HEAVY/SWEEP` 轮转）。
- 日志：`walk: boss move sweep windup` / `walk: boss move sweep shape windup=0.44 strike=0.2 recover=0.6 dmg=1 reach=2.85 rest=1.15 phase=1` / `walk: boss move sweep strike` / `walk: boss move sweep recover`。
- 证据：`build\theword_walk_stage7_boss.log` / `.png`（挥扫出手帧）。

### 商人 NPC 与对话
- 灰港出生点西南 `(-3.8, 89.6)` 放一个 `witch` 施法者造型商人（`k.actor("witch", …)`），靠近提示「按 G 与商人交谈」（交互键 G / 十字键下）。
- 每次按 G 轮换一句对话（`npc_line(n)`），并尝试出售：**短剑 20 魂 → 克莱莫 40 魂 → 药瓶 20 魂**（先到先卖，魂不够/已买过则 `sold=false`）。
- 日志：`walk: npc at x=-3.8 y=0.0 z=89.6 yaw=-1.5707964 height=1.62 role=merchant name=witch`、`walk: talk npc=merchant line=1 slot=0 text=…`、`walk: shop npc=merchant item=short_sword price=20 sold=true souls=40->20 have=1`。
- 证据：`build\theword_walk_stage7_npc.log` / `.png`、`theword_walk_stage7_shop.log`。

### 发布脚本
- `view\walk\build-verify.ps1`：一键 同步 → `blood check` → `blood build --release` → 无窗冒烟（默认 900 帧跑 stage1_regress；`-Frames 6400` 跑 stage3 全流程）→ 断言（exit 0、`mistake:` 0、`walk: missing` 0、关键日志行）。失败时退出码非 0。
  ```powershell
  powershell -ExecutionPolicy Bypass -File view\walk\build-verify.ps1
  ```
  参数：`-Engine`、`-GameName`、`-Script`、`-Frames`、`-Tag`、`-SkipBuild`。
- `view\walk\package-win.ps1`：调用引擎 `tools\pack-windows.mjs` 打包 Windows 版。
  ```powershell
  powershell -ExecutionPolicy Bypass -File view\walk\package-win.ps1
  ```
  参数：`-Engine`、`-GameName`、`-Title`（默认 `TheWord`）、`-Version`、`-SkipSync`。
  输出：`<Engine>\build\release\<Title>\`（exe + SDL3.dll + 资产内容平铺在同目录 + README.txt）与 `<Engine>\build\release\<Title>-windows-x64.zip`。
  说明：引擎原生 `asset_path` 会把 `games/theword_walk/assets/FILE` 映射到 exe 旁的 `FILE`，所以资产内容必须平铺在 exe 同目录，不能放进 `assets\` 子目录。

### 阶段 7 证据（引擎 `build\` 下）
| 文件 | 内容 | 关键日志行 |
| --- | --- | --- |
| `theword_walk_stage7_weapon.log` | 三把武器切换 + 各砍敌一次 | `walk: loadout cycle right=Short Sword left=Kite Shield`、`walk: weapon cycle right=Claymore … light_cost=16.0 heavy_cost=30.0 light_dmg=2 heavy_dmg=3` |
| `theword_walk_stage7_weapon_{heavy,short,claymore}.png` | 三把剑侧视截图（HUD 显示各数值） | — |
| `theword_walk_stage7_maze.log/.png` | 地下迷宫遇到蝙蝠/蛞蝓/石像鬼并锁定命中 | `walk: maze monster n=1 label=vampire-bat …`、`walk: hit foe 9 hp=3 dmg=1 combo=1 kind=light` |
| `theword_walk_stage7_boss.log/.png` | Boss sweep 出手帧 | `walk: boss move sweep shape windup=0.44 strike=0.2 recover=0.6 dmg=1 reach=2.85 rest=1.15 phase=1` |
| `theword_walk_stage7_npc.log/.png` | 商人对话第 1 页 | `walk: talk npc=merchant line=1 slot=0 text=药瓶我这儿有，一瓶二十魂。穷人别碰，命换得起的人再来。` |
| `theword_walk_stage7_shop.log` | 买短剑、买药瓶 | `walk: shop npc=merchant item=short_sword price=20 sold=true souls=40->20 have=1` |
| `build-verify.ps1` 实跑输出 | BUILD-VERIFY PASS | `ok: walk: roll start (1)` … |
