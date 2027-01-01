# 回顾报告：只读查看器架构与引擎外原生探针

报告编号：`bedc1b8e`  
重写日期：2026-12-31  
上一份报告：`C:\World\theword-git\docs\reports\bedc1b8e.md`（2026-12-30 18:32:59）  
工作流：只读 Bones 世界查看器架构；在引擎目录外做 Windows 原生 GLB/FBX 加载探针。探针没有接入 `theword_view`。

## 写稿前再读磁盘

2026-12-31 凌晨重读磁盘。**上一份报告写完之后，本工作流没有再改查看器，也没有再改探针。**

核对结果：

| 路径 | 时间戳 | 含义 |
| --- | --- | --- |
| `C:\World\theword-git\view\probe\probe.blood` | 2026-12-30 15:29:25 | 仍是 knight.fbx + alien.glb 那一版 |
| `C:\World\theword-git\view\probe\assets\world.scene` | 2026-12-30 15:29:20 | 场景未再改 |
| `C:\World\theword-git\view\probe\build\probe.exe` | 2026-12-30 15:29:41 | 未重编 |
| `C:\World\theword-git\view\probe\build\probe.png` | 2026-12-30 15:30:00 | 仍是骑士 + 外星人那张图 |
| `C:\World\theword-git\docs\reports\bedc1b8e.md` | 2026-12-30 18:32:59 | 上一份回顾 |
| `C:\World\theword-git\view\theword_view.blood` | 2026-12-30 18:02:24 | 别人后续改过正式观察者 |
| `C:\World\theword-git\view\load.blood` | 2026-12-30 18:02:42 | 别人后续改过加载器 |
| `C:\World\theword-git\view\README.md` | 2026-12-30 18:37:37 | 别人后续改过说明 |

探针截图仍显示左侧 `knight.fbx`、右侧 `alien.glb`。`theword_view.blood` 与 `load.blood` 里没有 `probe`、`knight.fbx`、`alien.glb`。正式观察者后来自己引用了 `assets/kenney/.../*.glb`，那是其他工作流，不是把本探针接进去。

本重写只新增本文件。没有改 `view/`、Bones、上一份报告，没有提交 git，没有跑浏览器。

---

## 1. 分到的任务

本工作流的实现任务都发生在 2026-12-30。引擎在仓库外：`C:\World\bones-games-engine`。世界真源在 `C:\World\theword-git`。

### 1.1 摸清 Bones，给出只读查看器架构

只读探索引擎，回答：

1. 如何在不改引擎内部的前提下新建游戏。
2. 场景、地点、角色/人形、HUD 如何声明。
3. 游戏能否在运行时加载外部 JSON/JSONL。
4. residents 能否由外部状态驱动，而不成为模拟权威。
5. 本机 Windows 构建/运行命令。
6. 俯视或第三人称查看器最少需要哪些文件。
7. 有没有现成样例从数据文件加载世界。

要求给出路径、命令、推荐架构。不改文件。

### 1.2 原生 Windows 探针：外部地点模型

弄清并原型验证：原生 Windows Bones 游戏如何为两个设定加载外部 `.glb` / `.gltf`。

约束：不改 `view/theword_view.blood`、`view/load.blood`、引擎内部；仅 Windows 原生；不用浏览器 / WASM / Playwright；不提交；不拉子代理；只写 `view/probe/`；游戏若能住在引擎外就这样做；优先读本地已有 glb；能编原生 exe 就编，并用 `BONES_HEADLESS` / `BONES_SHOT` 截图。

工具链：Blood 0.0.26、`BLOOD_STD_STORE`、MSYS2 Clang 23.1.8、`SDL3.dll` 放在 exe 旁。

### 1.3 换掉弱替身

已接受的探针用 `tile.glb` 和 `alien.glb`，两者都是弱设定替身。要求只改 `view/probe/`：黑暗奇幻若原生能加载，改用 `knight.fbx`；废土没有更好本地网格时保留 `alien.glb`；同一条原生路径重编、重截。

### 1.4 回顾

先写 `docs/reports/bedc1b8e.md`。本次按新路径重写，并补上引擎外游戏的规则。上一份报告之后本工作流没有新的查看器/探针实现。

---

## 2. 实际做完的事，带路径和命令

### 2.1 架构探索（只读）

读过：`AGENTS.md`、`docs/WINDOWS.md`、`docs/FIRST_GAME.md`、`docs/RECIPES.md`、`docs/RESIDENTS.md`、`engine/kit/README.md`、`engine/scene/README.md`、`engine/residents/README.md`、`engine/gltf/README.md`、`engine/asset/README.md`、`engine/plat/plat.blood`，以及 `games/starter`、`start_world`、`start_top`、`start_third`、`scene_view`、`gltf_demo`。

当时结论：

- 新游戏默认在引擎 `games/NAME`。也可以住在引擎外的独立文件夹。PowerShell 必须 `node tools/bones ...`。
- 世界是 `assets/*.scene`。`kit.Level.open` + `level.follow`。地点是 `entity NAME at=x,y,z`。
- 只读查看器应用 `kit.Actor` + `Actor.settle` 摆外部状态，不要让 `kit.Hero` 物理当权威。
- HUD 在 `k.show()` 之前画。
- 运行时读文件：`plat.Plat.file_*` 或 `asset.Store`；JSON 用 `std.json`。浏览器没有任意磁盘路径。
- residents 会自己做决定，只读查看外部模拟时不要用。
- 没有现成样例从 JSON/JSONL 加载 3D 世界。kit 游戏读 `.scene`；`show_sprites` 读 2D 文件。
- 推荐架构：外部模拟写快照，Bones 只画。

第一次摸环境时，当前 shell 的 PATH 里没有 `blood`/`clang`。后来探针任务里，用户环境已具备 Blood 0.0.26、MSYS2 Clang 23.1.8、MSVC 头文件与库。见 `docs/BONES_WINDOWS_TOOLCHAIN.md`。

### 2.2 第一次原生 GLB 探针

当时：活的 `bones-games-engine` 里没有 `.glb`。样例在 `C:\World\bones-games-engine-files\games\gltf_demo\assets\`。设定包后来在 `view/assets/packs/found/models/`。

在 `C:\World\theword-git\view\probe\` 写下微型 kit 游戏：

| 文件 | 作用 |
| --- | --- |
| `workspace.blood` | 标明引擎路径；游戏住在引擎外 |
| `package.blood` | 包名 `probe` |
| `probe.blood` | 打开场景、检查 `level.model`、飞相机、HUD |
| `start.blood` | 原生 `main` |
| `assets/world.scene` | 两个设定实体 |
| `README.md` | 加载方式与命令 |

构建：

```powershell
$env:Path = "C:\Users\12257\.blood\toolchains\v0.0.26\bin;C:\msys64\ucrt64\bin;C:\Program Files\nodejs;C:\Program Files\Git\cmd;C:\Program Files\Git\usr\bin;$env:Path"
$env:BLOOD_CC = "C:\msys64\ucrt64\bin\clang.exe"
$env:BLOOD_STD_STORE = "C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store"
$env:INCLUDE = "<用户环境 MSVC/SDK include>"
$env:LIB = "<用户环境 MSVC/SDK lib>"
$env:BLOOD_CACHE_MAX_GB = "40"
cd C:\World\theword-git\view\probe
node C:\World\bones-games-engine\tools\bones check probe
node C:\World\bones-games-engine\tools\bones build probe
```

`tools/bones` 发现游戏在引擎外后，在 `%USERPROFILE%\.cache\bones\place\` 做联接工作区。check 通过。build 产出 `build/agent/main/bin/probe.exe`。拷到 `view/probe/build/probe.exe`，旁边放 `SDL3.dll`。

截图：

```powershell
$env:BONES_HEADLESS = "1"
$env:BONES_FRAMES = "90"
$env:BONES_SHOT = "C:\World\theword-git\view\probe\build\probe.png"
$env:BONES_ASSETS = "C:\World\theword-git\view\probe\assets"
.\build\probe.exe
```

第一次日志：`probe: both place models loaded`。第一张图几乎只有草地：模型已加载，但相机按整片地形后退，Kenney 网格只有约 1 m。缩小地形、拉近相机、必要时加 `size=` 之后，才看见 `tile.glb` 和 `alien.glb`。该阶段被接受，同时认定这两块是弱替身。

### 2.3 换成 knight.fbx

黑暗奇幻改用：

- 源：`C:\World\theword-git\view\assets\packs\found\models\dark-fantasy\knight.fbx`
- 目标：`C:\World\theword-git\view\probe\assets\knight.fbx`
- 贴图：`C:\World\bones-games-engine\games\recipes\knight.png` → `view/probe/assets/knight.png`

废土保留 `alien.glb`。当时 found 包里没有更好的废土网格。

```powershell
node C:\World\bones-games-engine\tools\bones assets info assets/knight.fbx
node C:\World\bones-games-engine\tools\bones assets check assets/knight.fbx
```

FBX 格式正确、形状健全，约 0.81×1.87×1.11 m，有 skeleton 与剪辑。工具仍警告找不到旁边的 `knight.png`。游戏运行时贴图生效。

当前场景：

```text
entity dark_fantasy at=-2.2,0,0 yaw=20
  model file=knight.fbx
  place on ground
entity wasteland at=2.4,0,0 yaw=-20
  model file=alien.glb size=3,3,3
  place on ground
```

重编重截日志：

```text
probe: both place models loaded
probe: knight.fbx loaded
```

2026-12-31 再读：exe 与 png 仍是 12-30 15:29 / 15:30 那一版。截图仍可见骑士和外星人。

### 2.4 没做的接线

本工作流没有改 `theword_view.blood`、`load.blood`、引擎内部。探针始终独立。正式观察者后来能按设定打开 `world_darkfantasy.scene` / `world_wasteland.scene` 并引用 Kenney GLB，那是后续别人把已验证的 `model file=` 路径用到正式画面层。

---

## 3. 引擎外游戏的规则

这些规则来自 Bones 文档、`tools/agent/place.mjs`、`tools/agent/outside/AGENTS.md`，以及本探针的实际编译。后面大型任务若把游戏放在引擎目录外，按这些做。

1. **引擎只读。** 独立游戏可以住在任何文件夹。引擎在另一处，只读不改。本项目引擎是 `C:\World\bones-games-engine`，游戏/探针在 `C:\World\theword-git\view\...`。

2. **游戏文件夹要有 `package.blood`。** 包名用小写字母、数字、下划线，且以字母开头。`namespace` 与包名一致。

3. **包名不得与引擎里已有的 `games/`、`engine/`、`organs/` 重名。** `place.mjs` 会拒绝。所以探针叫 `probe`，不叫 `theword_view`。

4. **Blood 本身不接受工作区外的包。** 引擎根目录的 `workspace.blood` 成员是 `games/*` 等。在引擎根目录裸跑 `blood build probe.main` 看不见 `view/probe`。

5. **必须用引擎的 `tools/bones`，并写全路径。** PowerShell 不能直接执行该脚本：`node C:\World\bones-games-engine\tools\bones check probe`。站在游戏文件夹里，游戏名可以省略。

6. **`tools/bones` 会建 place 缓存工作区。** 位置类似 `%USERPROFILE%\.cache\bones\place\<hash>\`。它把引擎目录联接进去，并把本游戏联接成 `games/NAME`。Blood 在这个缓存工作区里编译。Windows 上目录用 junction；文件不能 junction 时就复制。

7. **写出只进游戏自己的 `build/` 和用户缓存。** 不要往引擎 `games/` 里手写一份副本，除非另有同步约定。正式观察者后来被同步到 `bones-games-engine\games\theword_view`，那是另一条交付路径，不是本探针用的路径。

8. **`KitDesc.assets` 在 place 工作区里按 `games/NAME/assets` 写。** 探针写的是 `assets: "games/probe/assets"`。直接跑拷出来的 exe 时，再用 `BONES_ASSETS` 指到真实资产目录。

9. **`workspace.blood` 第一行注释写引擎路径，给人看。** 真正让工具找到引擎的，是调用引擎那份 `tools/bones` 的全路径，不是游戏自己的 workspace 去引用引擎包。

10. **从 `assets/` 子目录跑 `tools/bones assets check` 会找错工作区。** 要在游戏根目录跑，或给工具它认识的路径。

11. **Windows 上 tools 的 `go` / `playtest` / `screenshot` 默认走浏览器构建**，因为原生游戏的工具链接是 Unix socket。本项目验收要 Windows `.exe`，所以用 `bones build` 出原生程序，再用 `BONES_HEADLESS` / `BONES_SHOT` 自己跑，不用 Playwright。

12. **`SDL3.dll` 必须在 exe 旁边。** 源文件在 `engine/plat/third_party/sdl3/windows/lib/SDL3.dll`。

13. **场景模型文件放进该游戏的 `assets/`。** `model file=knight.fbx` 相对资产根。FBX 若引用贴图，图片放在模型旁边。子目录可以，正式观察者后来用了 `kenney/darkfantasy/...glb`。

14. **不要把独立游戏嵌进另一个已有 `package.blood` 的游戏文件夹。** `place.mjs` 会拒绝。探针与 `view/` 正式查看器是分开的文件夹，就是这个原因。

---

## 4. 遇到的问题

1. 第一次摸环境时，当前 shell 没有 `blood`/`clang`，`INCLUDE`/`LIB` 为空。
2. PowerShell 不能直接跑 `tools/bones`。
3. 引擎检出里没有 GLB。
4. 游戏默认在引擎 `games/`；独立文件夹必须走 place 缓存。
5. 模型加载成功不等于画面看得见。第一张探针图几乎是空草地。
6. `tools/bones build` 会留下 web/wasm 缓存。任务要求原生，没有用这些产物验收。
7. `knight.fbx` 的 `assets check` 一直警告缺 `knight.png`，尽管文件已在旁边，游戏截图里骑士有颜色。
8. 探针早期中文 HUD 缺字体，变成方框。
9. 设定名一度和测试夹具里的「茶馆」「码头」混在一起。真正的两个设定是 dark-fantasy 与 wasteland。
10. `package.blood` 注释仍写 “two external .glb models”，黑暗奇幻后来已换成 FBX。上一份报告之后本工作流没有再改探针，所以这行注释还在。

---

## 5. 如何解决，或为什么仍开放

| 问题 | 处理 | 状态 |
| --- | --- | --- |
| PATH / 环境变量 | 构建命令里显式设置 Blood、Clang、`BLOOD_CC`、`BLOOD_STD_STORE`、`INCLUDE`/`LIB` | 已解决 |
| PowerShell 跑 bones | 一律 `node ...\tools\bones` | 已解决 |
| 引擎内无 GLB | 从 `bones-games-engine-files` 和 `view/assets/packs/found` 复制进 probe | 已解决 |
| 游戏在引擎外 | 用 `tools/bones` 建 place 工作区 | 已解决，并写成第 3 节规则 |
| 加载了但看不见 | 固定近处飞相机，缩小地形，必要时 `size=` | 已解决 |
| 构建带出 web 产物 | 验收只看原生 exe 与无窗口截图 | 验收已满足；缓存仍留在 `probe/build` |
| knight.png 警告 | 以游戏日志和截图为准 | 游戏侧已加载；check 警告仍开放 |
| 中文 HUD 豆腐块 | 探针改用 ASCII | 探针已解决 |
| 设定名 | 改用 dark-fantasy / wasteland | 已解决 |
| package 注释过时 | 报告之后未再改 probe | 仍开放，仅注释 |

`assets check` 的贴图警告没有继续挖。可能是工具从 place 工作区解析相对路径，或 FBX 内部路径与“beside the model”不一致。对“原生能否加载 knight.fbx”，结论仍是能。

---

## 6. 未完成项

1. 探针没有接入 `theword_view`。这是任务边界。
2. 没有把 JSON/JSONL 运行快照接到探针。
3. 没有用 residents 驱动人物。结论是只读查看器不该用。
4. 本工作流结束时，废土仍用 `alien.glb`。后来磁盘上已有大量 Kenney 废土套件，那是别人的后续工作。
5. `knight.fbx` 的 `assets check` 贴图警告未消除。
6. 没有在 Windows 窗口里交互试玩探针。验收是无窗口截图。
7. 没有清理 `view/probe/build` 的 web 缓存，也没有删早期试验用的 `walker.glb` / `swatches.glb` / `tile.glb`。
8. 没有提交 git。
9. 上一份报告之后，本工作流没有继续做查看器或探针。正式观察者在 18:02 之后的改动不属于本路。

---

## 7. 做游戏/工程的经验

1. 先证明加载路径，再铺内容。两个模型、一行 `model file=`、一行 `level.model`、一张图。
2. 日志通过不等于画面通过。必须打开 PNG。
3. Windows 上把工具链写进命令，不要假设 shell 已继承用户环境。
4. 游戏可以住在引擎外，但编译入口必须走 `tools/bones`。规则见第 3 节。
5. 外部模型进 kit 场景的最短路径：文件进 `assets/`，场景写 `model file=`。
6. 只读查看器不要当模拟器。外部运行是权威。
7. 两个设定尽早用设定自己的名字和资产。弱替身只能证明管道。
8. 验收命令要和产品形态一致。本项目要 Windows exe，不用浏览器图代替。
9. 并行任务守住只写范围。探针任务禁止改正式 `theword_view`。
10. 工具警告和游戏事实可能不一致。以目标运行路径的日志和画面为准。
11. 先读磁盘再下结论。正式查看器后来比探针走得远，回顾必须分开写。
12. 原生首次启动会编译着色器，截图要留足帧数和时间。
13. 独立游戏的包名、文件夹、`KitDesc.assets`、`BONES_ASSETS` 四处要一起核对，否则会出现“编过了但运行时找不到模型”。

---

## 8. 是否撞到额度或中断

没有撞到额度，也没有中途被掐断到无法交差。

三段实现都跑完：架构探索、原生 GLB 探针、`knight.fbx` 换模与重截。过程中有返工（相机太远、弱替身、设定名），都在 2026-12-30 下午做完。

上一份报告写于 2026-12-30 傍晚。之后到 2026-12-31 写本重写为止，本工作流没有新的查看器或探针实现。本次只新增本文件。
