# 参照目录

日期：2026-12-31。

完整分解在仓库外：

- Veloren：`C:\World\refs\veloren-map\`，先读 `INDEX.md`
- OpenMW：`C:\World\refs\openmw-map\`，先读 `INDEX.md`
- Bones 玩法 / 持武 / 动作：`C:\World\refs\bones-play-map\`，先读 `INDEX.md`
- Bones 城镇 / 地下 / 世界：`C:\World\refs\bones-world-map\`，先读 `INDEX.md`

早期抽样仍在 `C:\World\refs\catalog\`。全图才是开工依据。每个专题目录有 `README.md`、`SOURCES.txt` 和 `src/`。地图若只收到头文件，回原仓读实现。

持武和动作先看：

| 目录 | 看什么 |
| --- | --- |
| `veloren-map\assets-pipeline` | `mesh_main_weapon`：武器网格加 offset，挂到主手骨 |
| `veloren-map\animation` | `computed_skeleton.main` / `second` 画主手和副手 |
| `veloren-map\character-states` | `wielding`、`idle`、`roll`、`basic_melee`、`basic_block`、`stunned` |
| `openmw-map\mwanimation` | `Weapon Bone`、`Shield Bone`、`DrawState`、攻击动画组 |
| `openmw-map\mwmechanics-combat` | 持武后才能打、格挡、命中帧 |
| `openmw-map\mwworld-inventory` | 装备槽决定拿哪一件 |
| `bones-play-map\kit-hero-grip` | 先 `Hero.draw` 再 `Hero.grip`；持物原点在握点 |
| `bones-play-map\start-top-grip-sword` | `sword.txt` 柄心在原点，每帧 `batch.push(sword, hero.grip(alpha))` |
| `bones-play-map\mechanics-combo-guard-pursuit` | 连击、格挡窗、守卫、追击样本 |

地图和镜头先看 `bones-world-map\town-streets-interiors`、`bones-world-map\isle-crypt-underground`、`bones-world-map\camera-collision`、`veloren-map\world-sites-structures`、`veloren-map\world-caves`、`openmw-map\mwworld-cells`、两边的 `camera`。

以后改某一块，先读对应全图目录，再对照 `view/walk/theword_walk.blood` 或城市场景。只读 GPL 源码，不拷进本仓库。

旧总表仍在 [`RPG_COMBAT.md`](RPG_COMBAT.md)。
