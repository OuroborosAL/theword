# 步行最小背包

- 报告编号：`3d5b04b8-bag`
- 写于：2026-12-31 21:50 前后（UTC+8）
- 范围：给步行切片加一个小格子背包。喝药从背包扣瓶。HUD 显示格子。握持仍停着。跳跃和翻滚绑定没有改。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有提交 git。

---

## 1. 读过的参照

- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\README.md`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\01_inventory.blood`：`logic.Inventory` 的 places、`put`、`take`、`count`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\02_slots.blood`：格子占用
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\09_use.blood`：使用一件东西
- `C:\World\refs\veloren-map\rpg-inventory-loadout\README.md` 与 `src\` 里的 Inventory / Loadout / Slot
- `C:\World\refs\openmw-map\mwworld-inventory\README.md`

对照后只取这切片用得上的规则：固定小格子、放入、取出、使用药瓶。没有商店，没有负重减速，没有纸娃娃装备栏。

---

## 2. 背包规则

文件：`view/walk/theword_walk.blood`、`view/walk/README.md`。

玩家背包是 `logic.Inventory { places: 6, fixed: true }`。开局放入：

| 格 | 物品 | 数量 |
| --- | --- | --- |
| 1 | Heavy Sword | 1 |
| 2 | flask | 3 |
| 3 | souls | 0，打倒敌人才放入 |

喝药：`bag.take("flask", 1)`，再按原来的规则回 2 点生命。生命已满、正在做事、或背包没有药瓶时不扣。篝火休息把药瓶补回 3。魂的增减也走背包。背包变化写 `walk: bag ...`。

HUD 从背包计数，写成 `[1] Heavy Sword x1  [2] 药瓶 3  [3] 魂 0`。

跳跃仍是 V / 十字键上。翻滚仍是 Space / A。

---

## 3. 编译与磁盘

同步了 `view/walk/*.blood`。没有覆盖城市场景。第一次 `blood build` 因 exe 被占用报 errno 13，等到没有 `theword_walk` 进程后再编。

`blood check` 通过。`blood build --release` 通过。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 21:48:32**，26712576 字节。

---

## 4. 日志

出生：

```
walk: bag start sword=1 flask=3 souls=0
walk: tick=1 ... hp=5 ... souls=0 ... flasks=3
```

喝药。灰港敌人先打中，再按 F：

```
walk: bag start sword=1 flask=3 souls=0
walk: player hp=4
walk: flask hp=5 left=2
walk: bag flask sword=1 flask=2 souls=0
walk: player hp=4
walk: flask busy hurt
```

药瓶从 3 降到 2。第二次按 F 时角色正在 hurt，没有再扣瓶。

跳跃仍在：

```
walk: jump y=0.0747024
walk: jump air y=1.0616168 from=0.0
walk: tick=70 ... y=1.0556965 ... flasks=3
```

翻滚仍在：

```
walk: roll start
walk: tick=50 ... y=0.0 ... stam=78.0 flasks=3
```

这次翻滚运行没有 `walk: jump`。

---

## 5. 截图

打开过这些图：

- `C:\World\bones-games-engine\build\theword_walk_bag_spawn.png`（21:48:52）：出生 HUD 写 `背包 [1] Heavy Sword x1 [2] 药瓶 3 [3] 魂 0`。生命 5/5。
- `C:\World\bones-games-engine\build\theword_walk_bag_flask.png`（21:49:07）：喝药后 HUD 写 `药瓶 2`，生命 4/5。敌人已靠近。
- `C:\World\bones-games-engine\build\theword_walk_bag_jump.png`：跳跃仍离地。
- `C:\World\bones-games-engine\build\theword_walk_bag_roll.png`：Space 仍翻滚。

---

## 6. 还剩什么

- 握持仍停着。
- 没有商店、负重、完整装备栏。
- 篝火补药瓶已写入休息路径，本轮没有再拍篝火休息图。
