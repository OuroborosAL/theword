# theword_walk

赛博朋克都市废土上的第三人称魂类切片。默认用手把玩。键盘鼠标是后备。玩家操作一个新角色，不是八个模拟居民。走到地点只改 HUD「你在：…」，不写运行目录，不调用 `move_agent`。观察者和本地 LLM 推演一起搁置，不再推进。

步行程序加载城市场景 `world_wasteland_city`。出生点以场景里的 `spawn who=player` 为准，当前是灰港 `(0, 92)`。开局 HUD 写「你在：灰港」。中央车站 HUD 钉在 `(0, -156)`，广场可走到车站跟前。第三人称镜头跟角色。前方 5 m 内有墙时，`keep_shot` 会把镜头转到更空的一侧，保持大约 6.6 m，让角色仍可读。贴得太近或镜头被挡住时，才会抬高并收回。

玩家外观是 Quaternius Adventurer，身高 1.78 m。敌人三名：灰港 Quaternius Punk 1.80 m 在 `(2.4, 86.5)`，车站广场 Witch 1.78 m 在 `(4.0, -146.0)`，黑市巷 Soldier 1.80 m 在能走近的巷口 `(130.0, 101.5)`。右手挂 Claymore，握持时把剑面转到侧视也能看见宽度。敌人右手挂 Axe。锁定会找最近的活敌人。三处都能锁定并打倒。

魂类 RPG 第一圈：生命、耐力、魂、药瓶、灰港篝火。翻滚和攻击耗耐力，停下后回耐力。打倒敌人得 40 魂。倒下后魂掉在原地，走回去捡；再死一次未捡的魂会丢。篝火休息回满生命、耐力、药瓶，并让敌人复位。篝火旁 R3 或键盘 1 加生命上限，LT 或键盘 2 加耐力上限。第一次升级要 60 魂。

源码在本目录。场景与资产真源是 `C:\World\theword-git\view\assets\`。编之前同步到 Bones 检出：

```powershell
New-Item -ItemType Directory -Force -Path C:\World\bones-games-engine\games\theword_walk\assets | Out-Null
Copy-Item C:\World\theword-git\view\walk\*.blood C:\World\bones-games-engine\games\theword_walk\ -Force
Copy-Item C:\World\theword-git\view\assets\world_wasteland_city.scene C:\World\bones-games-engine\games\theword_walk\assets\ -Force
Copy-Item C:\World\theword-git\view\assets\city C:\World\bones-games-engine\games\theword_walk\assets\city -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\souls-cast C:\World\bones-games-engine\games\theword_walk\assets\souls-cast -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\kenney\wasteland C:\World\bones-games-engine\games\theword_walk\assets\kenney\wasteland -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\wasteland C:\World\bones-games-engine\games\theword_walk\assets\wasteland -Recurse -Force
Copy-Item C:\World\theword-git\view\assets\fonts C:\World\bones-games-engine\games\theword_walk\assets\fonts -Recurse -Force
```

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
| 行走 | 左摇杆，`Kit.move_world()` |
| 镜头 | 右摇杆 |
| 奔跑 | `PAD_L3` |
| 翻滚 | `PAD_A` |
| 后撤 | `PAD_B` |
| 轻击 | `PAD_X` 或 `PAD_R2` |
| 重击 | `PAD_Y` |
| 锁定 | `PAD_LB` |
| 药瓶 | `PAD_RB` |
| 篝火休息 | `PAD_BACK` |
| 篝火加生命 | `PAD_R3` |
| 篝火加耐力 | `PAD_L2` / LT |
| 暂停 / 手柄设置 | `PAD_START`，Bones 自带页；每帧 `k.pads_page()` |

键盘后备：WASD 行走，鼠标镜头，Shift 奔跑，Space 翻滚，C 后撤，J 或鼠标左键轻击，K 重击，Q 锁定，F 药瓶，E 休息，1 加生命，2 加耐力。

无窗运行默认不读实体手柄。要在无窗日志里看到手柄，加 `BONES_PADS=1`。开窗游玩会直接读手柄。

Bones 会先按手柄 Feel 做圆死区（默认 inner 0.15）。步行日志再忽略小于 0.08 的摇杆漂移。左杆、右杆推动时各写一行；A/B/X/Y/LB/RB/Back/L3/RT/Start 按下时各写一行，例如 `walk: pad left stick`、`walk: pad A dodge`。HUD 先写手柄名和左右杆读数。手感以开窗实按为准。

轻击可打倒当前锁定或最近的敌人。敌人能打玩家。敌人倒下后保持倒下，直到重开。

路砖、车辆、霓虹和小型配景带 `tags=ghost`。地标楼和街区填充楼保持实体。
