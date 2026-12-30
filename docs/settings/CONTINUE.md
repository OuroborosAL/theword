# 未完成项统筹

日期：2026-12-30 夜。对照磁盘重排。本地 LLM 继续搁置。不提交 git，除非用户另外要求。

## 已经站住的

- 入口 A：观察者窗口、两套 50 回合离线局、导演 inject / rewind。
- 入口 B：`theword_walk.exe` 时间戳 2026-12-30 23:37:47。加载 `world_wasteland_city`。灰港出生。玩家是 Quaternius Adventurer，身高 1.78 m，右手大剑能在战斗截图里看见。
- 敌人 3 名：灰港骷髅、车站广场 Witch、黑市巷 Soldier。锁定打最近的活人。玩家倒下后三人重置。
- 车站广场已打开。脚本能走过旧卡点 `z≈-150`，HUD 读中央车站。
- 城市：约 420 m，六街区，899 个 entity。
- 资产：`city-wasteland`、`urban-extra`、`souls-cast` 已在盘上。

## 仍开放

1. 灰港骷髅仍是 KayKit 玩具比例。
2. 大剑侧对镜头时会显得很薄。
3. 一直走到车站塔楼南面 `z≈-164` 时，镜头会贴楼。
4. 多数街区仍是完整积木楼。室内后做。
5. 手柄已接上。Xbox 360 Controller 能被游戏读到。开窗游玩即可。无窗验收要加 `BONES_PADS=1`。摇杆和按键手感仍要玩家自己按一遍。
6. 观察者仍走 36 m 圆环。
7. PLAN.md 仍落后于当前 exe。
8. RPG 第一圈已写入：耐力、魂、药瓶、篝火、掉魂、升级。还没有背包、装备栏、多种武器切换。

## 本轮不做

- 不拉起本地 LLM。
- 不做背包、升级、法术、多人。
- 不把地点扩过 8。
- 不把观察者交付包当主线。
- 不把浏览器当验收。

## 文件分工

- 城市场景、车站广场、废墟加密：`view/assets/world_wasteland_city.scene` 与 `view/assets/city/`
- 步行战斗、角色、武器、多敌人：`view/walk/theword_walk.blood`
- 两边都要同步到 `C:\World\bones-games-engine\games\theword_walk\`
