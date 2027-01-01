# 回顾报告 157b3ac7 扩库

日期：2026-12-31。作者：环境包工人 `157b3ac7`。分支：`mod/gaps-hires-assets`。

任务：继续收高精度、可再分发的大建筑、整栋楼、地下件。只写 `view/assets/packs/hires-city/`。不改场景，不改 `view/walk`，不改 `view/assets/city`。不提交。不新开子代理。

写本文件前重读了磁盘。`ready/` 仍由 `99dabf31` 维护，本工人没有改。

---

## 1. 结果

下载全部直连。本轮速度：poly.pizza 可用，OpenGameArt 约 18 KB/s，Poly Haven 下载约 99 KB/s。jsDelivr / GitHub raw 过慢。Sketchfab 空响应。Smithsonian 403。

新收到、带贴图和 UV 的整栋 GLB 有工厂、教堂、摩天楼、神庙、旅馆、旅社。地下收到地牢墙 OBJ 和一份地牢 FBX。超过约 80 MB 的包只记录，没有下载。

教堂 B 和旅馆原贴图是 4096，已缩到 2048。多栋 Poly by Google 楼的原始包围盒大于 420 m 城，不能按 `scale=1` 直接摆。

---

## 2. 可交给 99dabf31 复核的新 GLB

| 路径 | 字节 | 尺寸 m | 许可 |
| --- | ---: | --- | --- |
| `polypizza/factory-polygoogle-a/factory.glb` | 1211600 | 792.12 x 796.15 x 656.24 | CC BY 3.0，Poly by Google |
| `polypizza/factory-polygoogle-b/factory.glb` | 287572 | 1.82 x 1.69 x 1.39 | CC BY 3.0，Poly by Google |
| `polypizza/church-polygoogle-b/church.glb` | 459956 | 574.13 x 670.09 x 230.34 | CC BY 3.0，Poly by Google |
| `polypizza/skyscraper-polygoogle/skyscraper.glb` | 2329508 | 6.72 x 32.08 x 10.26 | CC BY 3.0，Poly by Google |
| `polypizza/temple-polygoogle/temple.glb` | 383952 | 1.50 x 2.55 x 1.01 | CC BY 3.0，Poly by Google |
| `polypizza/hotel-polygoogle/hotel.glb` | 1093784 | 676.19 x 645.20 x 344.82 | CC BY 3.0，Poly by Google |
| `polypizza/hostel-polygoogle/hostel.glb` | 284552 | 395.44 x 235.93 x 331.72 | CC BY 3.0，Poly by Google |

这些文件抽查有 UV、有内嵌贴图、贴图边长不超过 2048。工厂 A、教堂 B、旅馆、旅社要先缩放到城里尺度。工厂 B 和神庙要放大。摩天楼高度约 32 m，只有 414 三角。

---

## 3. 地下件

- `oga/dungeon-wall-set-1/`：16 个 OBJ，1024 砖墙贴图。原包缺 MTL，已补。BLEND 未转换。
- `oga/dungeon-assets/Dungeon-assets.fbx`：CC0，777228 字节。贴图 128。页面写明 lowpoly。Bones 可试读 FBX。

下水道 BLEND 套件仍未转换。本机没有 Blender。

---

## 4. 还不能直接进城

- 原始尺寸过大的工厂 A、教堂 B、旅馆、旅社。
- 过小的工厂 B、神庙。
- 地牢 OBJ 要先确认 MTL 和贴图能被加载。
- 地牢 FBX 要先转成自包含 GLB，且贴图只有 128。
- 高楼 `楼.glb` 没有内嵌贴图。
- 无贴图下载件不进城。
- 超过 80 MB 未下：未完工建筑包 99986668 字节、矿洞套件 100757897 字节、HQ 楼 125795448 字节。矿洞套件带 glTF/FBX，是目前最接近可用地下综合体的大包。

---

## 5. 失败主机

- OpenGameArt 约 18 KB/s，大 zip 未继续。
- jsDelivr 约 1 KB/s，GitHub raw 约 3 KB/s。
- Sketchfab HTTP 202，0 字节。
- Smithsonian HTTP 403。

清单已更新到 `view/assets/packs/hires-city/MANIFEST.md`。
