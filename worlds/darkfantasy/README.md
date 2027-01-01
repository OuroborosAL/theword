# 黑暗奇幻中世纪

theword 开局装配件。八个地点、八名角色、四个派系。

## 设定

- 时代：黑暗奇幻中世纪
- 地点：城堡门、礼拜堂、铁匠铺、沼泽渡口、墓园、酒馆、法师塔、绞刑场
- 阵营：领主卫队、教会、流亡者、墓穴教团
- 角色：韩铁衣、沈无咎、白疏桐、陆青灯、裴渡、阿萝、乌檀、聂骨

## 文件

本目录现有文件如下。

| 文件 | 引擎是否装载 | 用途 |
|---|---|---|
| `README.md` | 否 | 本说明 |
| `partial.yaml` | 仅 `init --partial` | 部分设定：`era`、`world_rules`、`places`。不含角色卡。 |
| `af_world.yaml` | 是（运行目录） | 世界观六键产物。内容是 JSON（`worldview::load` 按 JSON 解析）。`version` 必须等于 `SCHEMA_VERSION`（当前为 `1`）。 |
| `places.yaml` | 是（运行目录） | 地点名表，顺序即装配格索引。角色卡 `location` 必须逐字命中此表。 |
| `roads.yaml` | 是（运行目录，文件在档时） | 无向道路对。文件在档且可解析时，跨地点移动只走这些边，按道路跳数计步。 |
| `cards.yaml` | 是（运行目录） | 角色卡。含 `name`、`location`、`faction`、`assets`、`items`、`persona`。 |
| `light_obs.yaml` | 是（运行目录，文件在档时） | 书载光线观察行，每行 `text`（`天黑` / `天亮`）与 `char_start`。 |
| `items.yaml` | 否，设定笔记 | 具名物品目录。引擎开局物品只读 `cards.yaml` 的 `items`。 |
| `goods.yaml` | 否，设定笔记 | 常备货与引擎科目 `钱` / `粮食` / `物料` 的对照。 |
| `factions.yaml` | 否，设定笔记 | 四派系的目标与禁忌。引擎阵营只读角色卡 `faction` 字段。 |
| `rumors.yaml` | 否，设定笔记 | 八条开局谣言。引擎不会自动写入角色 `whispers`。 |
| `climate.md` | 否，设定笔记 | 气候档与光线说明。气候事实以 `af_world.yaml` 的 `world_baseline.气候` 为准。 |
| `inject.txt` | 否，设定笔记 | 导演事件台词，每行一句，供日后 `inject --text` 使用。 |

`af_world.yaml` 六键：`version`、`producer`、`world_class`、`world_rules`、`world_baseline`、`world_chain`。气候档使用观察面闭集字面 `多雨`。

引擎今日从运行目录装载：`af_world.yaml`、`places.yaml`、`cards.yaml`；若在档还装载 `roads.yaml` 与 `light_obs.yaml`。`partial.yaml` 只在 `init --partial` 时读取。`items.yaml`、`goods.yaml`、`factions.yaml`、`rumors.yaml` 以及 `climate.md`、`inject.txt`、`README.md` 都是设定笔记，拷进运行目录也不会被装配。

把 `light_obs.yaml` 拷入运行目录会把天光固定为最后一行，不再昼夜交替；需要昼夜循环时不要拷入，或从运行目录删除它。当前最后一行为 `天亮`。

## 初始化

`init --partial` 会按部分设定生成默认 `af_world.yaml`、`places.yaml`、环状 `roads.yaml`，并写入默认角色卡。要用本目录的正式装配件，在 `init` 之后覆盖运行目录中的对应文件：

```powershell
$run = Join-Path $env:TEMP "darkfantasy-run"
$cfg = Join-Path $env:TEMP "darkfantasy-cfg"
.\target\debug\app.exe init --run-dir $run --config-dir $cfg --partial .\worlds\darkfantasy\partial.yaml --force
Copy-Item .\worlds\darkfantasy\af_world.yaml, .\worlds\darkfantasy\places.yaml, .\worlds\darkfantasy\roads.yaml, .\worlds\darkfantasy\cards.yaml $run
.\target\debug\app.exe validate --run-dir $run --config-dir $cfg
```

角色卡地点只能使用上述八个地名；阵营使用上述四个名称。
