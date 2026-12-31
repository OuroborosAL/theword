# 高精度环境包暂存

目录：`C:\World\theword-git\view\assets\packs\hires-env\`

只暂存，没有解压进 `view/assets/city` 或现场场景目录。

下载日期：2026-12-31。本轮交付文件均用 `curl.exe --noproxy "*"` 直连下载。代理环境变量已清空。

2026-12-31 下午把可用 glTF 打成自包含 GLB，输出在 `packed/`。源 glTF、`.bin` 和旁边贴图仍留在原包目录。

| 包 | 来源 | 许可 | 文件 | GLB | glTF | 其他网格 | 贴图 |
|---|---|---|---:|---:|---:|---|---|
| `polyhaven-urban-facades` | https://polyhaven.com/models | CC0 1.0 | 101 | 0 | 11 | — | 77 张 2K JPG，在各模型 `textures/` |
| `polyhaven-street-props` | https://polyhaven.com/models | CC0 1.0 | 87 | 0 | 14 | — | 57 张 2K JPG |
| `polyhaven-industrial` | https://polyhaven.com/models | CC0 1.0 | 62 | 0 | 10 | — | 40 张 2K JPG |
| `oga-pbr-textured-building` | https://opengameart.org/content/pbr-textured-building | CC-BY 4.0，作者 volkanongun | 18 | 0 | 1 | — | 12 张 PNG |
| `oga-pbr-industrial` | https://opengameart.org/content/pbr-industrial-asset-pack | CC0 1.0，作者 a52 | 229 | 0 | 0 | 2 BLEND | 原图保留；超 2048 的图另有 `_2048/` |
| `oga-pbr-industrial-baked` | https://opengameart.org/content/pbr-industrial-asset-pack | CC0 1.0，作者 a52 | 114 | 0 | 0 | 1 BLEND | 烘焙图；超 2048 的图另有 `_2048/` |
| `ambientcg-2k-ground` | https://ambientcg.com/ | CC0 1.0 | 33 | 0 | 0 | 1 预览 BLEND | 27 张 2K 图 |
| `packed` | 由上面 36 个 glTF 打包 | 随源包 | 38 | 36 | 0 | — | 贴图已嵌进 GLB |

合计：源包仍是 7 个。可给 Bones 直接读的自包含网格是 **36 个 GLB**。源 glTF 仍是 36 个。

## 打包结果

工具：`_tools/pack_glb.mjs`，按 `hires-urban` 已有的 Node 打包写法，把 sidecar 缓冲和贴图嵌进 GLB。验收：`_tools/verify_glb.mjs`。报告：`packed/PACK_REPORT.json`、`packed/VERIFY.json`。

验收项：文件头 `glTF`、版本 2、BIN 块、每张图都有 `bufferView`、没有外部 uri、没有 Draco / meshopt / Basis、贴图边长不超过 2048。

36 个全部通过。失败文件：无。最大贴图边长 2048。

| GLB | 源 | 字节 | 嵌入图 | 网格 | UV |
|---|---|---:|---:|---:|---:|
| `packed/polyhaven-urban-facades/modular_urban_apartments_facade_2k.glb` | 同名 glTF | 41311708 | 12 | 147 | 1 |
| `packed/polyhaven-urban-facades/modular_factory_facade_2k.glb` | 同名 glTF | 51747092 | 16 | 192 | 1 |
| `packed/polyhaven-urban-facades/modular_fire_escape_2k.glb` | 同名 glTF | 16771964 | 6 | 7 | 1 |
| `packed/polyhaven-urban-facades/modular_chainlink_fence_2k.glb` | 同名 glTF | 16203736 | 6 | 20 | 1 |
| `packed/polyhaven-urban-facades/modular_electricity_poles_2k.glb` | 同名 glTF | 25856760 | 6 | 103 | 1 |
| `packed/polyhaven-urban-facades/modular_metal_gutter_2k.glb` | 同名 glTF | 6361056 | 3 | 12 | 1 |
| `packed/polyhaven-urban-facades/modular_airduct_circular_01_2k.glb` | 同名 glTF | 5884492 | 3 | 16 | 1 |
| `packed/polyhaven-urban-facades/modular_airduct_rectangular_01_2k.glb` | 同名 glTF | 4810612 | 6 | 18 | 1 |
| `packed/polyhaven-urban-facades/rollershutter_door_2k.glb` | 同名 glTF | 8663456 | 4 | 2 | 1 |
| `packed/polyhaven-urban-facades/rollershutter_window_01_2k.glb` | 同名 glTF | 8426892 | 4 | 2 | 1 |
| `packed/polyhaven-urban-facades/modular_street_seating_2k.glb` | 同名 glTF | 26413824 | 12 | 16 | **2** |
| `packed/polyhaven-street-props/street_lamp_01_2k.glb` | 同名 glTF | 6900596 | 4 | 1 | 1 |
| `packed/polyhaven-street-props/street_lamp_02_2k.glb` | 同名 glTF | 6085124 | 4 | 1 | 1 |
| `packed/polyhaven-street-props/fire_hydrant_2k.glb` | 同名 glTF | 14681060 | 6 | 10 | 1 |
| `packed/polyhaven-street-props/concrete_road_barrier_2k.glb` | 同名 glTF | 10969388 | 3 | 1 | 1 |
| `packed/polyhaven-street-props/concrete_road_barrier_02_2k.glb` | 同名 glTF | 9831460 | 3 | 1 | 1 |
| `packed/polyhaven-street-props/water_manhole_cover_2k.glb` | 同名 glTF | 7954336 | 3 | 2 | 1 |
| `packed/polyhaven-street-props/metal_trash_can_2k.glb` | 同名 glTF | 17469680 | 6 | 8 | 1 |
| `packed/polyhaven-street-props/utility_box_01_2k.glb` | 同名 glTF | 7053680 | 3 | 1 | 1 |
| `packed/polyhaven-street-props/utility_box_02_2k.glb` | 同名 glTF | 7096040 | 3 | 1 | 1 |
| `packed/polyhaven-street-props/security_camera_01_2k.glb` | 同名 glTF | 6976996 | 4 | 1 | 1 |
| `packed/polyhaven-street-props/exterior_aircon_unit_2k.glb` | 同名 glTF | 25432808 | 12 | 2 | 1 |
| `packed/polyhaven-street-props/covered_car_2k.glb` | 同名 glTF | 8052568 | 3 | 5 | 1 |
| `packed/polyhaven-street-props/old_tyre_2k.glb` | 同名 glTF | 8669876 | 3 | 1 | 1 |
| `packed/polyhaven-street-props/rusted_wheel_rim_01_2k.glb` | 同名 glTF | 7702828 | 3 | 1 | 1 |
| `packed/polyhaven-industrial/Barrel_01_2k.glb` | 同名 glTF | 2386236 | 3 | 1 | 1 |
| `packed/polyhaven-industrial/barrel_03_2k.glb` | 同名 glTF | 2080308 | 3 | 1 | 1 |
| `packed/polyhaven-industrial/portable_generator_2k.glb` | 同名 glTF | 12452184 | 5 | 4 | 1 |
| `packed/polyhaven-industrial/propane_tank_2k.glb` | 同名 glTF | 7894940 | 3 | 1 | 1 |
| `packed/polyhaven-industrial/power_box_01_2k.glb` | 同名 glTF | 8414248 | 3 | 2 | 1 |
| `packed/polyhaven-industrial/modular_industrial_pipes_01_2k.glb` | 同名 glTF | 16611292 | 6 | 8 | 1 |
| `packed/polyhaven-industrial/modular_electric_cables_2k.glb` | 同名 glTF | 17626900 | 6 | 49 | 1 |
| `packed/polyhaven-industrial/steel_frame_shelves_01_2k.glb` | 同名 glTF | 5567916 | 3 | 1 | 1 |
| `packed/polyhaven-industrial/overhead_crane_2k.glb` | 同名 glTF | 19429692 | 6 | 3 | 1 |
| `packed/polyhaven-industrial/cardboard_box_01_2k.glb` | 同名 glTF | 6686740 | 3 | 1 | 1 |
| `packed/oga-pbr-textured-building/pbr_textured_building.glb` | `scene.gltf` | 11537268 | 12 | 7 | 1 |

`packed/` 合计约 468 MB。

## 比 Kenney 更高精度的地方

- Poly Haven 模型带独立漫反射、法线、ARM 贴图，是照片扫描级 PBR，不是 Kenney 的单张 colormap。
- 公寓立面约 27 万三角，工厂立面约 17.5 万三角，电线杆集约 20 万三角。Kenney 楼通常是低模加一张色板。
- 街道件包括消防栓、路灯、水泥路障、井盖、空调外机、监控、盖布车、旧轮胎。
- ambientCG 地面图是 2K，边长 2048。

## Bones 风险

- 城市以后应拷 `packed/` 里的 GLB。Bones 读 GLB 时不会自动带上旁边的贴图。
- 源 glTF 仍要带着 `textures/` 或同目录图片才能完整上色。
- 这 36 个 GLB 没有 Draco、meshopt、Basis。嵌入图边长不超过 2048。
- `modular_street_seating_2k.glb` 仍带 `TEXCOORD_1`。Bones 只使用一套 UV。已打包，进城前要截图看贴图是否错位。
- OpenGameArt 工业包只有 `.blend` 和贴图，没有 FBX/OBJ/glTF。本机没有 Blender，这两包仍标未转换，不能写进 `.scene`。
- 工业包原图里，`big_tank` 和 `smokestack` 一边是 4096。Bones 上限是 2048，应使用 `_2048/` 副本。
- 工厂立面 GLB 约 51.7 MB，公寓立面约 41.3 MB。进城后要看加载和绘制批次。
- 打包成功只说明 GLB 自包含。还没有进城，也没有截图。

## 还没转换的缺口

- `oga-pbr-industrial`：2 个 BLEND，未转换。
- `oga-pbr-industrial-baked`：1 个 BLEND，未转换。
- `ambientcg-2k-ground`：地面贴图，不是网格；预览 BLEND 不需要进城。
- 源 glTF 没有删。它们仍依赖旁边贴图。

## 城市以后可拷

从 `packed/` 拷 GLB 即可，不必再带 `textures/`。

优先可拷：

- 立面与结构：公寓立面、工厂立面、消防梯、铁丝网、电线杆、天沟、圆/方风管、卷帘门、卷帘窗
- 街道：两盏路灯、消防栓、两套路障、井盖、垃圾桶、两个电箱、监控、空调外机、盖布车、旧轮胎、锈轮毂
- 工业：两只桶、发电机、丙烷罐、电箱、工业管、电缆、货架、天车、纸箱
- 建筑：`pbr_textured_building.glb`。许可是 CC-BY 4.0，作者 volkanongun，进城要留署名

慎用：`modular_street_seating_2k.glb`，有第二套 UV。

先不要拷：两个工业 BLEND 包。地面可用 `ambientcg-2k-ground` 的 2K 图，那是贴图，不是 GLB。

## 许可

- Poly Haven：CC0。各包有 `LICENSE.txt` 和 `SOURCE.txt`。
- ambientCG：CC0。
- a52 工业包：OpenGameArt 页标 CC0。
- PBR 建筑：CC-BY 4.0。作者 volkanongun。`MODELS.csv` 已留署名。打包后的 GLB 仍用这份署名。

## 主机

直连探测：

- Poly Haven 下载：2K 样图约 176 KB/s。
- ambientCG 文件：约 588 KB/s 到 958 KB/s。
- OpenGameArt 文件：大约 27 KB/s 到 39 KB/s。
- poly.pizza、kenney.nl、quaternius.com 页面能开。本轮按任务跳过更多 Kenney。
- `drive.google.com`、`quaternius.itch.io` 直连超时。
- `3d.si.edu` 返回 403。
- `dl.polyhaven.org` 根路径返回 521，具体文件地址可用。
- 本机没有 Blender，工业 BLEND 未转换。
