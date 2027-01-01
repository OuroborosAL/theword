# 盾与格挡武器入库回顾

- 报告编号：`dc20361d`
- 本文件：`C:\World\theword-git\docs\reports\20261231\dc20361d-shield.md`
- 写于：2026-12-31 晚。写之前重新读了磁盘。
- 没有改 `view\walk`，没有改城市场景，没有提交，没有开子代理。

步行已经能格挡。当前右手仍挂 `HeavySword.glb`，格挡时剑跟着 `Hero.grip` 走。左手还没有盾，也没有第二把近战网格。本工作线只补角色和武器资产。

---

## 1. 任务和结果

任务：盘点 `view\assets\souls-cast\` 和已有武器；找 CC0 或可再分发的盾、第二把近战武器；优先自包含 GLB，贴图边长不超过 2048；放到惯用角色武器目录并写清来源和许可；量包围盒和握持原点，盾要能挂左手。

结果：游戏目录新增两面盾、一把匕首、一把短剑，都是自包含 GLB。推荐左手挂 `KiteShield.glb`，副手格挡用 `Dagger.glb`。四份文件都不能 `cast.adopt`，因为没有骨架。步行可以用现有的 `load_blade()` 当静态网格挂上。这次没有改步行代码，所以游戏里还看不见这些新网格。

下载走直连：清空了代理环境变量，并用 `curl.exe --noproxy "*"`。Poly Haven 2k 图大约 180–300 KB/s。OpenGameArt 的 `Round Shield 1.zip` 大约 49 KB/s，8.5 MB 用了约 3 分钟。

---

## 2. 开工时盘上已有的武器和盾

`view\assets\souls-cast\` 当时没有盾。已有近战文件：

| 文件 | 尺寸 | 说明 |
| --- | --- | --- |
| `HeavySword.glb` | 4.091 x 24.090 x 1.059 m | 当前右手武器。2338 三角，三张 2048 图。无骨架 |
| `Claymore.glb` | 0.978 x 6.595 x 0.271 m | Quaternius 后备大剑。无贴图 |
| `Axe.glb` | 1.171 x 5.260 x 0.248 m | 敌人斧。无贴图 |
| `sword_1handed.gltf` | 旁路 `.bin` 和 `knight_texture.png` | KayKit 单手剑。不是自包含 GLB |
| `Skeleton_Blade.gltf` | 旁路 `.bin` 和 `skeleton_texture.png` | KayKit 骷髅刀。不是自包含 GLB |

包目录里已经有盾，但都还没进游戏目录：

| 位置 | 许可 | 状态 |
| --- | --- | --- |
| `packs\souls-cast\kaykit-adventurers\` | CC0，Kay Lousberg | 圆盾、方盾、刺盾。FBX 能读到 1024 图；glTF 还要旁路 `.bin` |
| `packs\souls-cast\kaykit-skeletons\` | CC0 | 大小骨盾 FBX，1024 图 |
| `packs\souls-cast\oga-cethiel-weapons\` | CC0 | `shield_a` 到 `shield_d`，OBJ。贴图只有约 74–113 像素 |
| `packs\souls-cast\oga-lowpoly-medieval-weapons-2018\` | CC0 | 圆盾、 heater 盾 FBX/OBJ |
| `packs\souls-cast\quaternius-universal\weapons\` | 入库时页面写 CC0 | 已有 `Shield_Round.glb` 等。2026-12-31 再取 `quaternius.com/license.html` 超时。本仓库要保存源文件，这次没有把这些 GLB 再拷进游戏目录 |
| `packs\hires-cast\oga-short-sword\` | CC0，Lucian Pavel | 当时只有 FBX 和 1024 图，还没有 GLB |

KayKit 盾是现成 CC0，但画风偏卡通，和现在的 Rocketbox 身体、Heavy Sword 不一致。所以另外找了写实盾和同作者盾。

---

## 3. 新入库的文件

源包在 `view\assets\packs\hires-cast\`。游戏副本在 `view\assets\souls-cast\`，并只把这些新文件同步到 `C:\World\bones-games-engine\games\theword_walk\assets\souls-cast\`。哈希一致。Quaternius 旧文件没有删。

| 游戏路径 | 角色 | 许可 | 三角 | 贴图 | 文件尺寸 |
| --- | --- | --- | --- | --- | --- |
| `souls-cast/KiteShield.glb` | 推荐左手盾 | CC0，Poly Haven | 10306 | 6 张 2048 JPEG | 0.543 x 1.394 x 0.135 m |
| `souls-cast/RoundShield.glb` | 同作者圆盾 | CC0，Lucian Pavel | 800 | 3 张 1024 PNG | 0.494 x 0.494 x 0.089 m |
| `souls-cast/Dagger.glb` | 副手格挡 / 匕首 | CC0，Poly Haven | 4228 | 3 张 2048 JPEG | 0.080 x 0.346 x 0.025 m |
| `souls-cast/ShortSword.glb` | 第二把近战 | CC0，Lucian Pavel | 332 | 3 张 1024 PNG | 1.191 x 9.537 x 0.439 m |

许可和来源：

- `KiteShield-LICENSE.txt`、`KiteShield-SOURCE.txt`
- `RoundShield-LICENSE.txt`、`RoundShield-SOURCE.txt`
- `Dagger-LICENSE.txt`、`Dagger-SOURCE.txt`
- `ShortSword-LICENSE.txt`、`ShortSword-SOURCE.txt`

源目录：

- `polyhaven-kite-shield\`：2k glTF、打包 GLB、LICENSE、SOURCE
- `polyhaven-ornate-dagger\`：带鞘的完整 GLB，以及只留匕首的 `Dagger.glb`
- `oga-round-shield-1\`：FBX、两套 1024 皮、打包 GLB
- `oga-short-sword\`：原 FBX 之外新增 `Short Sword.glb`

四份 GLB 都通过 `assets_tool check --format`。没有 Draco、meshopt、Basis。网格只用 `TEXCOORD_0`。`Dagger.glb` 的默认场景只有匕首；鞘节点还留在文件里，加载器会提示 `objects outside the default scene were left out`，包围盒已经不含鞘。

Poly Haven 官方接口没有打包 GLB，只给 glTF 加旁路图。这次用已有的 `pack_one_glb.mjs` 打成自包含 GLB。Lucian 的 FBX 不引用贴图文件名，所以先 `assets_tool convert`，再把颜色、法线、ORM 嵌进去。ORM 的金属来自 MET 的 RGB，粗糙来自 MET 的 alpha；圆盾另用 AO 作红色通道。

---

## 4. 包围盒和握持原点

坐标是文件自己的米。原点都在网格里面。盾的薄轴是 Z。正面朝 +Z，背面朝 -Z。挂左手时，把背面握点放到 `hand_l`，盾面朝外。

### 4.1 `KiteShield.glb`

- min `(-0.272, -0.747, -0.052)`，max `(0.272, 0.648, 0.082)`
- 尺寸 0.543 x 1.394 x 0.135 m，接近真人筝形盾
- 背面握杆两端约在 `x = ±0.156`、`y = 0.020`、`z = -0.015`
- 左手握点：`(0.000, 0.020, -0.015)`
- 建议世界高度保持约 1.39 m，不必再按 Heavy Sword 那种 FBX 单位缩放

### 4.2 `RoundShield.glb`

- min `(-0.247, -0.247, -0.034)`，max `(0.247, 0.247, 0.055)`
- 尺寸 0.494 x 0.494 x 0.089 m。直径偏小，若要接近圆盾常用尺寸，可放大到约 0.70–0.85 m
- 正面凸起在 +Z，背面在 -Z
- 背面中心附近握点：`(0.000, 0.000, -0.021)`
- 背面另有一簇更靠后的绑带点，约 `(0.111, 0.000, -0.033)`

### 4.3 `Dagger.glb`

- min `(-0.040, -0.079, -0.012)`，max `(0.040, 0.267, 0.012)`
- 尺寸 0.080 x 0.346 x 0.025 m，长轴是 Y
- 柄在 Y 负向，护手约在 `y = 0.051`
- 握持原点：`(0.000, -0.020, 0.000)`
- 可挂左手做格挡，也可挂右手

### 4.4 `ShortSword.glb`

- min `(-0.552, -1.337, -0.220)`，max `(0.638, 8.200, 0.220)`
- 尺寸 1.191 x 9.537 x 0.439 m。仍是 FBX 单位，和 Heavy Sword 同一类
- 柄环在 `y = -0.101`，护手在 `y = 0.60` 到 `0.90`
- 握持原点：`(0.044, -0.101, 0.000)`
- 若要做成约 0.75 m 短剑，缩放用 `0.75 / 9.537`

对照：当前步行给 Heavy Sword 用的柄心是 `(-0.072, -1.214, 0)`。这次复量 Heavy Sword 时，柄段落在泵头和护手之间，和那组数一致。

---

## 5. 步行能不能直接 adopt 或挂上

四份文件都跑了原生 `C:\World\bones-games-engine\build\character.exe`。没有跑浏览器 `bones character adopt`。

| 文件 | 贴图 | adopt | 静态挂接 |
| --- | --- | --- | --- |
| `KiteShield.glb` | 读到 6 张 2048 图 | 失败，`has no skeleton` | 可以。走 `load_blade()`，再按左手握点挂 |
| `RoundShield.glb` | 读到 3 张 1024 图 | 失败，无骨架 | 可以 |
| `Dagger.glb` | 读到 3 张 2048 图 | 失败，无骨架 | 可以 |
| `ShortSword.glb` | 读到 3 张 1024 图 | 失败，无骨架 | 可以。要先按 9.537 缩放，并把柄心移进拳头 |

`cast.adopt` 只收有人形骨架的身体。这四份和 Heavy Sword 一样，是静物网格。当前步行加载 Heavy Sword 的路径是 `load_blade()` -> `k.batch.add(model)`，再用 `blade_pose_at()` 挂到 `Hero.grip`。盾要挂左手，不能直接套右手 `Hero.grip`。后来改步行时，应取左手关节或另写左手挂点，并把上面的握点移进拳头。

日志：

- `packs\hires-cast\adopt\kite-shield.adopt.txt`
- `packs\hires-cast\adopt\round-shield-1.adopt.txt`
- `packs\hires-cast\adopt\dagger.adopt.txt`
- `packs\hires-cast\adopt\short-sword.adopt.txt`

---

## 6. 跳过的来源

| 来源 | 原因 |
| --- | --- |
| OpenGameArt Iron Buckler | 页面许可是 CC-BY-SA 3.0 |
| OpenGameArt Shield、Anglo-Saxons Shield Pack | CC-BY 3.0，而且是 `.7z`。本机没有 7-Zip |
| OpenGameArt Shield & sword | 只有 blend |
| Quaternius 盾 GLB | 已在包目录。这次没有再分发进游戏目录 |
| KayKit 盾 | CC0，已在包目录。画风和当前写实身体不一致，所以没有当主推荐 |
| Poly Haven 带鞘匕首整模 | 源文件留在包目录。游戏副本去掉了鞘 |

---

## 7. 仍开放

- 步行还在用右手剑格挡。新盾和新副手武器已经在盘上，但还没有被 `theword_walk.blood` 加载。
- 引擎副本 `games\theword_walk\assets\souls-cast\souls-cast\` 又出现了嵌套目录。这次只同步了新文件到顶层，没有整树覆盖。
- `Dagger.glb` 仍带着未使用的鞘网格数据。默认场景已经不含鞘。
- 圆盾直径 0.494 m，进城或挂手时多半要放大。
- 短剑仍是 FBX 单位，柄心不在原点。
