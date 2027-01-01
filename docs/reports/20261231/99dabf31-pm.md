# 回顾报告 99dabf31 下午

日期：2026-12-31。作者：城市资产工人 `99dabf31`。分支：`mod/gaps-hires-assets`。

早报是 [`99dabf31.md`](99dabf31.md)。那份写到 Windows 摸底、Kenney 入库、地点映射、`urban-extra` 补包和三套缺失贴图回收。本文件只写早报之后的工作：高精度城市废土包 `hires-urban` 的直连暂存、2K 贴图嵌入 GLB、以及进城前的 Bones 验收。

写本文件前重新读了磁盘：`docs/GOLDEN_RULES.md`、`docs/MODULES.md`、`view/assets/packs/hires-urban/MANIFEST.md`、`CITY_READY.md`、`License.txt`、`SOURCE.txt`、`_dl/verify-report.json`、`_dl/fetch-report.json`、`_dl/fetch2-report.json`，并按目录重数 GLB、贴图和许可证。本文件之外没有改任何文件，没有下载，没有提交，没有新开子代理。

---

## 1. 任务和结果

早报之后接到的正式任务有四件。中间还有若干后台下载通知，那些是同一批工作的过程记录，不另算新任务。

### 1.1 高精度城市废土包暂存

用户说已下载资产显得太普通，要求更高精度的城市 / 工业 / 废土 PBR 资产。不要再下 Kenney 套件。只写 `C:\World\theword-git\view\assets\packs\hires-urban\`。不写 `hires-env`、`hires-cast`，不改活场景。

结果：第一批从 Poly Haven 和 ambientCG 入库。Poly Haven 模型按 2K glTF 下载，再用 Node 打成自包含 `*_2k.glb`。第一批是 32 个模型、8 套 Poly Haven 2K 材质、10 套 ambientCG 2K 材质。`_dl/fetch-report.json` 记录 32/32 成功，失败列表为空。

### 1.2 扩大主机探测，并改走直连

用户说下载太慢，并问是否探过更多网站。任务要求探测更多 CC0 / 可再分发主机，优先速度高于 200 KB/s 的主机，不要等 OpenGameArt 大 zip。随后用户追加硬规则：每一次探测和下载都必须直连。清空 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 及其小写形式。`curl.exe` 必须带 `--noproxy "*"`。不走 `127.0.0.1:7897` 或其他代理。

结果：直连重测后，继续只从快主机补第二批。`_dl/fetch2-report.json` 写明 `transport: curl --noproxy *`。第二批再入 32 个 Poly Haven 模型、11 套 Poly Haven 2K 材质、11 套 ambientCG 2K 材质，32/32 成功，失败列表为空。两批合计 64 个嵌入 2K 贴图的 GLB、19 套 Poly Haven 材质、21 套 ambientCG 材质。`MANIFEST.md` 记下直连速度表和失败主机。

直连速度摘要（短样本，单位 KB/s）：

| 主机 | 速度 | 处理 |
| --- | ---: | --- |
| ambientCG CDN | 328–1193 | 使用 |
| Poly Haven 下载 | 281 | 使用 |
| jsDelivr | 262 | 只探测，没有选用城市包 |
| NASA 3D 首页 | 221 | 只打开页面，没有下城市网格 |
| Poly Haven API | 171 | 只用来取文件列表 |
| Quaternius 首页 | 137 | 下载指向 Drive / itch，没有直链 zip |
| ShareTextures | 110 | 低于 200，跳过 |
| CGBookcase | 66–80 | 低于 200，跳过 |
| poly.pizza | 74 | 低于 200，且精度不高于 Kenney |
| OpenGameArt | 34 | 跳过大 zip |
| TextureCan | 17 | 跳过 |
| GitHub raw | 超时 | 跳过 |
| Smithsonian 3D | HTTP 403 | 跳过；公开 API 还给出 Draco GLB |
| 3DTextures | HTTP 403 | 跳过 |

### 1.3 进城前验收 64 个 GLB

城市工人要把 `hires-urban` 的 GLB 拷进 `view/assets/city/`。本工人负责在拷贝前后确认这些 GLB 对 Bones 可用。本工人自己不写 `view/assets/city/`。

检查项：GLB 文件头、贴图嵌入、无外部 uri、无 Draco / meshopt / Basis、贴图边长不超过 2048。记录三角面和文件大小。超过 15 万三角面的立面要标出。坏文件要从本地 sidecar glTF 重打。写 `CITY_READY.md`。文件若有改动再更新 `MANIFEST.md`。

结果：64 个全部通过，0 个失败。没有重打，没有重下。`CITY_READY.md` 按 facade / street / industrial / debris 列出每个 GLB 的字节、三角面、网格数、嵌入图数、最大贴图边长。三个超过 15 万三角面的模型标成 heavy，要求少摆。当时 `MANIFEST.md` 没有因验收改文件，所以没有回写。

### 1.4 写本下午报告

任务要求只写本文件，覆盖早报之后的全部工作，尤其是 `hires-urban` 验收、嵌入 2K GLB、以及 `CITY_READY`。写之前必须重读磁盘。

结果：本文件。写的时候又对 64 个 GLB 做了只读复核，并核对了散装 PBR 图尺寸。

---

## 2. 磁盘证据

核对时刻：2026-12-31 下午。路径都在 `C:\World\theword-git\view\assets\packs\hires-urban\`。

### 2.1 目录和计数

| 项 | 磁盘现状 |
| --- | --- |
| 顶层 | `polyhaven-models/`、`polyhaven-textures/`、`ambientcg-2k/`、`_dl/`、`_probe/`、`MANIFEST.md`、`CITY_READY.md`、`License.txt`、`SOURCE.txt` |
| 模型目录 | 64 |
| `*_2k.glb` | **64** |
| GLB 总字节 | 688,158,472（约 656.3 MB） |
| GLB 内嵌图 | **294**，全部 `bufferView`，无外部 uri |
| GLB 三角面合计 | 1,871,067 |
| Poly Haven 材质目录 | **19** |
| Poly Haven 散装 JPG | **114**，全部 2048×2048 |
| ambientCG 材质目录 | **21** |
| ambientCG 散装图 | **148**，其中 21 张是 512 预览 PNG，PBR 图边长不超过 2048 |
| `License.txt` | 105 |
| `SOURCE.txt` | 105 |
| 本包许可 | 全部 CC0 1.0 |

`MANIFEST.md` 写的合计是 **64 GLB**、**262 张散装 PBR 图**。磁盘上 114 + 148 = 262，与清单一致。

### 2.2 嵌入贴图检查

进城前用 `_dl/verify-glb.mjs` 验收，结果写在 `_dl/verify-report.json`：`total: 64`，`pass: 64`，`fail: 0`。检查内容是：

1. 魔数 `glTF`，版本 2，声明长度等于文件大小
2. JSON 块和 BIN 块都在
3. 每张图都有 `bufferView`，没有外部 `uri`
4. 没有 Draco / meshopt / Basis / KTX2
5. 嵌入图能读出 JPEG 或 PNG 尺寸，边长不超过 2048
6. 至少有一张图

写本报告时又只读复核了一遍：64 通过，0 失败，294 张嵌入图，超边 0，外部 uri 0，压缩扩展 0。`CITY_READY.md` 的结论仍是 **64 pass, 0 fail**。

每个模型目录仍保留 sidecar：`gltf/*.gltf`、`gltf/*.bin`、`gltf/textures/*.jpg`。进城只应拷 `*_2k.glb`，不要拷 `gltf/`、`_dl/`、`_probe/`。

### 2.3 CITY_READY 与 MANIFEST

`CITY_READY.md` 按角色列出 64 个可拷贝 GLB：

| 角色 | 数量 |
| --- | ---: |
| facade | 10 |
| street | 18 |
| industrial | 27 |
| debris | 9 |

超过 15 万三角面、要求少摆的三个模型：

| 模型 | 三角面 | 字节 |
| --- | ---: | ---: |
| `modular_urban_apartments_facade` | 270045 | 41311708 |
| `modular_electricity_poles` | 200610 | 25856760 |
| `modular_factory_facade` | 175014 | 51747092 |

`CITY_READY.md` 还写明：灯和小杂物可以 ghost；立面和铁门保持实体。

`MANIFEST.md` 是总清单。它记录来源、许可、两批下载、直连速度、失败主机、Bones 注意点。第一批模型表只列了 32 个名字，第二批 32 个名字写在 “New downloads” 段。完整 64 行以 `CITY_READY.md` 为准。

根目录 `License.txt` 和 `SOURCE.txt` 指向 Poly Haven 与 ambientCG。每个子目录也有自己的许可和来源。`street_lamp_01/SOURCE.txt` 写明作者 Josh Dean、下载分辨率 2k、源站最大分辨率 8192×8192、GLB 由 2k glTF 嵌入而成。4K/8K 原图没有下载。

### 2.4 写报告时别人已经拷走的子集

本工人没有写 `view/assets/city/`。写本文件时磁盘上已经能看到城市工人的拷贝，只作旁证：

- `view/assets/city/` 下现有 **52** 个 `*_2k.glb`
- 其中 **51** 个来自本包，字节大小与 `hires-urban` 源文件一致
- 另有 `overhead_crane_2k.glb`，本包 64 个模型里没有这个名字
- 本包还有 **13** 个 GLB 尚未出现在 `city/`：`barrel_stove`、`boombox`、`caged_hanging_light`、`industrial_caged_sconce`、`metal_jerrycan`、`modular_pipes_plastic_01`、`mounted_fluorescent_lights`、`pull_chain_light_socket`、`rusted_wheel_rim_02`、`security_camera_02`、`small_lpg_tank`、`spray_paint_bottles_02`、`WetFloorSign_01`
- `view/assets/world_wasteland_city.scene` 已引用 `city/hires/..._2k.glb`，共 75 处。场景改动不是本工人做的
- `docs/reports/20261231/MASTER.md` 仍写 `city/hires` 引用 28 个嵌贴图 GLB。那是更早的核对。当前磁盘是 52 个 `*_2k.glb`

---

## 3. 问题、解决办法、仍未使用的模型

### 3.1 已经处理的问题

| 问题 | 处理 | 现状 |
| --- | --- | --- |
| 用户觉得已有 Kenney / 低模太普通 | 改收 Poly Haven 摄影测量 / 高模 PBR 和 2K 材质，不再下 Kenney | `hires-urban` 64 个 2K GLB 已在盘上 |
| 第一批只走了 Poly Haven 和 ambientCG，网站太窄 | 按任务探测更多主机并测速 | 速度表写进 `MANIFEST.md`。真正补货仍主要来自这两家快主机 |
| 下载走本机代理，速度不稳 | 清空代理环境变量，全部改 `curl.exe --noproxy "*"` | 第二批 `fetch2-report.json` 写明直连 |
| 慢主机拖住探测 | 单主机 12–15 秒超时；低于 200 KB/s、403、超时的主机跳过 | OpenGameArt 大 zip 没有再开 |
| `fetch2.mjs` 用截断 hex 做 API 缓存键 | 停进程，删掉被覆盖的缓存和坏目录，改用完整 hex，再续下 | 第二批 32 个模型没有再串到 `asphalt_04` |
| 15 主机探测循环卡在超时地址 | 停掉挂起进程，改成单主机短超时探测 | 直连速度表补齐 |
| Poly Haven 源文件是 glTF 加旁边贴图 | Node 把 2K 图打进 GLB 的 BIN 块 | 64 个 GLB 都能独立加载贴图 |
| Poly Haven 原图到 4K/8K | 只下 2K | 嵌入图和散装图都不超过 2048 |
| Smithsonian 公开模型带 Draco | 整站跳过 | 本包没有 Draco |
| Quaternius 页面没有直链 zip | 不从 Drive / itch 绕 | 本包没有 Quaternius |
| NASA 3D 是航天器 | 不当城市废土 dressing | 没有下 NASA 网格 |
| 三个模型三角面过高 | 在 `CITY_READY.md` 标 heavy | 城市工人后来仍拷了这三个，场景里公寓立面和电杆都有引用。少摆仍是摆放约束 |

### 3.2 写报告时仍开放的问题

1. **`modular_street_seating` 有第二套 UV。** 16 个 primitive 里，`seat` 和 `seat_bench` 带 `TEXCOORD_1`。进城验收脚本当时没有把 “只用 `TEXCOORD_0`” 算作失败，所以 `CITY_READY.md` 仍写 64 pass。黄金规则和后续 Bones 约束要求只用 `TEXCOORD_0`。场景已经引用了 `city/hires/modular_street_seating/modular_street_seating_2k.glb`。本报告任务不许改其他文件，所以没有重打这个 GLB，也没有改 `CITY_READY.md`。
2. **散装 PBR 图还不是网格。** 19 套 Poly Haven 材质和 21 套 ambientCG 材质在盘上，给地面和墙以后用。本工人没有把它们贴进场景。
3. **13 个已验收 GLB 还没进 `city/`。** 名单见 2.4。它们在 `CITY_READY.md` 里都是 ready。
4. **`MASTER.md` 的 28 个引用数已经落后于磁盘。** 本任务不许改那份文件。
5. **没有做原生截图验收。** 文件在、GLB 能解析、贴图已嵌入，这三步有磁盘证据。画面上能不能认出来，要靠步行 exe 截图。本工人没有跑。

### 3.3 仍未下载、也未使用的模型

Poly Haven 目录里，和城市 / 工业沾边、但本包没有下载的名字还有一批。下面这些对废土街景仍可能有用，留给以后的暂存工人：

- 工具与维修：`adjustable_wrench`、`bolt_cutters_01`、`crowbar_01`、`pipe_wrench`、`sledgehammer_01`、`metal_toolbox`、`metal_tool_chest`、`tool_cart`、`portable_welding_cart`、`old_military_compressor`
- 箱桶与容器：`ammo_box`、`plastic_crate_01`、`plastic_crate_02`、`wooden_crate_01`、`wooden_crate_02`、`wooden_military_crate`、`oil_tin`、`small_oil_can_01`、`industrial_pastic_container`、`wine_barrel_01`
- 灯与街道：`industrial_pipe_lamp`、`fire_alarm`、`Lantern_01`、`lifebuoy`、`outdoor_table_chair_set_01`、`bench_vice_01`
- 防护与废土道具：`old_gas_mask`、`spray_paint_bottles`、`propane_torch_02`
- 结构：`overhead_crane`、`steel_frame_shelves_02`、`modular_fort_01`、`large_castle_door`

`overhead_crane` 本包没有下。写报告时 `view/assets/city/hires/overhead_crane/overhead_crane_2k.glb` 已经在盘上，来源不是本工人这次的 64 个文件。

明确不适合本包、因此没有下的：Kenney 再下一遍、商业拆包、Sketchfab 登录墙、Smithsonian Draco 模型、NASA 航天器、Quaternius 无直链包、低于 200 KB/s 的主机大文件。

---

## 4. 经验，给后面真正大型任务用

1. **Bones 读 GLB 时，不会自动带上旁边的贴图。** Poly Haven 源文件是 `gltf` 加 `textures/*.jpg`。场景要用的模型必须把图嵌进 GLB 的 `bufferView`。只把 sidecar 文件夹拷进城，画面上仍可能是白模。
2. **进城 GLB 不要 Draco、不要 meshopt、不要 Basis / KTX2。** Smithsonian 公开 API 给的就是 Draco GLB，所以整站跳过。验收时要读 `extensionsUsed` 和 `extensionsRequired`。
3. **网格只用 `TEXCOORD_0`。** 写本报告时复核发现 `modular_street_seating` 仍带 `TEXCOORD_1`。以后的验收脚本要把这一条算进失败条件，不能只查文件头和贴图边长。
4. **贴图边长不超过 2048。** Poly Haven 原图可以到 8K。本包只下 2K，嵌入后再读 JPEG/PNG 尺寸。ambientCG 的 512 PNG 是预览图，不是 PBR 图。
5. **所有下载走直连。** 清空 `HTTP_PROXY`、`HTTPS_PROXY`、`ALL_PROXY` 及其小写形式。`curl` 加 `--noproxy "*"`。不走 `127.0.0.1:7897`。Node `fetch` 和 `Invoke-WebRequest` 也不能走代理。
6. **先测速，再拉大文件。** 这台机器上，高于 200 KB/s 的主机才值得下。OpenGameArt 约 34 KB/s，TextureCan 约 17 KB/s，poly.pizza 约 74 KB/s。慢主机上的大 zip 会把整天耗掉。
7. **API 缓存键不能截断。** `fetch2.mjs` 曾把 URL hex 切成 24 字符，多个 Poly Haven 文件表互相覆盖。缓存键要用完整标识。
8. **下载成功只证明文件在。** 黄金规则把四件事分开：文件在、能加载、能上色、画面认得出来。本工人做到了文件在、GLB 可解析、贴图已嵌入、边长合格。进城、摆放、截图是后面的门。
9. **重模型要单独标出来。** 公寓立面 27 万三角面、电杆 20 万、厂房立面 17.5 万。能进城，也必须少摆。验收清单要把字节和三角面一起写下，摆放工人才能看见。
10. **暂存库和场景子集要分开。** 本工人只写 `hires-urban`。城市工人拷 `*_2k.glb` 进 `city/hires/`。不要拷 `_dl/`、`_probe/`、sidecar `gltf/`。
11. **写结论前必须重新读盘。** 写本报告时，城市工人已经拷走 51 个本包 GLB，场景也已经引用 `city/hires`。早报和 `MASTER.md` 里的旧计数不能直接当现状。
12. **许可和来源跟资产走。** 每个模型、每套材质都留 `License.txt` 和 `SOURCE.txt`。CC0 仍要能指出作者。

---

## 5. 本工人没有做的事

1. **没有写 `view/assets/city/`。** 当前 `city/hires` 里的拷贝是城市工人做的。
2. **没有改 `view/assets/world_wasteland_city.scene`。** 场景里的 hires 引用不是本工人写的。
3. **没有写 `hires-env`、`hires-cast`、`urban-extra`、`city-wasteland`、`crates/`、`runs/`。**
4. **没有再下 Kenney 套件。**
5. **没有下载 4K/8K 原图。**
6. **没有把散装 PBR 材质贴进场景，也没有把它们打成网格。**
7. **没有重打 `modular_street_seating` 去掉 `TEXCOORD_1`。** 验收当时没把这一条算失败；本报告任务又不许改其他文件。
8. **没有编译、没有启动 `theword_walk.exe`，没有跑 `BONES_HEADLESS` / `BONES_FRAMES` / `BONES_SHOT`。**
9. **没有做原生截图验收。** 没有跑浏览器、WASM、Playwright，也没有跑 `tools/bones screenshot`。
10. **没有提交 git，没有推送，没有新开子代理。**
11. **写本报告时没有下载任何文件，没有改 `MANIFEST.md`、`CITY_READY.md` 或其他路径。**
12. **没有清理 `_dl/` 和 `_probe/`。** 这两处是下载缓存和探测样本，进城时不要拷。

---

## 附：本阶段写下或更新过的主要路径

下载与打包阶段：

- `C:\World\theword-git\view\assets\packs\hires-urban\` 下 64 个 Poly Haven 模型目录、19 套 Poly Haven 材质、21 套 ambientCG 材质
- `C:\World\theword-git\view\assets\packs\hires-urban\MANIFEST.md`
- `C:\World\theword-git\view\assets\packs\hires-urban\License.txt`
- `C:\World\theword-git\view\assets\packs\hires-urban\SOURCE.txt`
- `C:\World\theword-git\view\assets\packs\hires-urban\_dl\` 下的 `fetch.mjs`、`fetch2.mjs`、`verify-glb.mjs`、`write-city-ready.mjs` 和对应报告
- `C:\World\theword-git\view\assets\packs\hires-urban\_probe\` 下的直连测速样本

验收阶段：

- `C:\World\theword-git\view\assets\packs\hires-urban\CITY_READY.md`
- `C:\World\theword-git\view\assets\packs\hires-urban\_dl\verify-report.json`

本文件：

- `C:\World\theword-git\docs\reports\20261231\99dabf31-pm.md`

早报路径仍是 `C:\World\theword-git\docs\reports\20261231\99dabf31.md`。本报告没有改那份早报。
