# 步行最小装备栏

- 报告编号：`3d5b04b8-loadout`
- 写于：2026-12-31 21:59 前后（UTC+8）
- 范围：在六格背包之外加右手武器槽和左手盾槽。握持继续停着，没有改剑的旋转、缩放或柄心。
- 只改了 `view/walk/`，并写了这一份报告。没有改城市场景。没有提交 git。

---

## 1. 读过的参照

- `C:\World\refs\bones-play-map\INDEX.md`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\README.md`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\01_inventory.blood`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\02_slots.blood`
- `C:\World\refs\bones-play-map\mechanics-inventory-loadout\src\09_use.blood`
- `C:\World\refs\bones-play-map\kit-hero-grip\README.md`：只核对 draw 之后再 grip，没有重做握持
- `C:\World\refs\veloren-map\rpg-inventory-loadout\README.md`
- `C:\World\refs\veloren-map\rpg-inventory-loadout\src\02_common__src__comp__inventory__loadout.rs`
- `C:\World\refs\veloren-map\rpg-inventory-loadout\src\03_common__src__comp__inventory__slot.rs`：`ActiveMainhand` / `ActiveOffhand`
- `C:\World\refs\openmw-map\mwworld-inventory\README.md`：InventoryStore 左右手槽、ActionEquip
- `view/walk/theword_walk.blood`、`view/walk/README.md`
- `docs/GOLDEN_RULES.md` 第 3、4、7、8 节

对照后只取：背包和装备槽分开；物品先在包里，再装到右手或左手。没有商店、负重、纸娃娃全身甲。

---

## 2. 选定的开局

开局右手已装备 Heavy Sword。Kite Shield 开局在背包第 4 格。左手空着，HUD 写「无盾」。按装备键后盾离开背包，进入左手。格挡时只有左手已装备盾才挂 `KiteShield.glb`。

| 动作 | 键盘 | 手柄 |
| --- | --- | --- |
| 装备 | `5` | 十字键右 |
| 卸下 | `4` | 十字键左 |

装备先补右手剑，再装左手盾。卸下先收右手剑，再收左手盾。A 翻滚、十字键上跳跃、RB 喝药、LT 格挡没有改绑。

右手空手时 `try_hit` 写 `walk: light missed unarmed`，不造成持剑伤害。握持外观仍走原来的 `seated_pose` / `shield_pose`。

---

## 3. 编译与磁盘

同步了 `view/walk/*.blood`。没有覆盖城市场景。

`blood check` 通过。`blood build --release` 通过。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 21:55:28**，26719744 字节。

---

## 4. 日志

出生：

```
walk: bag start sword=0 flask=3 souls=0 shield=1
walk: loadout start right=Heavy Sword left=none
```

装备盾并格挡：

```
walk: loadout equip right=Heavy Sword left=Kite Shield
walk: block start
walk: tick=300 ... block=true
```

卸下右手剑：

```
walk: loadout unequip right=none left=none
```

跳跃仍在：

```
walk: jump y=0.0747024
walk: jump air y=1.0616168 from=0.0
```

喝药仍在：

```
walk: flask hp=5 left=2
walk: bag flask sword=0 flask=2 souls=0 shield=1
```

---

## 5. 截图

打开过这些图：

- `C:\World\bones-games-engine\build\theword_walk_loadout_spawn.png`（21:55:48）：HUD 写 `装备 右手 Heavy Sword 左手 无盾`。背包剑 x0，盾 x1。
- `C:\World\bones-games-engine\build\theword_walk_loadout_shield.png`（21:58:15）：HUD 写 `装备 右手 Heavy Sword 左手 Kite Shield`，并写「格挡」。背包盾 x0。背视能看见左手一侧有盾面。握持是否坐进拳头仍按停着的握持任务，本轮不验收。
- `C:\World\bones-games-engine\build\theword_walk_loadout_unequip.png`（21:56:16）：HUD 写 `装备 右手 空手 左手 无盾`。背包剑回到 x1。

对应日志：

- `C:\World\bones-games-engine\build\theword_walk_loadout_spawn.log`
- `C:\World\bones-games-engine\build\theword_walk_loadout_shield.log`
- `C:\World\bones-games-engine\build\theword_walk_loadout_unequip.log`

---

## 6. 还剩什么

- 握持仍停着。
- 没有商店、负重、全身甲。
- 十字键左右要开窗实按才能确认手感。
