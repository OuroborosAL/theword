# 动物与怪物入库回顾

- 报告编号：`dc20361d`
- 本文件：`C:\World\theword-git\docs\reports\20261231\dc20361d-creatures.md`
- 写于：2026-12-31 晚。写之前读了磁盘。
- 没有改 `view\walk`，没有改城市场景，没有提交。

当前人物仍是 Rocketbox 和 Quaternius 后备。开工时 `view\assets` 里没有动物或怪物 GLB。`view\assets\creatures\` 当时不存在。

---

## 1. 任务和结果

任务：给赛博废土魂类切片准备至少 2 只城市动物、至少 2 只可战斗的怪物。游戏文件放到 `view\assets\creatures\`。源包放到 `view\assets\packs\hires-creatures\`，并留下 LICENSE 和 SOURCE。下载必须直连。人形能 adopt 的就用原生 `character.exe`。

结果：游戏目录现有 10 个 GLB，外加 2 份 adopt 映射和 `MANIFEST.md`。动物 4 只：狗、渡鸦、猫、鼠。怪物 6 只：巨鼠、吸血蝙蝠、沼泽爬虫、森林怪物、狼人、石像鬼。Werewolf 和 Forest Monster 人形 adopt 成功。其余骨架不是人形，adopt 失败，但仍交出了能看见的 GLB。

没有用 Quaternius 动物或怪物。2026-12-31 打开 `https://quaternius.com/license.html`，正文是 QAL v1.0，写明可以用于游戏，但不能把资产本身再分发。本仓库要保存源文件，所以改用页面和目录都标 CC0 的 OpenGameArt / Grab3D 文件。

---

## 2. 磁盘上的文件

游戏目录：`C:\World\theword-git\view\assets\creatures\`

| 文件 | 角色 | 许可证 | 绑定 | 高度 | adopt |
| --- | --- | --- | --- | --- | --- |
| `Dog.glb` | 动物 | CC0，crownjoshua | 有骨架，无动作 | 文件 Y 5.14 m | 失败，缺人形四肢名 |
| `Raven.glb` | 动物，作乌鸦 | CC0，Teh_Bucket | 有骨架，fly / stand | 文件 Y 1.15 m | 失败 |
| `Cat.glb` | 动物 | CC0，Puffolotti | 无 | 文件 Y 2.34 m | 未跑，无骨架 |
| `Rat.glb` | 动物 | CC0，MELLE | 无 | 文件 Y 1.00 m | 未跑。一个文件里三只鼠 |
| `GiantRat.glb` | 怪物 | CC0，Tozan | 有骨架，Attack / Hit / Die / Walk / Run | 文件 Y 17.06 m | 失败，四足 |
| `VampireBat.glb` | 怪物 | CC0，Danimal | 有骨架，Attack / Die / Flying | 文件 Y 0.95 m，翼展 10.32 m | 失败。文件里有普通蝙蝠和霜蝠 |
| `SwampLimule.glb` | 怪物，爬虫 | CC0，Snabisch | 有骨架，Attack / Forward | 文件 Y 1.48 m，长 10.42 m | 未跑人形 adopt |
| `ForestMonster.glb` | 怪物，brute | 页面许可证栏 CC0 | 人形骨架，Attack / Walk / Idle / Dying | adopt 后 1.75 m | 成功，60 关节，6582 三角 |
| `Werewolf.glb` | 怪物 | CC0，Grab3D，AI 辅助 | 人形骨架，walk / run | 2.24 m | 成功，57 关节，297634 三角，三张 2048 图 |
| `Gargoyle.glb` | 怪物，静物 | CC0，Grab3D | 无 | 1.02 m | 未跑。三张 2048 JPEG |

映射：`Werewolf.map`、`ForestMonster.map`。
清单：`creatures\MANIFEST.md`。
adopt 日志：`packs\hires-creatures\adopt\`。

这些 GLB 都没有 Draco、meshopt、Basis。有贴图的不超过 2048。Cat 是 512。狗、渡鸦、鼠、巨鼠、森林怪物、沼泽爬虫没有内嵌图片，靠材质或顶点色。

源包目录：`oga-dog-jack-russell`、`oga-raven`、`oga-simple-cat`、`oga-rat-pack`、`oga-evil-giant-rat`、`oga-forest-monster`、`oga-vampire-bat`、`oga-swamp-limule`、`grab3d-gargoyle`、`grab3d-werewolf`。

---

## 3. 下载和许可

直连测过：jsDelivr、GitHub API、quaternius.com、opengameart.org、oosawak.github.io 都能连。GitHub raw 下渡鸦时连接被重置。jsDelivr 下 `raven_0.glb` 返回 403，改从 `https://oosawak.github.io/cc0-monsters/files/converted/raven-0/raven_0.glb` 拿到。

目录来源：`https://github.com/oosawak/cc0-monsters`，公开页 `https://oosawak.github.io/cc0-monsters/`。目录 README 写明收录前核对过 CC0。狗、猫、森林怪物的 OpenGameArt 页面当天也打开过，许可证栏是 CC0。

森林怪物页面有一条评论，说完整作品是 CC-BY-NC-SA，只有一部分可按 CC0 用。页面许可证栏仍是 CC0。这个疑点写进了该包的 `LICENSE.txt`。若以后要严格避开，可先不用 `ForestMonster.glb`。

狼人 LICENSE 写明 Meshy 辅助生成，再在 Blender 里清理。CC0 允许再分发，但要留下这句说明。

---

## 4. adopt

只用 `C:\World\bones-games-engine\build\character.exe`。没有跑浏览器 adopt。

- 狼人：成功。`hips = Hips`，`hand_r = RightHand`。手指按比例补上。脸不动。
- 森林怪物：成功。文件高 23.525，adopt 收成 1.75 m。网格 `Root` 没挂关节，被留下。
- 狗：失败。骨架是四足和 IK，没有人形前臂和手。
- 巨鼠：失败。程序建议保留自己的骨架和 14 段动作。
- 渡鸦：失败。
- 吸血蝙蝠：失败，贴图已经读到。

四足、鸟、蝙蝠以后应走自己的骨架和 clip，不要套人形 map。

---

## 5. 步行以后怎么加载

这次没有改步行代码。建议路径：

- 街上的动物：`creatures/Dog.glb`、`creatures/Raven.glb`、`creatures/Cat.glb`、`creatures/Rat.glb`
- 能打的怪物：`creatures/Werewolf.glb` 配 `Werewolf.map`；`creatures/ForestMonster.glb` 配 `ForestMonster.map`；`creatures/GiantRat.glb`；`creatures/VampireBat.glb`；`creatures/SwampLimule.glb`
- 静物威胁：`creatures/Gargoyle.glb`

狗、渡鸦、猫、鼠、巨鼠、蝙蝠的文件尺寸不是成人身边的真实尺寸，加载后要缩放。森林怪物 adopt 已经收到 1.75 m。狼人 2.24 m，接近成人。

没有子角色。没有把这些文件同步到 Bones 步行副本，因为步行还没引用它们，而且这次不许重编 exe。

---

## 6. 仍开放

- 狗没有贴图，也没有动作。
- 猫只有 114 三角，精度低于狗和渡鸦。
- 巨鼠、森林怪物、沼泽爬虫没有内嵌贴图。
- 狼人 29 万三角，比当前人物重。
- 森林怪物许可证评论还没向作者再核一次。
- Quaternius 动物包质量更高，但当前 QAL 不许把资产本身放进可再分发的仓库。
- 步行还没有加载这些生物。
