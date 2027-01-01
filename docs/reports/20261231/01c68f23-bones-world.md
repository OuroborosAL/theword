# Bones 城镇 / 地下 / 世界图回顾

- 代理：`01c68f23`
- 日期：2026-12-31
- 地图：`C:\World\refs\bones-world-map\`
- 本轮只写地图和本报告。没有改 `view/walk`，没有改城市场景，没有写 `bones-play-map`，没有提交 git，没有开子代理。Bones 检出只读。

写之前读了 OpenMW 图和 Veloren 图的 INDEX/GAPS，以及指定的城镇、岛、地形、共享世界游戏和五份引擎文档。

## 做了什么

把 Bones 里从未完整拆过的城镇、地下、地形、共享世界游戏，按 OpenMW/Veloren 图的完整度拆到 `C:\World\refs\bones-world-map\`。

- `INDEX.md`：本图负责的 11 个游戏、运行环、主题表、每个指定源文件的落点、全部 `games\*` 的归属。
- `GAPS.md`：对照 `world_wasteland_city.scene` 和 `view/walk/`。
- 11 个主题文件夹，每个都有中文 `README.md`、`SOURCES.txt`、`src\` 副本。

指定游戏里除 `.webp` 外的 Blood / txt / scene / md / resident / habit / graft 都进了地图。引擎只收这些游戏调用的 town / dungeon / worlds / terrain / kit 关键件，以及五份用法文档。

## 数量

写报告时：

- 主题文件夹：11
- 地图内文件：167
- 指定游戏源文件（不含 webp）全部出现在某份 `SOURCES.txt`

主题：

1. `town-streets-interiors`
2. `isle-crypt-underground`
3. `terrain-height`
4. `camera-collision`
5. `shared-world-realm`
6. `zones-walk`
7. `show-isle-floating`
8. `start-world-hill`
9. `show-worlds-street`
10. `lakeside-scene`
11. `engine-docs`

## 城镇、地下、相机

**城镇。** `town_demo` 用 `engine/town` 从一句话生成可进屋的村子：街道、门、房间、灯。靠近门 3.2 m 开门。`show_worlds` 另有程序夜街，店后有房间。我们的城是手写 `.scene`，楼是实体 GLB，没有这套可进屋室内。

**地下。** `isle_demo` 用 `dungeon` 做 6 室 crypt，挖进山坡，地面留洞，上面盖盖。`proof.blood` 用 nav 网格证明能从海滩走到 crypt 再回来。我们的城市场景已有 `ug_*` 地下诊所壳，入口 `(28, 56)`，注释写明 Kenney dungeon 暂作碰撞。那是摆件走廊，不是程序 crypt。

**相机。** `isle_demo` 用 kit orbit，距离 5.2。`show_isle` 在英雄背后有遮挡时收距离、绕开、压低。`town_demo` 是自由相机。我们的切片是 orbit 5.8，加 `keep_shot` 贴墙侧让。

## 相对我们城市的主要缺口

- 没有程序生成的可进屋城镇
- 地下不是 dungeon 关卡
- 没有 worlds.Chart 选址
- 没有地形配方世界
- 没有共享世界和分区
- 没有按种子换岛或换街

## 未做

- 没有拆 play 图负责的战斗和角色
- 没有重做 OpenMW 或 Veloren
- 没有改城市场景去补这些缺口
