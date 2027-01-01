# 步行跳跃

- 报告编号：`3d5b04b8-jump`
- 写于：2026-12-31 21:45 前后（UTC+8）
- 范围：给步行切片加跳跃。不抢翻滚。握持工作已停，本轮没有再改 `Hero.grip`、`gltf.turn` 或盾牌座位。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有提交 git。

---

## 1. 读过的参照

- `C:\World\refs\bones-play-map\start-third-camera-walk\README.md`
- `C:\World\bones-games-engine\games\start_third\start_third.blood` 第 26 行、第 49–52 行：`k.bind("jump", ...)`，`pressed("jump")`，`hero.step(..., jump, ...)`
- `C:\World\refs\bones-play-map\kit-hero-grip\src\01_hero_grip_draw_excerpt.blood`：`Hero.step` 的 jump 旗和 leap 姿势
- `C:\World\bones-games-engine\engine\kit\hero.blood` `Hero.step`
- `C:\World\bones-games-engine\engine\phys\character.blood` 默认 `jump_height: 1.1`
- `C:\World\refs\veloren-map\character-states\src\48_common__src__states__utils.rs` `handle_jump`：只在着地时跳

对照后只取这切片用得上的规则：按下跳跃键，着地且没有翻滚、挥砍、硬直时，把 `jump=true` 交给 `Hero.step`。没有抬高跳跃高度，没有做屋顶通路。

---

## 2. 绑定

| 动作 | 键盘 | 手柄 |
| --- | --- | --- |
| 跳跃 | `V` | 十字键上（`PAD_UP` = 11） |
| 翻滚 | `Space` | `PAD_A` |

`PAD_A` 和 Space 仍绑 `dodge`。跳跃用当时空着的十字键上，键盘后备是 `V`。README 控制约定第 11 条和 HUD 底栏都写了新绑定。

起跳条件：`pressed("jump")`，并且 `hero.body.grounded`，并且没有翻滚、挥砍、硬直。离地时写 `walk: jump y=...`。默认 Bones 跳高约 1.1 m。本轮没有改 `jump_height`。

---

## 3. 编译与磁盘

同步了 `view/walk/*.blood`。没有覆盖城市场景。编译前等到没有 `theword_walk` 进程。

`blood check` 通过。`blood build --release` 通过。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 21:43:30**，26705408 字节。

---

## 4. 日志

站立地面高度：出生后 `tick=1` 与 `tick=40` 都是 `y=0.0`。

跳跃，脚本在第 40 帧按下 `V`（`KEY_V=25`）：

```
walk: tick=40 x=0.0 y=0.0 z=92.0
walk: jump y=0.0747024
walk: jump air y=0.0747024 from=0.0
...
walk: jump air y=1.0616168 from=0.0
walk: tick=70 x=0.0 y=1.0556965 z=92.0
...
walk: jump land peak=1.0616168 from=0.0 y=0.015200041
walk: tick=110 x=0.0 y=0.015200041 z=92.0
```

峰值 `y=1.0616168`，比站立 `y=0.0` 高约 1.06 m。这能过低路缘或台阶，上不了公寓或厂房屋顶。

翻滚，脚本在第 40 帧按下 Space（`KEY_SPACE=44`）：

```
walk: tick=40 x=0.0 y=0.0 z=92.0
walk: roll start
walk: tick=50 x=0.0 y=0.0 z=91.54358 ... stam=78.0
walk: tick=70 x=0.0 y=0.0 z=89.509735 ... stam=78.0
```

Space 仍写 `walk: roll start`。这次运行没有 `walk: jump`。`y` 一直是 `0.0`。耐力从 100 扣到 78，和原来的翻滚消耗一致。

无窗这次写 `walk: no pad`。十字键上的绑定写进了代码和 HUD，开窗实按仍要玩家确认。

---

## 5. 截图

打开过这些图：

- `C:\World\bones-games-engine\build\theword_walk_jump_apex.png`（21:43:50）：第 70 帧，刚过顶点。玩家双脚离地，影子还在草地上。HUD 底栏写「十字上跳」，键盘行写「V 跳跃」。
- `C:\World\bones-games-engine\build\theword_walk_jump_land.png`（21:44:09）：落地后玩家重新站在草地上。HUD 仍写跳跃绑定。
- `C:\World\bones-games-engine\build\theword_walk_jump_roll.png`（21:44:28）：Space 之后角色在地上翻滚，没有离地跳起。HUD 仍写 A 翻滚、Space 翻滚，以及十字上跳 / V 跳跃。

---

## 6. 还剩什么

- 握持仍停着。背视拳头、侧视柄、格挡左右手都还没有验收通过。
- 跳跃高度保持 Bones 默认，不能上屋顶。
- 手柄十字键上要开窗实按才能确认手感。
