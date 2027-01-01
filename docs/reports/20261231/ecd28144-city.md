# 只读盘点：建筑 / 地下 / 动物 / 怪物（ecd28144）

- 扫描开始：`2026-12-31 19:07:45.096 +08:00`
- 关键词扫描：`2026-12-31 19:08:14.500 +08:00`
- 复核结束：`2026-12-31 19:09:13.832 +08:00`
- 场景文件：`C:\World\theword-git\view\assets\world_wasteland_city.scene`，修改时间 `2026-12-31 18:26:36`
- 只读。未改 scene / walk / packs。未下载。未 commit。
- 搜索根：
  - `C:\World\theword-git\view\assets\`
  - `C:\World\bones-games-engine\library\`
  - `C:\World\bones-games-engine\games\theword_walk\assets\`

“自包含 GLB”指抽查文件头附近没有外部 `"uri"` / `colormap` / `Textures/`。Kenney 套件 GLB 抽查到外部 colormap，不算自包含。FBX 废墟楼依赖旁边贴图，不是 GLB。

---

## 场景 model 前缀计数

`world_wasteland_city.scene` 共 **1096** 行 `model file=`。

| 前缀 | 引用行数 | 不重复路径数 |
|---|---:|---:|
| `kenney/` | 314 | 30 |
| `city/kenney/` | 292 | 64 |
| `city/hires/` | 153 | 65 |
| `city/ruins/` | 93 | 10 |
| `city/buildings/` | 26 | 4 |

其余前缀（本次顺带计数，任务未点名）：`city/postapo` 72、`city/clutter` 69、`city/cyber` 42、`wasteland` 22、`city/vehicles` 13。

场景当前引用的 `city/buildings` 只有：`town-house.glb`、`hospital.glb`、`quat-building.glb`、`big-building.glb`。  
`skyscraper-poly.glb` 与 `billboard.glb` 在 `city/buildings/` 里，但场景未引用。  
`city/hires/pbr_textured_building/pbr_textured_building.glb` 仍未被场景引用。

---

## 1. 真实大体量建筑 / 教堂 / 大教堂 / 礼拜堂

### 盘上没有的

三个搜索根里 **没有** 文件名含 `church`、`cathedral` 的网格。没有独立大教堂 GLB/FBX。

唯一礼拜堂形体是 Bones 程序化配方，不是写实网格：

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\theword-git\view\assets\darkfantasy\chapel.txt` | Bones `.txt` 配方 | 项目内配方，未见单独许可证文件 | 否 | 否 | 否 |
| `C:\World\bones-games-engine\library\models\tower.txt` | Bones `.txt` | Bones MIT 库 | 否 | 否 | 否 |
| `C:\World\theword-git\view\assets\darkfantasy\mage_tower.txt` | Bones `.txt` | 项目内配方 | 否 | 否 | 否 |

`chapel.txt` 自述是石头中殿、哥特屋顶、尖窗，但是 `style art=low-poly` 的程序化盒子，不是扫描级教堂。

### 已有、比 Kenney 方盒更像样的大体量楼

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\theword-git\view\assets\city\buildings\big-building.glb` | GLB | `city/ATTRIBUTION.md`：Quaternius / poly.pizza，CC0 除非另注 | 否 | 是（抽查无外部 uri） | 是 |
| `C:\World\theword-git\view\assets\city\buildings\hospital.glb` | GLB | 同上 | 否 | 是 | 是 |
| `C:\World\theword-git\view\assets\city\buildings\quat-building.glb` | GLB | 同上 | 否 | 是 | 是 |
| `C:\World\theword-git\view\assets\city\buildings\town-house.glb` | GLB | 同上 | 否 | 是 | 是 |
| `C:\World\theword-git\view\assets\city\buildings\skyscraper-poly.glb` | GLB | 同上 | 否 | 是 | **否** |
| `C:\World\theword-git\view\assets\city\buildings\billboard.glb` | GLB | 同上 | 否 | 是 | **否** |
| `C:\World\theword-git\view\assets\city\ruins\building-01.fbx` … `building-07.fbx` | FBX + 旁路贴图 | CC0，Majadroid / OGA apocalyptic buildings | 否（但是 lowpoly 废墟楼） | 否 | 是（7 栋都有引用） |
| `C:\World\theword-git\view\assets\city\hires\pbr_textured_building\pbr_textured_building.glb` | GLB | CC-BY 4.0，volkanongun | 否 | 是 | **否** |
| `C:\World\theword-git\view\assets\packs\hires-env\packed\oga-pbr-textured-building\pbr_textured_building.glb` | GLB | CC-BY 4.0 | 否 | 是 | 否（场景只引 `city/hires/...`） |
| `C:\World\theword-git\view\assets\city\hires\modular_urban_apartments_facade\modular_urban_apartments_facade_2k.glb` | GLB | Poly Haven CC0 | 否 | 是 | 是 |
| `C:\World\theword-git\view\assets\city\hires\modular_factory_facade\modular_factory_facade_2k.glb` | GLB | Poly Haven CC0 | 否 | 是 | 是 |

`city/buildings/` 目录本身没有 `SOURCE.txt` / `License.txt`。许可依据是 `city/ATTRIBUTION.md`。

Bones 步行检出已同步：`games\theword_walk\assets\city\buildings\` 与 `city\ruins\` 文件名与 view 一致。

### Kenney 方盒楼（对照，不是“更好的城市簇”）

场景大量使用：

- `kenney/wasteland/city-kit-commercial/glb/building-*.glb`、`building-skyscraper-*.glb`
- `city/kenney/building-*.glb`、`skyscraper-*.glb`、`mod-house-*.glb`、`mod-tower-*.glb`

这些是低模 Kenney，CC0，抽查同类套件 GLB 带外部 colormap。walk 的 `assets\kenney\wasteland\` 有商业楼和摩天楼副本。

`packs/city-wasteland/kenney-building-kit`、`kenney-modular-buildings`、`city-pack-a/b` 仍是暂存包，不是当前城市场景主引用。

---

## 2. 比 Kenney 方盒更好的城市簇建筑

可立即用、且已在 `city/` 的：

1. `city/buildings/*.glb`：Quaternius 楼，自包含 GLB。`skyscraper-poly.glb` 已在 city，场景还没用。
2. `city/ruins/building-0*.fbx`：废墟楼群，已在场景。不是 GLB。
3. `city/hires/modular_urban_apartments_facade` 与 `modular_factory_facade`：2K 立面，已在场景。是立面模块，不是整栋可进入大楼。
4. `city/hires/pbr_textured_building`：整栋 PBR 楼，已在 city，场景未引用。CC-BY，用时要署名。

暂存、尚未进 `city/`、但盘上已有：

- `packs/hires-urban/polyhaven-models/` 下同名立面 GLB
- `packs/city-wasteland/oga-apocalyptic-buildings/` 源 FBX
- `packs/city-wasteland/city-pack-a`、`city-pack-b`：poly.pizza 城市包，许可混有 CC0+CC-BY，要用先看各包 `MODELS.csv`

没有发现写实教堂簇。Fantasy Town Kit 只有墙、屋顶、喷泉、风车，没有教堂整模。

---

## 3. 地下 / 洞穴 / 地牢 / 下水道 / 地铁 / 墓穴

### 盘上没有的

三个搜索根 **没有** `sewer`、`metro`、`subway` 网格。没有地铁站或下水道套件。

`packs/city-wasteland/modular-train/` 有 Quaternius 火车与铁轨 GLB（CC0），那是地面列车，不是地铁隧道。

### 已有套件（都是低模 Kenney，城市场景未引用）

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\theword-git\view\assets\packs\env-kits\medieval\kenney-modular-cave-kit\` | 40 个 GLB | CC0 | 是 | 否（抽查 `room-large.glb` 含外部 uri/colormap） | 否 |
| `C:\World\theword-git\view\assets\packs\env-kits\medieval\kenney-modular-dungeon-kit\` | 39 个 GLB | CC0 | 是 | 否（抽查 `corridor.glb` 含外部 uri/colormap） | 否 |
| `C:\World\theword-git\view\assets\packs\darkfantasy\modular-dungeon-kit\glb\` | GLB + `Textures/colormap.png` | CC0 | 是 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\darkfantasy\graveyard-kit\glb\crypt-*.glb` | GLB | CC0 | 是 | 否（抽查 `crypt-large.glb` 含 colormap） | 否 |
| `C:\World\theword-git\view\assets\packs\env-kits\medieval\kenney-graveyard-kit\crypt-*.glb` | GLB | CC0 | 是 | 否 | 否 |
| `C:\World\theword-git\view\assets\kenney\darkfantasy\graveyard-kit\glb\crypt-large.glb` | GLB | CC0 | 是 | 未再抽查，同套件旁有 Textures | 否 |
| `C:\World\theword-git\view\assets\packs\found\sounds\dark-fantasy\cave_drips_loop.sfx` | Bones 声音配方 | MIT | 否 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\found\tunes\deep_caves.tune` | Bones 乐曲配方 | MIT | 否 | 否 | 否 |

洞穴/地牢套件可立刻给地图工人用，但要连 `colormap.png` 或先嵌贴图。walk 的 `assets` 下没有 cave/dungeon 目录。

`_tex_fetch` / `_zips` 里还有 cave/dungeon zip，那是下载缓存，不是可用网格。

---

## 4. 动物

### 网格

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\theword-git\view\assets\packs\city-wasteland\kenney-prototype-kit\animal-bison.glb` | GLB | CC0 | 是 | 否（抽查 dog 含 colormap） | 否 |
| `...\animal-dog.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\animal-horse.glb` | GLB | CC0 | 是 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\urban-extra\prototype-kit\animal-bison.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\animal-dog.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\animal-horse.glb` | GLB | CC0 | 是 | 否 | 否 |

只有这三种 Kenney 原型动物。没有写实猫、狼、鹿、鸟群网格。

### Bones 配方

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\bones-games-engine\library\models\owl.txt` | Bones `.txt` | Bones MIT | 否 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\found\models\` 若曾拷 owl | 本次未把 found 当主库重扫动物 | — | — | — | 否 |

walk `assets` 没有 `animal-*.glb`。

---

## 5. 怪物 / 生物

| 路径 | 格式 | 许可 | 低模 Kenney | 自包含 GLB | 城市场景已引用 |
|---|---|---|---|---|---|
| `C:\World\theword-git\view\assets\souls-cast\Skeleton_Warrior.glb` | GLB | KayKit Skeletons CC0 | 否（KayKit 低模角色） | 是（抽查无外部 uri） | 否 |
| `C:\World\theword-git\view\assets\packs\souls-cast\kaykit-skeletons\Characters\gltf\Skeleton_Warrior.glb` | GLB | CC0 | 否 | 是 | 否 |
| `...\Skeleton_Mage.glb` | GLB | CC0 | 否 | 未逐个抽查，同目录 Warrior 为自包含 | 否 |
| `...\Skeleton_Rogue.glb` | GLB | CC0 | 否 | 同上 | 否 |
| `...\Skeleton_Minion.glb` | GLB | CC0 | 否 | 同上 | 否 |
| `C:\World\theword-git\view\assets\packs\characters\kaykit-skeletons\Characters\gltf\Skeleton_*.glb` | GLB | CC0 | 否 | 同上 | 否 |
| `C:\World\theword-git\view\assets\packs\darkfantasy\graveyard-kit\glb\character-skeleton.glb` | GLB | Kenney CC0 | 是 | 否（套件 colormap） | 否 |
| `...\character-ghost.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\character-zombie.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\character-vampire.glb` | GLB | CC0 | 是 | 否 | 否 |
| `...\character-keeper.glb` | GLB | CC0 | 是 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\souls-cast\kenney-mini-characters\...\character-zombie.glb` | GLB | Kenney CC0 | 是 | 未抽查，Kenney 惯例带 colormap | 否 |
| `...\character-alien.glb` | GLB | CC0 | 是 | 同上 | 否 |
| `C:\World\bones-games-engine\library\models\dragon.txt` | Bones `.txt` | MIT | 否 | 否 | 否 |
| `C:\World\bones-games-engine\library\sculpts\beast.txt` | Bones sculpt | MIT | 否 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\found\models\dark-fantasy\dragon.txt` | Bones `.txt` | MIT | 否 | 否 | 否 |
| `C:\World\theword-git\view\assets\packs\found\sculpts\beast.txt` | Bones sculpt | MIT | 否 | 否 | 否 |

walk 当前敌人是 Punk / Witch / Soldier，代码没有加载骷髅战士或墓园怪物。`souls-cast/Skeleton_Warrior.glb` 已在游戏向目录和 walk 检出里，但 `theword_walk.blood` 没引用它。

KayKit 角色 FBX 缺失，见 `Characters/fbx/MISSING.txt`。可用的是 GLB。

---

## 下载 / 地图 / 角色工人可立即用、无需新下载

### 地图工人

- 把已在 city、场景未用的 `city/buildings/skyscraper-poly.glb` 摆进城市簇。
- 把已在 city、场景未用的 `city/hires/pbr_textured_building/pbr_textured_building.glb` 摆进场景。CC-BY，要署名。
- 废墟楼 `city/ruins/building-01..07.fbx` 已在场景，可加密摆放，不必再下。
- 洞穴/地牢/墓穴：从 `packs/env-kits/medieval/kenney-modular-cave-kit`、`kenney-modular-dungeon-kit`、`kenney-graveyard-kit` 拷 GLB+colormap 进 city。这是 Kenney 低模，但是盘上唯一成套地下空间。
- 不要指望现成教堂/地铁/下水道网格。礼拜堂只能先用 `darkfantasy/chapel.txt` 配方，且那是奇幻低模配方，不是废土大教堂。

### 角色 / 怪物工人

- `souls-cast/Skeleton_Warrior.glb` 已在 walk 可加载目录，自包含 GLB，KayKit CC0。可直接当怪物，不必新下载。
- 同包 Mage / Rogue / Minion 在 `packs/souls-cast/kaykit-skeletons/`，尚未全部拷进 `view/assets/souls-cast/`。游戏向目录目前只有 `Skeleton_Warrior.glb`。
- Kenney 墓园 `character-skeleton/ghost/zombie/vampire` 可作低模怪物，但要带 colormap。
- 动物只有 Kenney `animal-dog/horse/bison`，可作废土街景，但是低模且非自包含。

### 下载工人

本盘点不要求新下载。若以后要补，缺口是：写实教堂/大教堂、地铁/下水道、非 Kenney 动物、非低模怪物。那些现在盘上没有。

---

## 缺口摘要

| 需求 | 盘上现状 |
|---|---|
| 真实大教堂 / 教堂 | 无网格。只有 `chapel.txt` 程序化礼拜堂 |
| 比 Kenney 更好的城市楼 | 有。`city/buildings`、`city/ruins`、hires 立面、未入景的 PBR 楼 |
| 洞穴 / 地牢 / 墓穴 | 有 Kenney 套件，未入城市场景 |
| 下水道 / 地铁 | 无 |
| 动物 | 仅 Kenney 狗、马、野牛 |
| 怪物 | KayKit 骷髅、Kenney 墓园角色、Bones 龙/兽配方 |
