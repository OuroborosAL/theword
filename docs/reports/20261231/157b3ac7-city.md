# 回顾报告 157b3ac7 城市大件

日期：2026-12-31。作者：环境包工人 `157b3ac7`。分支：`mod/gaps-hires-assets`。

任务：继续收高精度、可再分发的环境资产，放到 `view/assets/packs/hires-city/`。目标是整栋大建筑、教堂、城市簇、地下综合体。不改城市场景，不改 `view/walk`，不改 `view/assets/city`。不提交。不新开子代理。

写本文件前重读了磁盘上的 `hires-city`、各包 `SOURCE.txt` / `License.txt`、GLB 头和包围盒。`ready/` 是 `99dabf31` 先放进去的 29 个旧 GLB，本工人没有改。

---

## 1. 结果

新文件只写在 `C:\World\theword-git\view\assets\packs\hires-city\`。清单是该目录的 `MANIFEST.md`、`SOURCE.txt`、`LICENSE`、`MODELS.csv`。

下载全部直连。先测主机：Poly Haven 下载约 243 KB/s，ambientCG 约 397 KB/s，poly.pizza 约 80–300 KB/s，OpenGameArt 约 22 KB/s，GitHub raw 约 1.4 KB/s。Smithsonian 403。Sketchfab 空响应。

本轮拿到：

1. 教堂 / 大教堂整栋网格 4 套。其中 OpenGameArt 中世纪教堂是 DAE，43293 个面，贴图边长不超过 1128，尚未转换。poly.pizza 另有两座教堂和一座大教堂 GLB，面数偏低，但是整栋，不是方块。
2. 整栋城市建筑：公寓、仓库、砖楼、苏联板楼 FBX、车站。Poly Haven 的 `modular_fort_01` 是 42.67 x 13.67 x 71.38 m 的大体量构筑。
3. 地下：OpenGameArt 下水道低分辨率套件和模块下水道，都是 BLEND，未转换。Quaternius 模块废墟 GLB 可作墓穴/废墟补充。KayKit 隧道件高度只有 0.60 m。
4. 街道构筑：城堡大门、哥特雕像。`ready/` 里原有立面、消防梯、路灯仍在。

Poly Haven 库里没有教堂，也没有整栋公寓或市政厅。高精度整栋扫描教堂这轮没有从 Smithsonian / Sketchfab 拿到。

---

## 2. 可给 99dabf31 先验的 GLB

这些文件已是 GLB。抽查：无 Draco / meshopt / Basis，贴图边长不超过 2048。`modular_fort_01` 原先 45 个 primitive 带 `TEXCOORD_1`，已剥掉，现在只有 `TEXCOORD_0`。

| 文件 | 字节 | 三角 | UV | 许可 |
| --- | ---: | ---: | ---: | --- |
| `polyhaven/modular_fort_01/modular_fort_01_2k.glb` | 37645508 | 28218 | 1 | CC0 |
| `polyhaven/large_castle_door/large_castle_door_2k.glb` | 11537032 | 12640 | 1 | CC0 |
| `polyhaven/gothic_statue/gothic_statue_2k.glb` | 11118612 | 27739 | 1 | CC0 |
| `polypizza/church-polygoogle/church.glb` | 1733280 | 1370 | 1 | CC BY 3.0 |
| `polypizza/church-creativetrio/church.glb` | 212328 | 2265 | 1 | CC0 |
| `polypizza/cathedral-bruno-oliveira/cathedral.glb` | 565148 | 9030 | 0 | CC BY 3.0 |
| `polypizza/apartment-polygoogle/apartment.glb` | 1213848 | 2088 | 1 | CC BY 3.0 |
| `polypizza/warehouse-lavender-harmony/warehouse.glb` | 5356004 | 7194 | 1 | CC BY 3.0 |
| `polypizza/station-andrew-john-hickman/station.glb` | 781320 | 6036 | 1 | CC BY 3.0 |
| `polypizza/modular-ruins-quaternius/modular-ruins.glb` | 7965364 | 141237 | 1 | CC0 |
| `polypizza/wall-modular-quaternius/wall-modular.glb` | 91404 | 1670 | 0 | CC0 |
| `polypizza/tunnels-kaykit/tunnels.glb` | 168572 | 2160 | 1 | CC0 |
| `oga/brick-building/brick_building.glb` | 5919012 | 268 | 1 | CC BY 4.0 |

`modular_fort_01` SHA256：`EBFF21AE3C72DB052EDD62CC56DC92F282BAFDA1D9DB458A359B80849012920B`。原点不在网格内，摆放前要重量。

大教堂和模块墙没有 UV、没有贴图。CreativeTrio 教堂原始高度约 1.06 m，要放大。仓库约 60 x 50 x 103 m，420 m 城里要慎摆。

---

## 3. 已下载、尚未能直接进城

- 中世纪教堂：`oga/medieval-church/75990_Church1Upload_blend/EXPORT/church.dae`，8175099 字节，SHA256 `CA0852BD74C62ED859C537922CCD6D1EA168AD1751756E837631DE7F97FEFBC1`。旁边有 blend 和 JPG。本机没有 Blender / Assimp。
- 苏联板楼：`oga/soviet-apartment/spah9lvl.FBX`，2075104 字节。OBJ 786 面。MTL 指向作者机器的绝对路径。
- 下水道：`oga/sewer-tunnels/` 低分辨率套件，厅、转角、T 字、十字、楼梯、管道都是 blend。贴图 256。`oga/modular-sewer/` 六个 blend。
- 另两座教堂只有 blend。

---

## 4. 失败

- OpenGameArt 大包跳过：HQ 楼 125 MB、工业楼 55 MB、高分辨率下水道 46 MB。
- `graveyard_0.zip` 解开后是帐篷和骷髅，没有墓穴网格。其中一张木板贴图 2400，超过 2048。
- GitHub 上的 CC0 城市包多半是低模，且 raw 主机过慢，没有下。
- Kenney 低模不当成品。

---

## 5. 边界

没有改场景，没有拷进 `view/assets/city/`，没有提交。`_dl/` 是下载缓存。CC BY 作者在 `MODELS.csv`。
