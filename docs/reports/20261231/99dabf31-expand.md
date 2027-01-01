# 扩库资产验收 99dabf31

日期：2026-12-31。作者：资产验收工人 `99dabf31`。分支：`mod/gaps-hires-assets`。

任务：复核 `157b3ac7` 新放进 `view/assets/packs/hires-city/` 的扩图资产。不改城市场景，不改 `view/walk`，不提交，不新开子代理。

写本文件前重新读了：

- `C:\World\theword-git\docs\reports\20261231\157b3ac7-expand.md`
- `C:\World\theword-git\view\assets\packs\hires-city\MANIFEST.md`

7 个 GLB 的字节、哈希、三角面、贴图、UV、包围盒都从磁盘重读。没有只信报告。

---

## 1. 结果

指定的 7 个 GLB：**7 通过，0 失败**。Bones `assets_tool check` 也都报 format correct。

地下：

- 地牢墙 OBJ + MTL + 贴图：Bones 能读网格。已转成 16 个自包含 GLB，复核 **16 通过，0 失败**。
- `Dungeon-assets.fbx`：Bones 能读。已转成 GLB，但转出文件没有内嵌贴图，不能标 city-ready。

已拷进 `ready/`：7 栋扩库楼 + 16 个地牢墙 GLB。`ready/` 现在共 **60** 个 GLB。

本工人没有改场景。过大或过小的楼只给出建议 scale。

---

## 2. 七个 GLB 的磁盘复核

检查项：文件头、内嵌图、无外部 uri、无 Draco / meshopt / Basis、贴图边长不超过 2048、只有 `TEXCOORD_0`。

| 文件 | 字节 | 三角 | 图 | 边长 | UV | 原始尺寸 m | 结果 |
| --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `polypizza/factory-polygoogle-a/factory.glb` | 1211600 | 22734 | 1 | 2048 | 1 | 792.12 × 796.15 × 656.24 | 通过 |
| `polypizza/factory-polygoogle-b/factory.glb` | 287572 | 538 | 1 | 512 | 1 | 1.82 × 1.69 × 1.39 | 通过 |
| `polypizza/church-polygoogle-b/church.glb` | 459956 | 4014 | 1 | 2048 | 1 | 574.13 × 670.09 × 230.34 | 通过 |
| `polypizza/skyscraper-polygoogle/skyscraper.glb` | 2329508 | 414 | 1 | 2048 | 1 | 6.71 × 32.08 × 10.26 | 通过 |
| `polypizza/temple-polygoogle/temple.glb` | 383952 | 795 | 1 | 512 | 1 | 1.50 × 2.55 × 1.01 | 通过 |
| `polypizza/hotel-polygoogle/hotel.glb` | 1093784 | 13459 | 1 | 2048 | 1 | 676.19 × 645.20 × 344.82 | 通过 |
| `polypizza/hostel-polygoogle/hostel.glb` | 284552 | 4126 | 1 | 2048 | 1 | 395.44 × 235.93 × 331.72 | 通过 |

哈希与清单一致：工厂 A、教堂 B、摩天楼、旅馆、旅社都对得上。这 7 个原点都在网格内。

教堂 B 和旅馆的内嵌图现在是 2048，没有再超边。工厂 B 和神庙贴图是 512。

---

## 3. 建议 scale

城大约 420 m。建议按高度收到城里常见尺寸，缩放后占地都小于 40 m。

| 文件 | 原始高度 m | 建议 scale | 缩放后尺寸 m | 原因 |
| --- | ---: | ---: | --- | --- |
| 工厂 A | 796.15 | **0.03015** | 23.88 × 24.00 × 19.78 | 原始比整座城还大 |
| 工厂 B | 1.69 | **7.10059** | 12.92 × 12.00 × 9.87 | 原始只有 1.7 m 高 |
| 教堂 B | 670.09 | **0.04775** | 27.42 × 32.00 × 11.00 | 原始高 670 m |
| 摩天楼 | 32.08 | **1** | 6.71 × 32.08 × 10.26 | 高度合适，面数只有 414 |
| 神庙 | 2.55 | **4.70588** | 7.06 × 12.00 × 4.75 | 原始只有 2.55 m 高 |
| 旅馆 | 645.20 | **0.05580** | 37.73 × 36.00 × 19.24 | 原始高 645 m |
| 旅社 | 235.93 | **0.07629** | 30.17 × 18.00 × 25.31 | 原始占地接近整座城 |

工厂 A、教堂 B、旅馆、旅社不能按 `scale=1` 摆。工厂 B 和神庙要放大。摩天楼可以 `scale=1`，但是低模塔。

---

## 4. 地下件

### 地牢墙

`oga/dungeon-wall-set-1/dungeon_1/` 有 16 个 OBJ。每个都有 `vt`，MTL 都在，指向 `medieval_brick_1_001_d.png`。三张砖图都是 1024。

Bones 能读这些 OBJ。`assets_tool convert` 已写出 16 个 GLB。复核：内嵌 1024 图，只有 `TEXCOORD_0`，无外部 uri。转换器忽略了 `map_Bump`，法线图没有进 GLB。漫反射在，可以给城市工人拼地下墙。

多数单墙是 1 × 3 × 1 m，`scale=1` 合适。最大件大约 4.88 × 4.85 × 2.00 m。BLEND 仍未转换。

### 地牢 FBX

Bones 能读 `Dungeon-assets.fbx`：29967 三角，108 个网格，尺寸 53.38 × 9.97 × 47.80 m。这是一套零件摊在一起的低模包，不是一间单独房间。

转出的 `Dungeon-assets.glb` 有 UV，没有内嵌图。旁边 `texture.png` 只有 128，而且没有进 GLB。这份 GLB 没有拷进 `ready/`。

---

## 5. 哪些能给城市工人摆

可以摆，但必须带上建议 scale：

- 工厂 A，scale 0.03015
- 工厂 B，scale 7.10059
- 教堂 B，scale 0.04775
- 摩天楼，scale 1
- 神庙，scale 4.70588
- 旅馆，scale 0.05580
- 旅社，scale 0.07629
- 16 个地牢墙 GLB，scale 1

不要摆：

- 未缩放的工厂 A / 教堂 B / 旅馆 / 旅社
- 无贴图的 `Dungeon-assets.glb`
- 仍是 BLEND 的地牢源文件和下水道套件

这些都是 Poly by Google 低模整楼，不是摄影测量。教堂 B 比上一批 1370 面教堂面数多一些，仍然不是高模扫描教堂。

---

## 6. 本工人没有做的事

1. 没有改城市场景，没有改 `view/walk`，没有改 `view/assets/city/`。
2. 没有把建议 scale 写进场景。
3. 没有把无贴图的地牢 FBX GLB 标成 city-ready。
4. 没有转换 BLEND，没有安装 Blender。
5. 没有提交 git。

---

## 附：本轮写下或更新的路径

- `C:\World\theword-git\view\assets\packs\hires-city\oga\dungeon-wall-set-1\dungeon_1\*.glb`
- `C:\World\theword-git\view\assets\packs\hires-city\oga\dungeon-assets\Dungeon-assets.glb`
- `C:\World\theword-git\view\assets\packs\hires-city\ready\` 下 7 个扩库楼目录和 `dungeon-wall-set-1\`
- `C:\World\theword-git\view\assets\packs\hires-city\ready\CITY_READY.md`
- `C:\World\theword-git\view\assets\packs\hires-city\_tools\verify-expand.mjs`
- `C:\World\theword-git\view\assets\packs\hires-city\_tools\verify-expand.json`
- `C:\World\theword-git\view\assets\packs\hires-city\_tools\verify-dungeon.json`
- `C:\World\theword-git\docs\reports\20261231\99dabf31-expand.md`
