# 步行控制约定与生物挂钩

- 报告编号：`3d5b04b8-controls`
- 写于：2026-12-31 19:13 前后（UTC+8）
- 范围：把步行操作收成可验收的绑定约定，并给以后的动物 / 怪物留加载挂钩。
- 写之前重新读了磁盘。下文说的“现在”，指这次编译和截图之后的状态。
- 本工作者只改了 `view/walk/`，并写了这一份报告。没有改城市场景，没有提交 git。

---

## 1. 任务与结果

用户要求两件事：操作必须有条约；世界以后会有动物和怪物，步行代码要能在文件存在时加载，文件不在时不能卡住。

结果：

1. 控制约定写在 `view/walk/README.md` 的「绑定控制约定」。共 11 条，可按出生 W、走跑对比、贴墙后离开来验收。
2. 代码已按约定核对。移动继续走 `Game.move_seen()`：前方取眼前镜头到角色的方向。原先镜头贴得太近时会退回 `Kit.move_world()`，而它只用 `rig.heading()`。这条退路已去掉，改用角色朝向。没有反转轴，也没有把移动改回只跟 `rig.heading()`。
3. `keep_shot` 只在挡住或拥挤时改镜头。离开后把镜头交还跟随，并写 `walk: cam release`。
4. 生物挂钩已加上。当前 `view/assets/creatures/` 不存在。日志写明清单、动物、怪物都不在，然后继续开局。没有放占位方块。
5. 无窗验收：出生图能看见 Rocketbox 玩家和军事敌人。按 W 后 z 从 92.0 降到 86.85。同样按住到 tick 120，跑到 z=82.50，快走得更远，并留下跑动耗耐力日志。

---

## 2. 条约位置

`C:\World\theword-git\view\walk\README.md` 第「绑定控制约定」一节。

要点：手柄优先；镜头相对移动；杆上 / W 永远离开眼前镜头；半推走、推满或 L3 跑；右杆转镜头；锁定、翻滚、后撤、攻击、药瓶、休息、升级；不反转轴；离开墙后镜头不得停在拉近距离。

---

## 3. 代码改动

文件：

- `view/walk/theword_walk.blood`
- `view/walk/README.md`

核对后仍保持的事实：

- 左杆走，右杆镜头，L3 或左杆边缘跑，A 翻滚，B 后撤，X/RT 轻击，Y 重击，LB 锁定，RB 药瓶，Back 休息，R3 生命，L2 耐力，Start 暂停。
- 走 3.3 m/s，跑 6.3 m/s。跑耗耐力。
- 镜头 orbit distance 5.8。
- 玩家 Rocketbox male 02 + Heavy Sword。三名军事敌人。

这次补上的：

- `move_seen` 不再调用 `k.move_world()`。
- 镜头从拥挤回到开阔时写 `walk: cam release`。
- 增加 `load_creatures` / `spawn_creatures` / `draw_creatures`。约定文件：`creatures/MANIFEST.md`，动物 `dog/crow/rat/cat/deer.glb`，怪物 `monster.glb` 或 `beast.glb`。

---

## 4. 生物挂钩状态

| 检查 | 现在磁盘 |
| --- | --- |
| `view/assets/creatures/` | 不存在 |
| 引擎副本 `games/theword_walk/assets/creatures` | 未复制，因为真源不存在 |
| 开局日志 | `creatures manifest absent`；五只动物 absent；`monster absent`；`creatures absent, continue` |

文件以后放进 `view/assets/creatures/` 并同步后，动物会作为环境物件加载，怪物若能 adopt 就作为敌对单位加入。现在没有这些文件，游戏照常开局。

---

## 5. 编译与验收

关掉了原先标题为「废土行者」的窗口进程，再同步 `view/walk/*.blood` 并编译。

```powershell
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe check theword_walk.main
C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe build theword_walk.main --release -o build\theword_walk.exe
```

`BLOOD_CC=C:\msys64\ucrt64\bin\clang.exe`。

exe：`C:\World\bones-games-engine\build\theword_walk.exe`，时间戳 **2026-12-31 19:11:56**，26686976 字节。

无窗截图：

| 截图 | 看见什么 |
| --- | --- |
| `build\theword_walk_ctrl_spawn.png` | 灰港出生。Rocketbox 玩家背对镜头，右手 Heavy Sword。右侧军事敌人持斧。HUD 写左杆行走、推满奔跑。 |
| `build\theword_walk_ctrl_walk.png` | 按住 W 之后。角色沿主路向前，镜头仍在身后。 |
| `build\theword_walk_ctrl_run.png` | 按住 W+Shift 之后。角色跑得更远，HUD 写「奔跑」。 |

日志：

```
walk: tick=1 x=0.0 y=0.0 z=92.0
walk: tick=120 x=0.0 y=0.0 z=86.8549     # 只按 W，z 减小
walk: cam ... dist=5.8782196 wall=false  # 离开拥挤后回到跟随距离一带
walk: stamina 99.78333 / 100.0 run drain
walk: tick=120 x=0.0 y=0.0 z=82.50009     # W+Shift，比走更远
```

无窗验收后已清掉本进程里的 `BONES_HEADLESS`，并重新开窗，方便继续看。

---

## 6. 没有做的事

- 没有改城市场景。
- 没有提交、没有推送。
- 没有反转镜头或移动轴。
- 没有在缺少生物文件时放占位方块。
- 没有改玩家或三名军事敌人的外观。
- 开窗手感仍以玩家实按为准。
