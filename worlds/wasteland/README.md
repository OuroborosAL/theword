# 高科技都市废土（wasteland）

高科技都市崩溃后的废土末日。八个地点、四个派系，供 theword 世界推演装配。

## 文件

本目录现有下列文件。引擎今日只装载其中一部分；其余是设定说明，供人、画面层与后续开发阅读。

| 文件 | 引擎今日 | 用途 |
|---|---|---|
| `README.md` | 设定说明 | 本目录说明 |
| `partial.yaml` | 装载（`init --partial`） | 时代、世界规则、地点名表；不含角色卡 |
| `af_world.yaml` | 装载 | 世界观六键产物（`version` / `producer` / `world_class` / `world_rules` / `world_baseline` / `world_chain`），JSON 写法（引擎按 JSON 解析） |
| `places.yaml` | 装载 | 地点名表，顺序与 `partial.yaml` 一致 |
| `roads.yaml` | 装载 | 无向道路对，每行 `- [起点, 终点]`。文件在档且可解析时，跨地点移动只走这些道路，按道路跳数计步 |
| `cards.yaml` | 装载 | 角色卡。`location` 必须逐字命中 `places.yaml`；开局 `items` 由装配写入物品层 |
| `light_obs.yaml` | 装载（若拷入运行目录） | 书载光线观察行，每行 `text`（`天黑` / `天亮`）与 `char_start` |
| `roads.notes.yaml` | 设定说明 | 路网补充：室内标记、控制派系、备注、步行耗时。引擎不读本文件，不要把它当作 `roads.yaml` |
| `climate.md` | 设定说明 | 气候档与光线的说明 |
| `inject.txt` | 设定说明 | 导演事件台词，每行一句，供日后 `inject --text` 使用 |
| `items.yaml` | 设定说明 | 具名物品目录（`id` / `name` / `place` / `starter`）。引擎不读本文件；开局具名物品来自 `cards.yaml` |
| `factions.yaml` | 设定说明 | 四派系的目标与禁忌。引擎不读本文件；阵营来自角色卡 `faction` |
| `rumors.yaml` | 设定说明 | 八条开局传闻。引擎不读本文件 |
| `goods.yaml` | 设定说明 | 把净水、电池、口粮、零件映射到 `money` / `food` / `material`。引擎不读本文件；经济只认这三账户 |

把 `light_obs.yaml` 拷入运行目录会把天光固定为最后一行，不再随钟点昼夜交替。需要昼夜循环时不要拷入，或从运行目录删除它。

## 地点

中央车站、废弃商场、地下诊所、数据塔、净水站、黑市巷、屋顶农场、封锁桥。

## 派系

- 残存市政：退守中央车站与封锁桥，发行配给券
- 拾荒帮：占据废弃商场，以废旧元件换物资
- 诊所联盟：在地下诊所救治伤者
- 数据教团：看守仍在供电的数据塔

## 装配步骤

```powershell
# 1. 用部分设定生成配置与运行目录
cargo run -p app -- init --run-dir .\runs\wasteland --config-dir .\configs --partial .\worlds\wasteland\partial.yaml

# 2. 用本目录的世界观、地点表与路网覆盖 init 生成的默认件，并放入角色卡
Copy-Item .\worlds\wasteland\af_world.yaml .\runs\wasteland\af_world.yaml -Force
Copy-Item .\worlds\wasteland\places.yaml   .\runs\wasteland\places.yaml   -Force
Copy-Item .\worlds\wasteland\roads.yaml    .\runs\wasteland\roads.yaml    -Force
Copy-Item .\worlds\wasteland\cards.yaml    .\runs\wasteland\cards.yaml    -Force
# 需要固定天光时再拷 light_obs.yaml；需要昼夜循环则不要拷
# Copy-Item .\worlds\wasteland\light_obs.yaml .\runs\wasteland\light_obs.yaml -Force

# 3. 离线预检
cargo run -p app -- validate --run-dir .\runs\wasteland --config-dir .\configs
```

`init` 会按地点顺序生成一份环状默认 `roads.yaml`，必须用本目录的 `roads.yaml` 覆盖。`init` 默认还会生成两名示例角色；用本目录的 `cards.yaml` 覆盖后即被替换。角色的 `location` 必须取自上面的地点名。

`items.yaml`、`factions.yaml`、`rumors.yaml`、`goods.yaml`、`roads.notes.yaml`、`climate.md`、`inject.txt` 不必拷入运行目录。

## 引擎当前限制

- 移动耗时按道路跳数计算，`roads.notes.yaml` 里的步行耗时尚未接入。
- 室内标记尚未接入；沙尘暴露仍按引擎生成的网格判定。
- 经济只消耗粮食与维持费，没有生产；角色卡的初始 `food` 决定能撑多少回合。
- `items.yaml` / `goods.yaml` 尚未接入；具名物品只从角色卡开局 `items` 进入物品层。
