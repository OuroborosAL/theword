# 回顾报告：只读 Bones 画面层架构与原生 GLB/FBX 探针

报告编号：`bedc1b8e`  
日期：2026-12-30  
工作流：只读 Bones 世界查看器架构；在引擎目录外做 Windows 原生 GLB/FBX 加载探针。探针没有接入 `theword_view`。

写这份报告前重新读了磁盘。探针现状仍是：`knight.fbx` + `alien.glb`，`probe.exe` 与 `probe.png` 时间戳为 2026-12-30 下午。`view/theword_view.blood` 现已按设定打开 `world_darkfantasy` / `world_wasteland`，场景里已有大量 Kenney GLB；那是后续别人的工作，不是本工作流接入的。

---

## 1. 你被分到的任务

本工作流先后有四段任务，都围绕 theword 的只读画面层，引擎在仓库外：`C:\World\bones-games-engine`。

### 1.1 摸清 Bones，给出只读查看器架构

探索 `C:\World\bones-games-engine`，回答：

1. 如何在不改引擎内部的前提下，在 `games/` 下新建游戏。
2. 场景、地点、角色/人形、HUD/文字叠层如何声明。
3. 游戏能否在运行时加载外部 JSON/JSONL（文件 IO API）。
4. residents 如何工作，能否由外部状态驱动而不成为模拟权威。
5. 本机可用的 Windows 构建/运行命令（`docs/WINDOWS.md`、`tools/bones`）。
6. 俯视或第三人称查看器最少需要哪些文件。
7. 有没有现成样例从数据文件加载世界。

要求：给出具体路径、命令行、推荐的最小查看器架构。不改文件。

### 1.2 原生 Windows 探针：外部 GLB 地点模型

弄清并原型验证：原生 Windows Bones 游戏如何为两个设定加载外部 `.glb` / `.gltf` 地点模型。

约束：

- 不改 `view/theword_view.blood`、`view/load.blood`、Bones 引擎内部。
- 仅 Windows 原生。不用浏览器 / WASM / Playwright。
- 不提交。不拉子代理。
- 只写 `C:\World\theword-git\view\probe\`。
- 若 Bones 允许游戏住在引擎目录外，就做微型原生探针；否则写清所需文件。
- 优先读 `bones-games-engine` 或 `view/assets` 下已有的本地 glb。
- 能用现有 Windows 工具链编出原生 `.exe` 就编，并用 `BONES_HEADLESS` / `BONES_SHOT` 截图。

工具链指定：Blood `C:\Users\12257\.blood\toolchains\v0.0.26\bin\blood.exe`，`BLOOD_STD_STORE=C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store`，Clang `C:\msys64\ucrt64\bin\clang.exe`，`SDL3.dll` 放在 exe 旁。

### 1.3 换掉弱替身模型

已接受的探针用 `tile.glb` 和 `alien.glb`，两者都是弱设定替身。要求：

- 只改 `view/probe/`。
- 若原生能加载，黑暗奇幻改用 `C:\World\theword-git\view\assets\packs\found\models\dark-fantasy\knight.fbx`。
- 废土仍保留一个模型；没有更好的本地网格时，`alien.glb` 可以留下。
- 用同一条原生 Windows 路径重编 `probe.exe`，再用 `BONES_HEADLESS` / `BONES_SHOT` 重截 `probe.png`。
- 返回 `knight.fbx` 是否加载成功，以及新截图路径。

### 1.4 本回顾报告

只写 `C:\World\theword-git\docs\reports\bedc1b8e.md`。不改其他文件。不跑浏览器/WASM。不提交 git。

---

## 2. 实际做完的事，带路径和命令

### 2.1 架构探索（只读，未改引擎）

读过的关键文档与样例：

- `C:\World\bones-games-engine\AGENTS.md`
- `C:\World\bones-games-engine\docs\WINDOWS.md`
- `C:\World\bones-games-engine\docs\FIRST_GAME.md`
- `C:\World\bones-games-engine\docs\RECIPES.md`
- `C:\World\bones-games-engine\docs\RESIDENTS.md`
- `C:\World\bones-games-engine\engine\kit\README.md`
- `C:\World\bones-games-engine\engine\scene\README.md`
- `C:\World\bones-games-engine\engine\residents\README.md`
- `C:\World\bones-games-engine\engine\worlds\README.md`
- `C:\World\bones-games-engine\engine\gltf\README.md`
- `C:\World\bones-games-engine\engine\asset\README.md`
- `C:\World\bones-games-engine\engine\plat\plat.blood`
- `C:\World\bones-games-engine\games\starter\`、`games\start_world\`、`games\start_top\`、`games\start_third\`、`games\scene_view\`、`games\gltf_demo\`

当时给出的结论（摘要）：

- 新游戏用 `node tools/bones new NAME --kind top|third --empty`，文件落在 `games/NAME`，或引擎旁的独立文件夹。PowerShell 不能直接跑 `tools/bones`，要 `node tools/bones ...`。
- 世界是 `assets/*.scene` 文本。`kit.Level.open(k, "world")`，`level.follow` 跟随文件。地点是 `entity NAME at=x,y,z`。
- 角色：场景里 `npc who=...`；玩家用 `kit.Hero`；只读查看器应使用 `kit.Actor` + `Actor.settle`，不要让物理英雄当权威。
- HUD：`k.ui.open` / `scene_text` / `k.caption` / `k.says_at`，在 `k.show()` 之前。
- 运行时读文件：`plat.Plat.file_open` / `file_read` / `file_time`，或 `asset.Store`。JSON 用 Blood 的 `std.json`。浏览器没有任意磁盘路径。
- residents 会自己按习惯做决定，世界再执行。只读查看外部模拟时不应使用 residents。
- 没有现成样例从 JSON/JSONL 加载 3D 世界。最接近的是 kit 游戏读 `.scene`，以及 `games/show_sprites` 读 TMX/aseprite/JSON 图集。
- 推荐架构：外部模拟写快照；Bones 只画。静态地在 `.scene`，人物用 Actor 木偶，HUD 只显示快照字段。

第一次摸工具链时，当前 shell 的 PATH 里没有 `blood`/`clang`，`npm ci` 和 `fetch-native` 也还没做。后来的探针任务里，用户环境已经具备 Blood 0.0.26、MSYS2 Clang 23.1.8、MSVC 头文件与库。`docs/BONES_WINDOWS_TOOLCHAIN.md` 记录了这套环境。

### 2.2 第一次原生 GLB 探针

当时磁盘上：

- `C:\World\bones-games-engine` 内没有 `.glb`。
- `view/assets` 起初也没有 glb；后来在 `view/assets/packs/found/models/` 找到本地副本。
- 引擎旁 `C:\World\bones-games-engine-files\games\gltf_demo\assets\` 有 `walker.glb`、`swatches.glb`。

先用 `tile.glb` / `walker.glb` / `swatches.glb` 做加载试验，再换成设定相关网格。

在 `C:\World\theword-git\view\probe\` 写下微型 kit 游戏：

| 文件 | 作用 |
| --- | --- |
| `workspace.blood` | 标明引擎在 `C:\World\bones-games-engine`；游戏可住在引擎外 |
| `package.blood` | 包名 `probe`，依赖 kit / gltf / asset 等 |
| `probe.blood` | 打开场景、检查 `level.model(...)`、飞相机、HUD |
| `start.blood` | 原生 `main` 与浏览器导出（本任务只跑原生） |
| `assets/world.scene` | 两个设定实体，`model file=...` |
| `README.md` | 加载方式与构建命令 |

构建命令（在探针目录）：

```powershell
$env:Path = "C:\Users\12257\.blood\toolchains\v0.0.26\bin;C:\msys64\ucrt64\bin;C:\Program Files\nodejs;C:\Program Files\Git\cmd;C:\Program Files\Git\usr\bin;$env:Path"
$env:BLOOD_CC = "C:\msys64\ucrt64\bin\clang.exe"
$env:BLOOD_STD_STORE = "C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store"
$env:INCLUDE = "<用户环境里的 MSVC/SDK include>"
$env:LIB = "<用户环境里的 MSVC/SDK lib>"
$env:BLOOD_CACHE_MAX_GB = "40"
cd C:\World\theword-git\view\probe
node C:\World\bones-games-engine\tools\bones check probe
node C:\World\bones-games-engine\tools\bones build probe
```

`tools/bones` 发现游戏在引擎外后，会在 `%USERPROFILE%\.cache\bones\place\` 做联接工作区。`blood check probe` 通过。`bones build probe` 产出 `build/agent/main/bin/probe.exe`。把 exe 拷到 `view/probe/build/probe.exe`，并把 `SDL3.dll` 放旁边。

截图命令：

```powershell
$env:BONES_HEADLESS = "1"
$env:BONES_FRAMES = "90"
$env:BONES_SHOT = "C:\World\theword-git\view\probe\build\probe.png"
$env:BONES_ASSETS = "C:\World\theword-git\view\probe\assets"
.\build\probe.exe
```

第一次成功日志：`probe: both place models loaded`，场景 `6 things, 6 built`。但第一张图几乎只有草地：模型已加载，相机却按整片地形后退，Kenney 网格本身又很小（`tile.glb` 约 1.0×0.2×1.0 m，`alien.glb` 约 0.48×0.84×0.33 m），画面上只剩小点。随后缩小地形、拉近相机、给模型加 `size=`，第二张图才看见 `tile.glb` 和 `alien.glb`。

该阶段被接受：原生探针加载了两个 GLB 并写出 `probe.png`。同时明确：这两块网格只是弱设定替身。

### 2.3 换成 knight.fbx

按任务把黑暗奇幻换成 `knight.fbx`。废土没有更好的本地网格，保留 `alien.glb`。

复制（只写入 probe）：

- 源：`C:\World\theword-git\view\assets\packs\found\models\dark-fantasy\knight.fbx`
- 目标：`C:\World\theword-git\view\probe\assets\knight.fbx`
- 贴图：`C:\World\bones-games-engine\games\recipes\knight.png` → `view/probe/assets/knight.png`（FBX 引用这张图）

检查：

```powershell
node C:\World\bones-games-engine\tools\bones assets info assets/knight.fbx
node C:\World\bones-games-engine\tools\bones assets check assets/knight.fbx
```

结果：格式正确、形状健全；360 三角面；尺寸约 0.81×1.87×1.11 m；有 skeleton 与 `march` / `guard` 剪辑。工具仍警告找不到旁边的 `knight.png`（见第 3 节）。游戏运行时贴图实际生效，截图里骑士有颜色。

场景现为：

```text
entity dark_fantasy at=-2.2,0,0 yaw=20
  model file=knight.fbx
  place on ground
entity wasteland at=2.4,0,0 yaw=-20
  model file=alien.glb size=3,3,3
  place on ground
```

`probe.blood` 用 `g.level.model("knight.fbx")` 与 `g.level.model("alien.glb")` 判断是否加载。

重编并截图后的日志：

```text
level: 6 things, 6 built, 21 ms (ground 17, models 1, things 0, ways 1)
probe: both place models loaded
probe: knight.fbx loaded
```

当前磁盘核对：

- `C:\World\theword-git\view\probe\build\probe.exe`（25,774,592 字节，2026-12-30 15:29:41）
- `C:\World\theword-git\view\probe\build\probe.png`（1,532,008 字节，2026-12-30 15:30:00）
- 截图可见左侧骑士、右侧外星人，HUD 写着 `dark-fantasy knight.fbx` 与 `wasteland alien.glb`

### 2.4 明确没做的接线

探针始终独立。没有改：

- `C:\World\theword-git\view\theword_view.blood`
- `C:\World\theword-git\view\load.blood`
- Bones 引擎内部

写本报告时再读磁盘：`theword_view` 已能按 `THEWORD_SETTING` / 运行文件打开 `world_darkfantasy.scene` 与 `world_wasteland.scene`，场景里已引用 `assets/kenney/.../*.glb`。那是后续工作流把“场景 `model file=`”这条已验证路径用到正式画面层，不是把 `view/probe` 接进去。

---

## 3. 遇到的问题

1. **第一次摸环境时工具链不在当前 shell PATH。** `blood`、`clang` 找不到；`INCLUDE`/`LIB` 为空；引擎还没有 `node_modules` 和 native 库。后来用户环境变量已指向 Blood 0.0.26 与 MSYS2 Clang 23.1.8。

2. **PowerShell 不能直接执行 `tools/bones`。** 必须 `node C:\World\bones-games-engine\tools\bones ...`。

3. **引擎检出里没有 GLB。** 活的 `bones-games-engine` 工作区 glob 不到 `.glb`。样例模型在 `bones-games-engine-files`，设定包后来出现在 `view/assets/packs/found/`。

4. **游戏默认应在引擎 `games/` 下。** Blood 工作区成员是 `games/*`。独立文件夹要靠 `tools/bones` 的 place 缓存联接。裸的 `blood build probe.main` 在引擎根目录看不见 `view/probe`。

5. **模型加载成功不等于画面里看得见。** 日志写 `both place models loaded`，第一张图仍是空草地。原因叠加：飞相机默认朝向不对；`stand_back` 按整片地形包围盒后退；Kenney 模型只有约 1 m。

6. **`tools/bones build` 会顺带留下 web/wasm 缓存。** 任务要求原生、不要 Playwright。构建本身仍写出了 `build/web` 与 `studio.wasm`。没有跑浏览器，也没有用 Playwright 截图。

7. **`knight.fbx` 缺贴图警告。** `assets check` / `assets info` 一直说 `knight.png` 不在模型旁边。文件其实已拷到 `view/probe/assets/knight.png`（125 字节，与引擎 `games/recipes/knight.png` 哈希相同）。从 `assets/` 子目录跑 `tools/bones` 时，工作区路径也不对，会报找不到 `knight.fbx`。

8. **中文 HUD 缺字体时会变成方框。** 第一次探针 HUD 用了「茶馆」「码头」，截图里是豆腐块。后来改成 ASCII 标签。

9. **设定名一度理解偏了。** 早期查看器测试数据里的地点是「茶馆」「码头」。两个画面设定实际是 **dark-fantasy**（黑暗奇幻中世纪）和 **wasteland**（高科技都市废土末日），见 `view/assets/packs/found/INDEX.md`。

10. **`package.blood` 注释仍写 “two external .glb models”。** 后来黑暗奇幻已换成 FBX，注释没改。本报告任务禁止改 probe 以外的文件；写报告时也不许再改 probe。这是遗留的文字不一致，不影响加载。

---

## 4. 如何解决，或为什么仍开放

| 问题 | 处理 | 状态 |
| --- | --- | --- |
| PATH / 环境变量 | 在探针构建命令里显式设置 Blood、Clang、`BLOOD_CC`、`BLOOD_STD_STORE`、用户级 `INCLUDE`/`LIB` | 已解决，探针编过 |
| PowerShell 跑 bones | 一律 `node ...\tools\bones` | 已解决 |
| 引擎内无 GLB | 从 `bones-games-engine-files` 和 `view/assets/packs/found` 复制到 `view/probe/assets` | 已解决 |
| 游戏在引擎外 | 用 `tools/bones`，让它建 place 缓存工作区；不要假设引擎根目录的 `blood` 能直接看见 probe | 已解决 |
| 加载了但看不见 | 固定近处飞相机；缩小地形；必要时 `size=` | 已解决，最终截图可见 |
| 构建带出 web 产物 | 验收只看原生 exe + `BONES_HEADLESS`/`BONES_SHOT`；不启动浏览器 | 验收路径已满足；web 缓存仍留在 `probe/build` |
| knight.png 警告 | 把 png 放到 fbx 旁边；以游戏日志和截图为准 | 游戏侧已加载并上色；`assets check` 警告仍在，原因未完全查清，仍开放 |
| 中文 HUD 豆腐块 | 探针改用 ASCII | 探针已解决；正式查看器后来自备 `zh.ttf` 与 `strings.zh.txt`，那不是本工作流做的 |
| 设定名 | 改用 dark-fantasy / wasteland | 已解决 |
| package 注释过时 | 未再改 probe | 仍开放，仅注释 |

`assets check` 找不到已存在的 `knight.png`，可能是工具从引擎/place 工作区解析相对路径，或 FBX 内部路径与“beside the model”的查找规则不一致。游戏进程用 `BONES_ASSETS=...\view\probe\assets` 时贴图生效，所以对“原生能否加载 knight.fbx”这个问题，结论仍是能加载。要把 check 警告消掉，需要单独查 `tools/bones assets check` 的路径解析，本工作流没有继续挖。

---

## 5. 未完成项

1. **探针没有接入 `theword_view`。** 这是任务边界，不是漏做。正式画面层后来自己引用了 Kenney GLB，但 `view/probe` 仍是独立试验田。
2. **没有把 JSON/JSONL 运行快照接到探针。** 架构阶段说明了读法；探针只验证模型加载。
3. **没有用 residents 驱动人物。** 结论是只读查看器不该用。
4. **废土没有换成更贴设定的本地网格。** 当时 `found` 包里废土可用网格主要是 `alien.glb`。后来磁盘上已有大量 Kenney 废土套件，但那是后续工作，本工作流结束时按任务保留了 alien。
5. **`knight.fbx` 的 `assets check` 贴图警告未消除。**
6. **没有在 Windows 窗口里交互试玩探针。** 验收是无窗口截图。Bones 文档也写了 Windows 上 tools 的 Unix socket 限制；本任务不要求窗口验收。
7. **没有清理 `view/probe/build` 里的 web/wasm 缓存和早期试验用的 `walker.glb` / `swatches.glb` / `tile.glb`。**
8. **没有把探针编进 `games/theword_view`，也没有提交 git。**

---

## 6. 做游戏/工程的经验，给后面真正大型任务用

1. **先证明加载路径，再铺内容。** 大型场景一次塞几十个 GLB 之前，先用两个模型做最小原生探针：场景一行 `model file=`，日志一行 `level.model`，再截一张图。加载失败和“加载了但看不见”是两类 bug。

2. **日志通过不等于画面通过。** `both place models loaded` 之后仍要打开 PNG。相机、尺度、地形包围盒会把已加载模型缩成看不见的点。

3. **Windows 上把工具链写进命令，不要假设当前 shell 已继承用户环境。** Blood、Clang、`INCLUDE`、`LIB`、`BLOOD_STD_STORE` 缺一项就会在链接阶段失败。PowerShell 用 `node tools/bones`。

4. **游戏可以住在引擎外，但编译入口必须走 `tools/bones`。** Blood 工作区不接受引擎外的包路径。独立游戏要有 `package.blood`，由 bones 工具做 place 联接。

5. **外部模型进 kit 场景的最短路径是：文件放进 `assets/`，场景写 `model file=NAME.glb`（或 `.fbx`）。** `kit.Level` 负责读、转朝向、绘制。运行时动态加载才需要 `asset.Store`。FBX 若引用贴图，把图片放在模型旁边。

6. **只读查看器不要当模拟器。** 外部 theword 运行是权威。Bones 读 JSON/JSONL/场景，用 Actor 摆姿势。residents 会自己做决定，不适合当显示器。

7. **两个设定要尽早用设定自己的名字和资产。** 不要用测试夹具里的地点名代替 dark-fantasy / wasteland。弱替身（tile、alien、swatches）只能证明管道，不能证明画面设定成立。

8. **验收命令要和产品形态一致。** 本项目要 Windows `.exe`。用 `BONES_HEADLESS` + `BONES_SHOT`，不要用 Playwright 或浏览器图代替原生截图。`SDL3.dll` 必须在 exe 旁。

9. **改查看器时守住只写范围。** 探针任务明确禁止改 `theword_view.blood` / `load.blood`。大型任务里并行工作流很多，越界改正式画面层会互相覆盖。

10. **工具警告和游戏事实可能不一致。** `assets check` 报缺 `knight.png`，游戏截图里骑士却有贴图。大型任务要以目标运行路径的日志和画面为准，同时把工具误报记下来，避免后人被警告带偏。

11. **先读磁盘再下结论。** 写本报告时，正式查看器已经比探针走得远。回顾必须区分“我当时做成的”和“后来别人接上的”。

12. **原生首次启动会编译着色器。** 给截图命令留足帧数和时间。本机探针热启动大约数秒；冷启动会更长。

---

## 7. 是否撞到额度或中断

没有撞到额度，也没有中途被掐断到无法交差。

三段实际工作都跑完了：

- 架构探索给出路径、命令和推荐结构。
- 原生探针编出 `probe.exe`，截出 `probe.png`，证明 GLB 能加载。
- 跟进任务把黑暗奇幻换成 `knight.fbx`，重编并重截，日志确认 `knight.fbx loaded`。

过程中有返工（相机太远、弱替身、设定名），但都在同一工作流里做完。没有因为额度耗尽而停在半截构建或半截截图。

本报告是第四段任务，只新增 `C:\World\theword-git\docs\reports\bedc1b8e.md`。
