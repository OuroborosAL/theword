# theword_view

**搁置。** 观察者和本地 LLM 推演一起搁置，不再推进。本文件只作档案。当前主线是 [`walk/README.md`](walk/README.md) 的魂类步行。

Bones 只读画面层。它读取 theword 一次运行的导出，不改写任何真源。

读取顺序：

1. `material_pack.json`
2. 若无素材包，则读 `events.jsonl` 与 `state.json`

另外读取（有则用）：

- `opening.json` / `view_pack.json`：开局位置与移动记录，用来回放
- `places.yaml`：地点顺序
- `af_world.yaml`：`world_class.era` 与 `world_class.setting`，决定画面设定

设定与场景：

| 设定 | 场景 | 地面与天空 |
| --- | --- | --- |
| 高科技都市的废土末日 | `assets/world_wasteland.scene` | 干土地、枯树、沙尘天 |
| 黑暗奇幻中世纪 | `assets/world_darkfantasy.scene` | 林地、枯树与松树、雾夜 |
| 未写明 | `assets/world.scene` | 原来的草地 |

`THEWORD_SETTING=wasteland` 或 `THEWORD_SETTING=darkfantasy` 可以盖过运行文件里的设定。

默认目录是 `assets/run`。看一次真实运行时，先把导出拷进画面层；脚本会先清空 `assets/run`，再拷入上面这些文件：

```powershell
node view/sync-run.mjs C:\World\theword-git\runs\wasteland_offline
```

本机编译环境见 [`docs/BONES_WINDOWS_TOOLCHAIN.md`](../docs/BONES_WINDOWS_TOOLCHAIN.md)。把 `view/` 同步到 Bones 检出的 `games/theword_view` 后，在 Bones 检出目录里检查并编出 Windows 程序：

```powershell
cd C:\World\bones-games-engine
blood check theword_view.main
blood build theword_view.main --release -o build/theword_view.exe
```

`SDL3.dll` 要放在 exe 旁边。无窗口截图：

```powershell
$env:BONES_HEADLESS = "1"; $env:BONES_FRAMES = "120"
$env:BONES_SHOT = "C:\World\bones-games-engine\build\theword_view_wasteland.png"
.\build\theword_view.exe
```

操作：左右方向键按当前筛选切换事件，Tab 切换角色，F 在「全部可见事件 / 只看当前角色 / 账目全表」之间循环，I 在账目全表和全部可见事件之间切换，R 从磁盘重载 `THEWORD_RUN`，WASD 与 Q/E 飞相机。默认筛选跳过 `ledger` 账目行。HUD 文案读 `assets/ui/strings.zh.txt`，缺键时回退到内置中文。

声音已写入 `theword_view.blood`：废土循环 `sounds/desert_wind_loop.sfx`，黑暗奇幻循环 `sounds/campfire_loop.sfx`。Tab / F / R 用 `ui_tick`；死亡用 `player_death`；导演或 inject 句用 `ui_success`。账目行不发声。无窗口截图不能证明音量，须在 Windows 窗口里听。

地点仍摆在半径 36 m 圆环上。加载器不读 `roads.yaml`。废土场景在圆环地点之间铺了 `city-kit-roads` 路砖。2026-12-30 18:05 的 `build\theword_view_wasteland_50.png` 能看见这些路，事件 816。同分钟的奇幻截图事件 835。当前 `theword_view.exe` 时间戳 18:05:11。18:34 起废土场景给路砖和小型配景加上 `tags=ghost`，地点建筑保持实体。

本文件只说明观察者窗口 `theword_view`。玩家步行入口见 [`docs/settings/PLAY.txt`](../docs/settings/PLAY.txt)。

旧的 `face_bevy` 源码已不在本机仓库和当前 git 历史中。这一层按当时留下的画面契约重做：只读帧（时辰、天光、昼夜、一句目力说明）、角色位置、事件时间线。
