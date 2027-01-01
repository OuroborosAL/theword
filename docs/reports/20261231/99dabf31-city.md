# 城市资产验收 99dabf31

日期：2026-12-31。作者：资产验收工人 `99dabf31`。分支：`mod/gaps-hires-assets`。

任务：复核 `157b3ac7` 新暂存的城市 GLB，能量的量尺寸，能让 Bones 试读的就试读。不改城市场景，不改 `view/walk`，不提交，不新开子代理。

写本文件前重新读了：

- `C:\World\theword-git\view\assets\packs\hires-city\MANIFEST.md`
- `C:\World\theword-git\docs\reports\20261231\157b3ac7-city.md`
- `C:\World\theword-git\view\assets\packs\hires-city\ready\CITY_READY.md`

13 个 GLB 的字节数、哈希、三角面、贴图、UV、包围盒都从磁盘重读，没有只信清单。

---

## 1. 结果

指定的 13 个 GLB：**9 通过，4 失败**。

通过且已拷进 `ready/` 的城市可用件 **8** 个。另有 2 个网格检查通过，但 `scale=1` 不适合这座约 420 m 的城，没有拷。

`ready/` 现在共 **37** 个 GLB：原先 29 个，加上本轮 8 个。

Bones 试读：

- `church.dae`：不能读。提示只接受 `.glb` `.gltf` `.fbx` `.obj` `.stl` `.ply`，或 `.bvh`
- `spah9lvl.FBX`：能读。786 三角，尺寸 29.30 × 31.50 × 13.27 m，贴图 1024
- 下水道和其他教堂 `.blend`：不能读
- 本机没有 Blender / Assimp，本轮没有安装

苏联板楼 FBX 已用 Bones `assets_tool convert` 打成 `spah9lvl.glb`，复核通过后拷进 `ready/`。

---

## 2. 13 个 GLB 的磁盘复核

检查项：文件头、嵌入图、无外部 uri、无 Draco / meshopt / Basis、贴图边长不超过 2048、每个 primitive 只有 `TEXCOORD_0`。

| 文件 | 字节 | 三角 | 图 | UV | 尺寸 m | 原点在网格内 | 结果 |
| --- | ---: | ---: | ---: | ---: | --- | --- | --- |
| `polyhaven/modular_fort_01/modular_fort_01_2k.glb` | 37645508 | 28218 | 9 | 1 | 42.67 × 13.67 × 71.38 | 否，min x=10.00 | 通过 |
| `polyhaven/large_castle_door/large_castle_door_2k.glb` | 11537032 | 12640 | 3 | 1 | 2.01 × 2.96 × 0.34 | 是 | 通过 |
| `polyhaven/gothic_statue/gothic_statue_2k.glb` | 11118612 | 27739 | 3 | 1 | 1.48 × 1.74 × 1.56 | 是 | 通过 |
| `polypizza/church-polygoogle/church.glb` | 1733280 | 1370 | 1 | 1 | 13.10 × 28.76 × 24.45 | 是 | 通过 |
| `polypizza/church-creativetrio/church.glb` | 212328 | 2265 | 1 | 1 | 0.48 × 1.06 × 0.80 | 是 | 通过，但 scale=1 太小 |
| `polypizza/cathedral-bruno-oliveira/cathedral.glb` | 565148 | 9030 | 0 | 0 | 13.44 × 16.79 × 17.34 | 否 | 失败：无贴图、无 UV |
| `polypizza/apartment-polygoogle/apartment.glb` | 1213848 | 2088 | 1 | 1 | 10.32 × 18.10 × 5.79 | 是 | 通过 |
| `polypizza/warehouse-lavender-harmony/warehouse.glb` | 5356004 | 7194 | 9 | 1 | 60.53 × 49.50 × 102.56 | 否 | 通过，占地大 |
| `polypizza/station-andrew-john-hickman/station.glb` | 781320 | 6036 | 0 | 1 | 4.58 × 2.08 × 4.31 | 是 | 失败：无贴图 |
| `polypizza/modular-ruins-quaternius/modular-ruins.glb` | 7965364 | 141237 | 2 | 1 | 49.07 × 6.94 × 51.90 | 是 | 通过，偏重 |
| `polypizza/wall-modular-quaternius/wall-modular.glb` | 91404 | 1670 | 0 | 0 | 2.00 × 2.01 × 0.44 | 是 | 失败：无贴图、无 UV |
| `polypizza/tunnels-kaykit/tunnels.glb` | 168572 | 2160 | 1 | 1 | 5.88 × 0.60 × 6.93 | 否，min x=71.53 | 通过，但高度只有 0.60 m |
| `oga/brick-building/brick_building.glb` | 5919012 | 268 | 8 | 1 | 61.31 × 61.06 × 62.31 | 否，min z=-136.16 | 失败：`Material2` 第一片没有 UV |

哈希与清单一致的抽查：

- `modular_fort_01_2k.glb`：`EBFF21AE3C72DB052EDD62CC56DC92F282BAFDA1D9DB458A359B80849012920B`
- `large_castle_door_2k.glb`：`6FB35BC1F31C0F6FCD343582CADE7F21525F02AD8F216B0D67497CCE25A14BE0`
- `gothic_statue_2k.glb`：`5F58052C9476C18F5D39F9D61840C67E57DDC947F380247BB0EA0FCBD8F4B4CA`
- `brick_building.glb`：`0F5C875DB7906273D377346B2DF7921CCAD686C76F9657517158448F4A1B59F7`

`modular_fort_01` 现在只有 `TEXCOORD_0`。157b3ac7 报告里写的剥 UV 与磁盘一致。

砖楼失败不是报告里的“已打包即可”。Bones `assets_tool check` 也报错：`/meshes/0/primitives/0` 的材质要读 `TEXCOORD_0`，但该 primitive 没有这套 UV。贴图最大边 2048，没有超。

---

## 3. 哪些进城可用

已拷进 `view/assets/packs/hires-city/ready/`：

1. `modular_fort_01`：真实尺寸地标。原点不在网格内，要按包围盒摆。
2. `large_castle_door`：门，约 2.01 × 2.96 × 0.34 m。
3. `gothic_statue`：雕像，约 1.48 × 1.74 × 1.56 m。
4. `church-polygoogle`：整栋教堂，高 28.76 m。面数 1370，是低模整楼，不是扫描教堂。许可 CC BY 3.0，作者 Poly by Google。
5. `apartment-polygoogle`：整栋公寓，高 18.10 m。面数 2088。许可 CC BY 3.0。
6. `warehouse-lavender-harmony`：仓库 60.53 × 49.50 × 102.56 m。可以放，但只能当一座工业地标，周围留出路宽，不要在 420 m 城里重复摆。原点不在网格内。
7. `modular-ruins-quaternius`：废墟组，141237 三角，要少摆。风格化，不是摄影测量。
8. `soviet-apartment/spah9lvl.glb`：由 FBX 转出。高 31.50 m，占地约 29 × 13 m。`scale=1` 合适。

没有拷进 `ready/`：

- CreativeTrio 教堂：网格合格，但高度只有 1.06 m，贴图 256。`scale=1` 是玩具尺寸。
- KayKit 隧道：网格合格，但高度 0.60 m，原点在 x≈71.5。不能当可走下水道大厅。
- 大教堂、车站、模块墙：无贴图，大教堂和模块墙还没有 UV。
- 砖楼：缺 UV，且原点远离网格。

---

## 4. Bones 试读与仍需转换

| 文件 | Bones 能否读 | 现状 |
| --- | --- | --- |
| `oga/medieval-church/75990_Church1Upload_blend/EXPORT/church.dae` | 不能 | 未转换。旁边 13 张 JPG 都 ≤ 1128。DAE 单位是米，Z_UP |
| `oga/soviet-apartment/spah9lvl.FBX` | 能 | 已转成 GLB。贴图 1024 已嵌进 GLB |
| `oga/soviet-apartment/spah9lvl.obj` | 能读网格 | MTL 仍写作者机器路径 `C:\DEV\GGBot\...`。OBJ 尺寸约 293 × 315 × 133，是厘米被当成米 |
| `oga/sewer-tunnels/**/*.blend` | 不能 | 58 个零件 BLEND，15 张 256 PNG。未转换 |
| `oga/modular-sewer/*.blend` | 不能 | 6 个 BLEND。未转换 |
| `oga/church-yd/Church2.blend` | 不能 | 未转换 |
| `oga/church-interior/church.blend` | 不能 | 未转换 |
| `oga/medieval-church/.../Church1Upload.blend` | 不能 | 未转换 |

黄金规则写明：DAE、BLEND 要先转换。本机没有转换器时，清单里写明未转换。本轮遵守了这条。

---

## 5. 对教堂、城市簇、地下还缺什么

教堂：现在能用的是 Poly by Google 低模整楼。更好的中世纪教堂还是 DAE，Bones 读不了。CreativeTrio 教堂要先放大。大教堂没有贴图和 UV。

城市簇：新到了公寓、仓库、苏联板楼、城堡。仓库和砖楼占地都超过 60 m。砖楼还没修好 UV。Poly Haven 城堡是地标，不是普通街屋。

地下：KayKit 隧道太矮。能拼大厅的下水道套件仍是 BLEND。`city/underground` 里若还有 Kenney 壳，那是临时低模，不是这批高精度成品。

---

## 6. 本工人没有做的事

1. 没有改 `view/assets/city/`，没有改城市场景，没有改 `view/walk`。
2. 没有下载，没有安装 Blender。
3. 没有把无贴图的大教堂、车站、模块墙标成 city-ready。
4. 没有把超大仓库不写摆放说明就丢进 ready。仓库进了 ready，但清单写了只能当地标。
5. 没有提交 git。

---

## 附：本轮写下或更新的路径

- `C:\World\theword-git\view\assets\packs\hires-city\oga\soviet-apartment\spah9lvl.glb`
- `C:\World\theword-git\view\assets\packs\hires-city\ready\` 下 8 个新目录
- `C:\World\theword-git\view\assets\packs\hires-city\ready\CITY_READY.md`
- `C:\World\theword-git\view\assets\packs\hires-city\_tools\verify-new.mjs`
- `C:\World\theword-git\view\assets\packs\hires-city\_tools\verify-new.json`
- `C:\World\theword-git\docs\reports\20261231\99dabf31-city.md`
