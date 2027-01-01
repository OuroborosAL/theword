# 武器握持测量与握持用 GLB

- 报告编号：`dc20361d`
- 本文件：`C:\World\theword-git\docs\reports\20261231\dc20361d-grip.md`
- 写于：2026-12-31 晚。写之前重新读了磁盘、截图和 Bones 约定。
- 没有改 `view\walk`，没有改城市场景，没有提交，没有开子代理。盾的下载已停。

用户看见的问题：`theword_walk_deepen_spawn.png` 里剑横在身体右侧外面，柄没有进右手拳头。`theword_walk_deepen_block.png` 里格挡时剑从胸口斜穿出去，敌人斧也离开手。

---

## 1. 截图里看见什么

出生图是背后镜头。玩家右手空着，一把长剑横在身体右侧，刃朝外，柄不在拳头里。

格挡图是正面。玩家抬手，剑从胸口斜穿到画面左侧，仍不在手里。右边敌人双手抬起，斧头离开手。

这两张图对应的是当时的挂法：`Hero.grip` 之后又加了 roll 和 hold 偏移。写本报告时，步行源码已经改过一版，hold 偏移拿掉了，但仍加载原来的 `HeavySword.glb` 和 `Axe.glb`，也还没有改用下面新导出的握持 GLB。本工作线没有改步行。

---

## 2. Bones 要的握持约定

`engine\kit\hero.blood`：

```
/// Where to draw a thing it holds in the right hand: the thing's +Y points forward out of the fist, its origin is the grip.
pub fn Hero.grip(...)
    stand * right_hand_joint * rotate_x(-90 deg) * translate(0.07, 0, 0)
```

意思是：

1. 物件原点就是握持点。
2. 物件 `+Y` 从拳头向前，沿刃或沿柄。
3. 右手关节之后再转 `-90` 度 X，并把原点送进掌心约 7 cm。

示例 `games\start_top\start_top.blood` 直接：

```
g.k.batch.push(m, g.hero.grip(alpha))
```

`skills\bones\references\third.md` 同样直接 `hero.grip`。

示例剑 `games\start_top\assets\sword.txt` 就是按这个约定做的：柄在原点，护手在 `y = 0.095`，刃沿 `+Y` 到约 `0.98`，全长大约 1.08 m。

---

## 3. 别人怎么握

OpenMW：武器网格挂到骨架的武器骨。`npcanimation.cpp` 按武器类型取 `mAttachBone`，近战默认是 `Weapon Bone`，挂在右手体系上。网格自己的握点要先对上这根骨。见 `mwanimation\README.md`、`weaponanimation.hpp`、`mwworld\store.cpp`。

Veloren：主手、副手工具挂在人物骨架的 `main` / `second` 骨上。`figure\load.rs` 的 `mesh_main_weapon` 读 voxel 规格里的 offset，把武器网格原点放到手骨。`figure\mod.rs` 再用 `computed_skeleton.main` 画武器轨迹。装备栏只决定拿哪一件，真正握手的是骨架骨加网格 offset。

两边都是：手先到位，武器原点进手，不再把武器推离身体。

---

## 4. 重新量过的四把武器

`assets_tool info` 和顶点切片一起量。长轴都是 Y。`24.09` 这次复量仍然成立，它是 Heavy Sword 的 Y 跨度，不是猜的。

### 4.1 `HeavySword.glb`

- min `(-2.118, -3.675, -0.530)`，max `(1.973, 20.415, 0.530)`
- 尺寸 `4.091 x 24.090 x 1.059` m
- 原点在网格里，但不在柄上。`y = 0` 落在护手上方、刃根附近
- 柄： pommel 约 `y = -3.67` 到 `-3.11`，柄环 `y = -2.674`，护手 `y = -1.31` 到 `-1.01`
- 柄心：`(-0.082, -1.990, 0.008)`
- 步行现在写的 `HEAVY_GRIP_Y = -1.214` 落在护手上，不是柄心

和 `Hero.grip` 的差：原点不在柄心；文件单位大约是真人尺寸的 11 倍。

### 4.2 `Axe.glb`

- min `(-0.137, -1.720, -0.124)`，max `(1.034, 3.540, 0.124)`
- 尺寸 `1.171 x 5.260 x 0.248` m
- 旧常数 `AXE_TALL = 3.54` 是 max Y，不是跨度。跨度是 5.26。写本报告时步行已改成 5.26
- 柄杆约 `y = -1.15` 到 `0.70`，斧头从 `y = 1.05` 起
- 柄心：`(0.000, -0.297, 0.000)`
- 原点已经靠近柄，但不在柄心

和 `Hero.grip` 的差：原点偏在柄的上段；文件单位大约是真人斧的 4.6 倍。

### 4.3 `ShortSword.glb`

- min `(-0.552, -1.337, -0.220)`，max `(0.638, 8.200, 0.220)`
- 尺寸 `1.191 x 9.537 x 0.439` m
- 柄环 `y = -0.101`，护手 `y = 0.66` 到 `0.89`
- 柄心：`(0.044, -0.101, 0.000)`
- 原点靠近护手下方，不在柄环上

### 4.4 `Claymore.glb`

- min `(-0.489, -0.322, -0.136)`，max `(0.489, 6.273, 0.136)`
- 尺寸 `0.978 x 6.595 x 0.271` m
- 柄约 `y = -0.02` 到 `1.45`，护手 `y = 1.54` 到 `1.91`
- 柄心：`(0.000, 0.700, 0.000)`
- 原点靠近柄下段，不在柄心

---

## 5. 新导出的握持 GLB

原文件没改。新文件柄心在原点，`+Y` 沿刃或沿柄，并收到步行现在想要的世界长度。这样步行以后可以学示例，只写 `Hero.grip`。

| 文件 | 来源柄心 | 缩放 | 新尺寸 | 许可 |
| --- | --- | --- | --- | --- |
| `souls-cast/HeavySword-grip.glb` | `(-0.082, -1.990, 0.008)` | 0.087174 | 0.357 x 2.100 x 0.092 m | CC0，Lucian Pavel |
| `souls-cast/Axe-grip.glb` | `(0.000, -0.297, 0.000)` | 0.218636 | 0.256 x 1.150 x 0.054 m | 入库时 Quaternius 镜像标 CC0 |
| `souls-cast/ShortSword-grip.glb` | `(0.044, -0.101, 0.000)` | 0.078637 | 0.094 x 0.750 x 0.035 m | CC0，Lucian Pavel |
| `souls-cast/Claymore-grip.glb` | `(0.000, 0.700, 0.000)` | 0.212296 | 0.208 x 1.400 x 0.058 m | 入库时 Quaternius 镜像标 CC0 |

复量 `HeavySword-grip.glb`：pommel 在 `y = -0.147`，原点在柄上，尖在 `y = 1.953`。`ShortSword-grip.glb` 的柄环在原点。`Claymore-grip.glb` 的柄穿过原点。`Axe-grip.glb` 的柄杆穿过原点。

许可和来源：`Grip-LICENSE.txt`，以及各 `*-grip-SOURCE.txt`。引擎副本已同步，哈希一致。

这些握持 GLB 没有再乘步行里的 `HEAVY_THICK` / `AXE_THICK`。Heavy Sword 侧面厚度约 9 cm。若侧视仍嫌薄，只加厚度，不要再平移原点。

---

## 6. 建议步行怎么挂

当前步行仍加载 `souls-cast/HeavySword.glb` 和 `souls-cast/Axe.glb`。新握持文件已经在盘上，但还没被加载。所以只导出 GLB，还不能让现在的 exe 把剑送进拳头。

推荐以后改步行时：

```
load_blade(..., "souls-cast/HeavySword-grip.glb")
batch.push(blade, hero.grip(alpha))
```

敌人斧改 `souls-cast/Axe-grip.glb`，同样只乘 `Hero.grip`。不要再乘 `HEAVY_TALL` 缩放，也不要再减柄心。若侧视要看见剑面，只绕物件 `+Y` 转，不要再加 hold 偏移。

若暂时继续用旧网格，必须改这些数，并且不要把 hold 加回去：

| 旧文件 | 缩放分母 | 柄心 |
| --- | --- | --- |
| `HeavySword.glb` | 24.090 | `(-0.082, -1.990, 0.008)` |
| `Axe.glb` | 5.260 | `(0.000, -0.297, 0.000)` |
| `ShortSword.glb` | 9.537 | `(0.044, -0.101, 0.000)` |
| `Claymore.glb` | 6.595 | `(0.000, 0.700, 0.000)` |

写本报告时步行里的 `HEAVY_GRIP_Y = -1.214` 仍对着护手。斧的 `AXE_GRIP_Y = -0.577` 还在柄杆上，但比这次量到的柄心更靠近柄尾。

建议握持矩阵，握持 GLB 已经是米制、柄心在原点时：

```
pose = Hero.grip(alpha)
```

若还要转剑面：

```
pose = Hero.grip(alpha) * rotate_y(roll)
```

旧网格则是：

```
pose = Hero.grip(alpha) * rotate_y(roll) * scale(want/span) * translate(-grip)
```

矩阵从右往左作用：先把柄心移到原点，再缩放，再转剑面，最后交给 `Hero.grip`。

---

## 7. 仍开放

- 步行还在加载旧的 `HeavySword.glb` 和 `Axe.glb`。握持 GLB 要等步行改加载路径后才会出现在手里。
- 本工作线没有重拍截图。画面是否握住，要等步行换文件后再看。
- `Axe.glb` 和 `Claymore.glb` 来自 2026-12-30 标成 CC0 的 Quaternius 镜像。后来 Quaternius 许可页改过，这次没有重新分发新包，只重烘焙了已经在库里的文件。
