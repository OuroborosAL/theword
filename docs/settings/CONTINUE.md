# 未完成项统筹

日期：2026-12-31。对照磁盘重排。观察者和本地 LLM 推演一起搁置，不再推进。不提交 git，除非用户另外要求。

以后开工先读 [`docs/GOLDEN_RULES.md`](../GOLDEN_RULES.md) 和 [`docs/MODULES.md`](../MODULES.md)。本文件只保留步行切片的现场缺口。

## 已经站住的

- 入口 A：观察者窗口、两套 50 回合离线局、导演 inject / rewind。已搁置，不再推进。
- 入口 B：`theword_walk.exe` 时间戳 2026-12-31 15:49:07。加载 `world_wasteland_city`。灰港出生。玩家是 Quaternius Adventurer，身高 1.78 m，右手大剑能在战斗截图里看见。
- 敌人 3 名：灰港 Punk `(2.4, 86.5)`、车站广场 Witch `(4.0, -146.0)`、黑市巷 Soldier `(130.0, 101.5)`。三处都已锁定并打倒。锁定打最近的活人。玩家倒下后三人重置。
- D2：贴楼时 `keep_shot` 把镜头转到更空的一侧。塔楼南面 `z≈-164` 与诊所墙截图里角色可读，墙未占满画面。
- D5：大剑侧视能看出剑面和护手。Witch 与 Soldier 侧视能认出右手斧。截图 `build\theword_walk_d5_witch.png`、`d5_soldier.png`。
- 车站广场已打开。脚本能走过旧卡点 `z≈-150`，HUD 读中央车站。
- E3：八个地标都能走到 HUD。原生脚本截图 `build\theword_walk_e3_*.png`。
- E4：不看 HUD 也能认出灰港、车站枢纽、工业带、封锁高架。商场街面能看见空广告牌架和店面残壳。农场台地能看见水塔、料斗和太阳能板。原生截图 `build\theword_walk_gap_mall.png`、`gap_farm.png`。
- E5：主脊 `x=0`、东西干道 `z=48`、内街 `x=±72`、`z=108`、`z=132` 两侧不再是同一栋 Kenney 积木楼。原生截图 `build\theword_walk_gap_ew48_look.png`、`gap_inner72.png`、`gap_z108.png`。八个地标仍能走到 HUD。
- 城市：约 420 m，六街区。诊所广场、农场台地、封锁桥接近路已打开。远郊已摆高精度公寓和厂房立面。灰港出生街能看见路灯、消防栓、盖布车和路障。
- 资产：`city-wasteland`、`urban-extra`、`souls-cast` 已在盘上。`hires-urban` 已拷 28 个嵌贴图 GLB 进 `view/assets/city/hires/` 并写进 live 场景。`hires-env/packed` 已有 36 个自包含 GLB，尚未进城。`hires-cast` 的 Rocketbox 贴图已绑上，Heavy Sword 已打成 GLB，当前角色武器还没换。

## 仍开放

1. `z=48` 北侧近处仍是废墟立面，沿街已插入民居和烟囱。室内后做。`hires-env/packed` 尚未进城。工业包只有 BLEND。`hires-urban` 其余 GLB 还没全部进城。
2. 手柄已接上。Xbox 360 Controller 能被游戏读到。开窗游玩即可。无窗验收要加 `BONES_PADS=1`。摇杆和按键手感仍要玩家自己按一遍。
3. RPG 第一圈已写入：耐力、魂、药瓶、篝火、掉魂、升级。篝火升级已绑 R3 / LT，键盘 1 / 2 仍是后备。无窗脚本已留下花耐力、喝药、休息、掉魂捡魂、升级日志。还缺开窗实按闭环。还没有背包、装备栏、多种武器切换。

## 本轮不做

- 观察者与本地 LLM 推演保持冻结。
- 背包、法术、多人以后再开模块。

## 文件分工

- 城市场景、车站广场、废墟加密：`view/assets/world_wasteland_city.scene` 与 `view/assets/city/`
- 步行战斗、角色、武器、多敌人：`view/walk/theword_walk.blood`
- 两边都要同步到 `C:\World\bones-games-engine\games\theword_walk\`
