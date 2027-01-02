# view/assets/packs — 资产来源与部署清单

日期：2027-01-02（阶段 7 收口）。
本目录是**加工车间 / 下载来源**，不是游戏直接加载目录；游戏运行时只加载 `view/assets/city/`、`view/assets/souls-cast/`、`view/assets/creatures/`、`view/assets/kenney/`、`view/assets/sounds/` 等子集。
本目录整体**未纳入 git**（`hires-*` 等大文件）。

| 目录 | 文件数 | 大小 | 来源 / 许可 | 部署到 | 可否删除 |
| --- | ---: | ---: | --- | --- | --- |
| `found/` | 168 | 1.4 MB | poly.pizza / Quaternius / Kenney 等 CC0（原 `view/assets/packs/found`） | 早期参考/未进场景 | 参考用，建议保留 |
| `hires-cast/` | 399 | 2741.3 MB | Poly Haven / Sketchfab 等 CC0 角色高模（`souls-cast` 加工来源） | `view/assets/souls-cast/` 子集 | 源包，可删但以后无法重新导出 |
| `hires-creatures/` | 32 | 22.0 MB | CC0 生物/怪兽（`view/assets/creatures/` 来源） | `view/assets/creatures/` | 源包，建议保留 |
| `hires-city/` | 478 | 791.8 MB | Poly Haven 等 CC0 城市件（`city/hires/` 来源） | `view/assets/city/hires/` | 源包，可删但以后无法重新导出 |
| `hires-env/` | 686 | 1193.9 MB | Poly Haven 等 CC0 环境/街道件（阶段 2 换装来源） | `view/assets/city/hires/` 等 | 源包，可删但以后无法重新导出 |
| `hires-urban/` | 1037 | 1988.1 MB | Poly Haven 等 CC0 城市/建筑件（阶段 2 换装来源） | `view/assets/city/hires/` 等 | 源包，可删但以后无法重新导出 |
| `souls-cast/` | 980 | 304.0 MB | 角色/武器源（Rocketbox CC0、Quaternius 等；见各目录 SOURCE/License） | `view/assets/souls-cast/` | 源包，可删但以后无法重新导出 |
| `darkfantasy-hires/` | 288 | 314.3 MB | 阶段 7 新增：Poly Haven / OpenGameArt CC0 高模（51 项，30 个 GLB；来源/许可/检查见 `darkfantasy-hires/MANIFEST.md`） | 待接入 `view/assets/city/`（阶段 7 之后） | 源包，建议保留 |

> 各源包内的 `SOURCE.txt` / `License.txt` / `MODELS.csv` 为逐条来源与许可。
> 下载一律直连（清空代理，`curl.exe --noproxy "*"`），遵守 `docs/GOLDEN_RULES.md` 第 5 节。
> 进游戏的 GLB 要求：贴图内嵌、≤2048、仅 `TEXCOORD_0`、无 Draco/meshopt/Basis（详见 GOLDEN_RULES §5）。
