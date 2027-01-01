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
11. 十字键上或键盘 V 跳跃。只在着地、且没有翻滚、挥砍、硬直时起跳。Bones 默认跳高约 1.1 m，能过低路缘或台阶，上不了公寓或厂房屋顶。A 和 Space 仍是翻滚。
12. 十字键右或键盘 5 装备。十字键左或键盘 4 卸下。开局右手已装备 Heavy Sword，左手空着，Kite Shield 在背包里。装备先补右手剑，再装左手盾。卸下先收右手剑，再收左手盾。右手空手时挥砍不造成持剑伤害。左手无盾时格挡不挂盾。
13. 不反转左右或上下轴。
14. 贴墙时镜头可以暂时让开。离开墙或不再拥挤后，必须把镜头交还跟随距离，不能停在拉近的位置。

验收：出生后按 W，角色应离开镜头、灰港出生时 z 减小。同样时间内跑的位移要大于走。贴墙后再走开，镜头距离要回到大约 5.8 m 一带。

魂类 RPG 第一圈：生命、耐力、架势、魂、药瓶、灰港篝火。翻滚和攻击耗耐力。翻滚和挥砍分起步、出手、收招。轻击、重击各自登记动作。收招期间不能立刻再滚或再砍。挥砍期间停步。轻击收招后再轻击打出 combo=2，第二段伤害高于第一段。耐力回复从慢到快，跑、砍、格挡时不回。非篝火按下 LT 或 Ctrl 先开弹反窗，按住仍可普通格挡。正面来伤挡住并扣耐力。完美弹反写 `walk: parry perfect`，普通弹反写 `walk: parry good`。被打中会短硬直并打断当前挥砍；架势是可见数值，连续挨打扣架势，架势空了进入较长硬直。低耐力时重击更耗耐力。锁定后攻击中仍面向目标。人形敌人靠近后会追、会砍，砍完有收招。狼人按招式表出 slash / heavy，半血后进入第二阶段。打倒敌人得 40 魂。倒下后魂掉在原地，走回去捡；再死一次未捡的魂会丢。篝火休息回满生命、耐力、架势、药瓶，并让敌人复位。篝火旁 R3 或键盘 1 加生命上限，LT 或键盘 2 加耐力上限，Guide 或键盘 3 加力量。力量提高轻击和重击伤害。第一次升级要 60 魂。玩家有一个小背包：格子里放药瓶、魂和未装备的 Heavy Sword / Kite Shield。喝药从背包扣一瓶并回血。篝火休息把背包里的药瓶补满。背包变化写 `walk: bag ...`。装备栏与背包分开：右手武器槽、左手盾槽。开局右手 Heavy Sword，左手无盾。HUD 另写一行 `装备 右手 … 左手 …`。装备变化写 `walk: loadout right=... left=...`。

街上会加载 `creatures/` 里的狗、渡鸦、猫、鼠。狼人、森林怪和巨鼠作为额外敌对单位。巨鼠按成人世界尺寸缩小后显示 GLB。灰港西南的狼人是最小 Boss：招式表有普通砍 `slash` 和慢重击 `heavy`，每招按 windup / strike / recover 推进，出手帧才结算。重击前摇和收招都长过普通砍。生命降到一半或以下进入第二阶段，日志写一次 `walk: boss phase 2`，之后换招更勤、前摇更短。人形敌人仍走旧轻击。弹反窗跟当前这一招自己的出手时刻。

地下迷宫入口在诊所东侧 `(28, 56)`，靠近旧地下诊所钉，不挡灰港出生点 `(0, 92)`，也不挡主路。从灰港沿街走到诊所东侧，走进地面洞口的台阶就能下去。地下是 Bones `dungeon` 生成的下水道风格迷宫，至少六间房，有走廊和分叉。人下到地下后日志 `y` 会低于 0。HUD 地名钉没有挪。

地下诊所（模组 D · 阶段 3）：地下进入 2.4 m 内会提示「按 G 打开箱子」，键盘按 `G` 或手柄十字键下就开箱，HUD 另起一行写「迷宫箱子 N / 4」。迷宫配方里的 4 只箱子按序给出 60 魂、1 瓶药、80 魂、备用 Heavy Sword；背包满时折成魂。抽到的箱子写 `walk: chest open i=… reward=… souls=…->… flasks=…->… opened=…/4`。地下还有 2 个迷宫敌人（索引 6、7，配方里的 `rocketbox-military-male-02` / `rocketbox-military-female-01`），套路跟街上的人形敌人一样：能锁定（`walk: lock on maze foe …`）、能打倒（`walk: foe 6 down souls=40`、`walk: foe 7 down souls=80`）。地面与地下共用 x、z，所以锁定、追击、挥砍、挨打都先看高度差：y 差超过 2.5 m 就当作另一层，互不干扰。篝火是同一套交互物件：走近写「按 G 在篝火休息」，按 `G` 或 `E`/`Back` 休息；休息回满状态、补药瓶，并把迷宫敌人与箱子复位（`walk: maze foe N back …`、`walk: maze reset foes=2 chests=4 reopened=…`，第一次休息后 `reopened` 会报出被关回去的箱子数）。地下时 HUD 地名固定写「你在：地下诊所」，出洞后随地面上近的钉恢复（如 `walk: 你在：灰港`）。

源码在本目录。场景与资产真源是 `C:\World\theword-git\view\assets\`。编之前同步到 Bones 检出：

```powershell
$src = 'C:\World\theword-git\view\assets'
$game = 'C:\World\bones-games-engine\games\theword_walk'
New-Item -ItemType Directory -Force -Path "$game\assets" | Out-Null
Copy-Item C:\World\theword-git\view\walk\*.blood $game -Force
Copy-Item "$src\world_wasteland_city.scene" "$game\assets\" -Force
foreach ($d in 'city','souls-cast','kenney\wasteland','wasteland','fonts','creatures') {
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
| 交互（开箱 / 篝火） | 十字键下；键盘 `G` |
| 暂停 / 手柄设置 | `PAD_START`，Bones 自带页；每帧 `k.pads_page()` |

键盘后备：WASD 行走，鼠标镜头，Shift 奔跑，Space 翻滚，C 后撤，J 或鼠标左键轻击，K 重击，Ctrl 格挡，Q 锁定，F 药瓶，E 休息，V 跳跃，4 卸下，5 装备，G 交互，1 加生命，2 加耐力，3 加力量。

无窗运行默认不读实体手柄。要在无窗日志里看到手柄，加 `BONES_PADS=1`。开窗游玩会直接读手柄。

Bones 会先按手柄 Feel 做圆死区（默认 inner 0.15）。步行日志再忽略小于 0.08 的摇杆漂移。左杆、右杆推动时各写一行；A/B/X/Y/LB/RB/Back/L3/RT/Start/十字上 按下时各写一行，例如 `walk: pad left stick`、`walk: pad A dodge`、`walk: pad Up jump`。起跳离地时写 `walk: jump y=...`。HUD 先写手柄名和左右杆读数。手感以开窗实按为准。

轻击可打倒当前锁定或最近的敌人。敌人能打玩家。敌人倒下后保持倒下，直到重开。

路砖、车辆、霓虹和小型配景带 `tags=ghost`。地标楼和街区填充楼保持实体。
