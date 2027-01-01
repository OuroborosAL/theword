# 高地行走镜头震荡

- 报告编号：`3d5b04b8-height`
- 写于：2026-12-31 19:57 前后（UTC+8）
- 范围：修屋顶农场坡上走动时的画面震荡。只改 `view/walk/`。
- 没有改 `world_wasteland_city.scene`。没有提交 git。战斗收招规则没有动。

---

## 1. 问题

用户进入高地后，走动时角色一直震荡。灰港平坦区脚底 y 约 0。农场坡上脚底 y 约 8.3 到 9.5。

步行侧原先的问题：

- `cam_hit` 把任何物理命中都当成墙。
- 坡上镜头在角色身后，胸口到镜头的射线容易擦到上坡地面，于是 `blocked=true`，镜头被拉近或侧让。
- 下一帧射线又空了，镜头弹回。
- `min_y = ground + 1.25` 在坡上也会让镜头高度来回切。

地形 body 的 surface kind 是 `geo.GRASS`。建筑和道具是 `geo.WOOD`。引擎 `Hero.film` 的 `arm()` 会跳过细杆，但仍会打地形，所以 `keep_shot` 必须自己过滤。

地图侧户外实体仍是 `at=x,0,z`，农场道具可能仍埋进坡里。那一路由城市工人改场景。

---

## 2. 改了什么

文件：`view/walk/theword_walk.blood`

1. `cam_hit` 沿射线往后找。命中若是 `geo.GRASS`，或命中点接近 `level.height(x,z)` 且法线朝上，就不当成墙，继续往后找真正的楼和道具。
2. `keep_shot` 不再因为 `eye.y < ground+1.25` 判拥挤。只有镜头低于地面约 0.35 m 才抬起来。
3. 临时把 tick 和 cam 日志改成每 10 tick 一次，并记下脚底 y、镜头 y、`blocked`。验收后这些密日志还留着，方便复查。
4. 控制约定、轴向、走跑速度没有改。

同步只拷了 `view/walk/*.blood` 和 `creatures/`，没有覆盖场景。

---

## 3. 农场坡上日志

无窗脚本：`build\theword_walk_city_reach_farm.script`

HUD 在 `z≈-132` 读到「屋顶农场」。坡上行走时：

- 脚底 y 从约 1.52 平稳升到 9.50。相邻 10 tick 的 y 没有来回跳。最大相邻 `|dy|` 约 0.071。
- 镜头 y 同样跟着地形平稳升降。最大相邻 `|d cam y|` 约 0.071。
- 整段农场日志里没有 `blocked=true`，也没有 `wall=true`。镜头没有再把地形当墙。
- 坡上行走时镜头距离保持约 5.94 m。停下后回到约 5.68 m，仍在 5.8 m 一带。

样例：

```
walk: tick=7390 x=158.36523 y=8.0359125 z=-132.81996 here=屋顶农场
walk: cam ... y=10.774164 feet=158.36523 8.0359125 -132.81996 dist=5.9448013 wall=false blocked=false
walk: tick=7400 x=158.36523 y=8.084474 z=-133.36989 here=屋顶农场
walk: cam ... y=10.828285 feet=158.36523 8.084474 -133.36989 dist=5.9448013 wall=false blocked=false
```

出生后脚本按 W，tick 30 时 z=91.545，tick 40 时 z=90.995，z 仍减小。

---

## 4. 截图

打开 `build\theword_walk_height_farm.png`：HUD「你在：屋顶农场」。角色站在太阳能板之间，镜头在身后，没有拉进墙里。画面这一帧是停住后的农场台地，不是震荡过程本身。震荡是否还在，以坡上连续 y / cam y 日志为准。

农场水塔、罐子若仍埋地，那是场景 `at=x,0,z` 的问题，不是这次镜头过滤能改的。

---

## 5. 编译

```
BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe
BLOOD_STD_STORE=C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe check theword_walk.main
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe build theword_walk.main --release -o build\theword_walk.exe
```

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 19:55:26**，26697728 字节。

日志：`build\theword_walk_height_farm.log`

---

## 6. 没有做的事

- 没有改城市场景，没有把农场道具抬到地面上。
- 没有改战斗收招、耐力、硬直。
- 没有改控制约定，没有反转轴。
- 没有提交。
