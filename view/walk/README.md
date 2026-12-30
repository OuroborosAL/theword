# theword_walk

赛博朋克都市废土上的第三人称魂类切片。默认用手把玩。键盘鼠标是后备。玩家操作一个新角色，不是八个模拟居民。走到地点只改 HUD「你在：…」，不写运行目录，不调用 `move_agent`。观察者仍是 `theword_view.exe`，继续加载旧的 `world_wasteland` 圆环图。本地 LLM 入口继续搁置。

步行程序加载城市场景 `world_wasteland_city`。出生点以场景里的 `spawn who=player` 为准，当前是灰港 `(0, 92)`。开局 HUD 写「你在：灰港」。走近地标后才换成中央车站、地下诊所等旧地名。

玩家外观是 KayKit Knight，身高 1.75 m。敌人是 KayKit Skeleton Warrior，身高 1.82 m。右手尝试挂 KayKit 单手剑和骷髅刀。默认 Bones explorer / knight 只在 adopt 失败时留下。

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
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_walk_souls_spawn.png"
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
| 暂停 / 手柄设置 | `PAD_START`，Bones 自带页；每帧 `k.pads_page()` |

键盘后备：WASD 行走，鼠标镜头，Shift 奔跑，Space 翻滚，C 后撤，J 或鼠标左键轻击，K 重击，Q 锁定。

灰港出生街附近有一名骷髅敌人。轻击可打倒它。敌人能打玩家。玩家倒下后回到出生点。敌人倒下后保持倒下，直到重开。

路砖、车辆、霓虹和小型配景带 `tags=ghost`。地标楼和街区填充楼保持实体。
