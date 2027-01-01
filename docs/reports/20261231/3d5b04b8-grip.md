# 步行武器握持

- 报告编号：`3d5b04b8-grip`
- 写于：2026-12-31 20:32 前后（UTC+8）
- 范围：把 Heavy Sword 和敌人 Axe 的柄心挂进右手拳头。只改 `view/walk/`，并写了这一份报告。
- 没有改城市场景。没有提交 git。没有新开子代理。

---

## 1. 先看过的图

打开了用户点名的两张旧图，没有只看报告：

- `build\theword_walk_deepen_spawn.png`：背后站立。剑横在身体右侧外面，柄不在右手里。
- `build\theword_walk_deepen_block.png`：正面格挡。剑从胸口斜出去，柄不在拳头里。

对照了 Bones `Hero.grip`：右手持物，`+Y` 从拳头向前，原点是握持点，调用要在 `draw` 之后。`games/start_top/start_top.blood` 直接 `batch.push(mesh, hero.grip(alpha))`。

当前绘制顺序本来就是先 `hero.draw` / `foes[i].draw`，再取 `grip`。问题在 `blade_pose_at` 后续变换。

---

## 2. 改了哪些变换

文件：`view/walk/theword_walk.blood`、`view/walk/README.md`。

旧链：

```
grip * RotZ(roll) * T(hold) * Scale * T(-柄心)
```

站立时 `hold = (0.08, 0.14, 0.02)`，再加 `BLADE_ROLL = 0.95`。这两步把已经对准拳头的柄心推出去。敌人斧走 `blade_pose`，柄心是 ZERO，斧也不在手里。

新链：

```
grip * Scale * T(-柄心)
```

具体：

1. 删掉 `hold` 平移。柄不再被推出拳头。
2. 删掉绕 Z 的额外滚转。剑跟着 `Hero.grip` 的右手关节走。
3. 保留柄心平移和缩放。Heavy Sword 仍用 dc20361d 复量过的 `(-0.072, -1.214, 0)`，收到 2.10 m，Z 向加厚 1.6，侧视能看见剑面。
4. 斧改用实测长轴跨度 `AXE_TALL = 5.26`。旧值 3.54 是 max Y，不是全长。斧柄心用柄段均值 `(0.004, -0.577, 0)`。
5. 玩家和敌人右手 `look.hold(-1, 0.88)`，拳头握住柄。
6. 控制约定和轴没有改。

dc20361d 随后没有给出新的握持 GLB。柄心仍按他们确认过的 Heavy Sword 测量。

诊断：只挂 `grip * scale`、不移柄心时，日志 `walk: grip at 0.311 0.830 91.934 feet=0 0 92`，握点在右手。当时剑原点在手里，柄还在原点下方，所以仍要做柄心平移。

---

## 3. 三张验收图

打开看过，不只看文件名。

| 截图 | 剑和手的关系 |
| --- | --- |
| `build\theword_walk_grip_back.png` | 背后站立。右手握拳，Heavy Sword 的柄在右手里，剑身从拳头向外伸出。敌人斧也在对方手里。 |
| `build\theword_walk_grip_side.png` | 侧面。玩家右手握住剑柄，剑身向前伸出，能认出是剑。灰港敌人双手附近握着斧柄。 |
| `build\theword_walk_grip_block.png` | 正面格挡。右手举起，柄在拳头里，剑身斜向上。没有再从胸口凭空斜出去。 |

近裁也看过：`theword_walk_grip_back_hand.png`、`theword_walk_grip_side_hand.png`、`theword_walk_grip_block_hand.png`。

格挡日志有 `walk: block start`。这次正面镜头里敌人砍来时写成了 `block miss angle`，握持验收看的是柄和手，不是这次格挡是否挡住。

---

## 4. 编译

同步了 `view/walk/*.blood`。没有覆盖城市场景。

```
BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe
BLOOD_STD_STORE=C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe check theword_walk.main
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe build theword_walk.main --release -o build\theword_walk.exe
```

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 20:30:49**，26701824 字节。

编完后重新打开了窗口，标题「废土行者」，进程 20:31:50 启动。

---

## 5. 没有做的事

- 没有改城市场景。
- 没有改控制约定，没有反转轴。
- 没有提交。
- 没有等新的握持 GLB。若 dc20361d 随后给出新柄心，再按他们的测量改。
