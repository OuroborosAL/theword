# Bones 可玩参考图回顾（ecd28144）

- 代理：`ecd28144`
- 日期：2026-12-31
- 地图：`C:\World\refs\bones-play-map\`
- 本轮只写地图和本报告。没有改 `view/walk`，没有改城市场景，没有写 `bones-world-map`，没有把地图拷进 theword-git，没有提交 git，没有开子代理。Bones 检出只读。

写之前读了 Veloren 图和 OpenMW 图的 INDEX/GAPS，以及指定的 Bones 游戏、机制样本、用法文档和 `engine/kit/hero.blood` 的握持段落。对照切片是当时磁盘上的 `C:\World\theword-git\view\walk\theword_walk.blood` 与 `README.md`。

## 做了什么

把 Bones 里从未完整拆过的可玩 / 战斗 / 角色 / 相机游戏，按 Veloren / OpenMW 图的完整度拆到 `C:\World\refs\bones-play-map\`。

- `INDEX.md`：指定游戏、运行方式、93 个 mechanics 文件各自落点、每个指定非图片源文件的绝对路径。
- `GAPS.md`：对照步行切片，单独写了握持与动作。
- 14 个专题文件夹，每个都有中文 `README.md`、`SOURCES.txt`、`src\` 副本。

指定游戏里除三张 `.webp` 预览图外，Blood / txt / scene / md / graft / film / task / vfx 都进了地图。`engine/kit/hero.blood` 只复制握持、关节、动作、draw、film 相关段落。

`games/dogfight` 没有跳过：它有机枪、导弹、瞄准和机尾镜头。

城镇街道、门、地窖、地形归另一路的 `bones-world-map`。两边都碰到的 `lakeside`，本图只记角色在场、器官和场景用法。

## 数量

- 专题文件夹：14
- 地图内文件：242（含 INDEX、GAPS、各专题 README / SOURCES / src 副本）
- `src` 副本：212
- mechanics `.blood`：93，全部入图，没有因文件短而跳过
- 跳过的图片：`lakeside/stone.webp`、`lakeside/eel.webp`、`dogfight/still.webp`

专题：

1. `start-third-camera-walk`
2. `start-top-grip-sword`
3. `start-first-look`
4. `creatures-bodies-ai`
5. `character-adopt`
6. `planted-walk`
7. `mechanics-health-stamina`
8. `mechanics-inventory-loadout`
9. `mechanics-combo-guard-pursuit`
10. `mechanics-samples`
11. `lakeside-scene`
12. `dogfight-combat-camera`
13. `kit-hero-grip`
14. `engine-play-docs`

## 握持与动作：Bones 参考怎么做

右手持物的约定在 `engine/kit/hero.blood`：

- 持物 `+Y` 指向拳前方，原点是握点。
- 必须先 `Hero.draw`，再 `Hero.grip(alpha)`。
- `Hero.grip` = `stand(alpha)` × 右手关节 `anim.HAND + anim.RIGHT` × 绕 X 转 -90° × 平移 `(0.07, 0, 0)`。
- `Actor.hold(left, right)` 控制手指闭合，0..1；小于 0 则手指跟动作。
- 动作：`learn` / `learn_whole` 登记名字，`act(name)` 开始，`acting()` 是开始后的秒数，`doing()` 是当前名。

`games/start_top` 是握剑样板：

- `Hero.cast(..., "knight", without: ["sword"])`，再 `look.hold(-1.0, 1.0)`。
- 剑是 `assets/sword.txt`：柄圆柱在 `(0,0,0)`，刃沿 `+Y`。
- 每帧 `batch.push(sword, hero.grip(alpha))`。
- `learn("slash", kit.SLASH)`，按下后 `act("slash")`，`acting()` 到 0.07 s 时 `cut()`，整段挥砍 0.36 s。

`games/start_first` 是另一条路：英雄 `hidden`，另做手臂 `Actor`，`hold` + `reach` 把右手放到视点旁，火把跟相机走，不用 `Hero.grip`。

引擎没有左手版 `Hero.grip`。

## 对照步行切片

切片已经按 `start_top` 的顺序握右手剑：先 `hero.draw`，再 `seated_pose` → `h.grip(alpha)`。优先加载柄心在原点的 `HeavySword-grip.glb`，只额外把 Z 加厚到 1.8。旧网格才退回测量柄心。平时 `look.hold(-1.0, 0.88)`，格挡时两手闭合。动作走 `learn_whole`：翻滚、后撤、轻击/重击（`kit.SLASH`）、格挡（`guard` 并 hold）、受击、倒下。轻击收招后再轻击进入第二段。格挡时左手用切片自己的 `left_grip` 挂盾。相机先 `Hero.film`，再跑切片自己的 `keep_shot`。

仍缺、且 Bones 参考里已经有样板的：

- 93 个 mechanics 样本没有接进切片。守卫视线、追击预判、弹反窗口、来向伤害、背包格子都还是独立文件。
- 没有俯视模式，没有第一人称。
- 没有 `games/character` 工作室，没有 lakeside 器官，没有空战。
- HUD 写了剑和药瓶数量，没有 `logic.Inventory`。
- 敌人会追会砍，没有 `pursuit.ahead` 预判。

切片自己有、参考起步游戏没有按同样方式做的：魂与篝火升级、锁定最近活敌人、镜头相对移动、贴墙后把镜头交还跟随距离、左手盾。

## 没有做的

- 没有改步行程序，没有改城市场景。
- 没有重做 Veloren 图或 OpenMW 图。
- 没有写 `C:\World\refs\bones-world-map\`。
- 没有 commit，没有下载，没有开子代理。
