# 2026-12-31 项目日结

读者：用户。这是昨天一天的总结，不是开工计划。依据是当天分路稿、`MASTER.md`、`CONTINUE.md`、`PLAN.md`，以及黄金规则和模块表。计划句子、旧 README、旧截图路径都不能代替磁盘。写这份日结时没有改游戏源码、场景或资产，也没有提交 git。

当天磁盘一直在变。同一份 `MASTER.md` 里既写核对时刻 exe `21:55:28`、场景 919 entity，又在正文里留着更早的 1023 entity。`CONTINUE.md` 写到 22:00，仍有落后句。下面按分路稿分开记，不把落后文档当成当天唯一事实。

## 1. 当天产品是什么

12 月 31 日的主线是玩家用手柄操作的魂类切片 `theword_walk.exe`。场面是赛博朋克都市废土，地图是 `world_wasteland_city`，灰港出生。走到地点只改 HUD，不写 `runs/`，不调用 `move_agent`。

观察者 `theword_view.exe`、导演 inject / rewind、两套 50 回合离线局、本地 LLM 推演，当天一起搁置。旧程序、旧局、旧 36 m 圆环图留在盘上。世界真源仍在 `C:\World\theword-git`，画面引擎仍在 `C:\World\bones-games-engine`。

凌晨开工时，切片已经能在城里走路、锁定、打倒敌人，玩家还是 Quaternius Adventurer，右手 Claymore。见 `3d5b04b8.md`、`235abcbc.md`。到夜里，玩家已换成 Rocketbox male adult 02，并加上跳跃、六格背包和左右手装备栏。见 `3d5b04b8-pm.md`、`3d5b04b8-jump.md`、`3d5b04b8-bag.md`、`3d5b04b8-loadout.md`。

## 2. 当天实际落盘的

### 步行切片

- 凌晨：第三人称走路、手柄优先、切到城市场景、RPG 第一圈已经在。exe 当时是 `2026-12-30 23:53:32`。见 `3d5b04b8.md`。
- 白天：D1 分键日志写出；无窗加 `BONES_PADS=1` 能读到 Xbox 360 Controller。D4 无窗跑通休息、喝药、掉魂、捡魂、篝火加生命。D2 贴墙改成镜头侧让。D3 中午三处锁定并打倒。见 `3d5b04b8-pm.md`。
- 下午：玩家换成 `rocketbox-male-adult-02.glb`，身高 1.82 m，右手 `HeavySword.glb`。日志 `walk: wore rocketbox-male-adult-02 ... height=1.82`。当时 exe `17:09:04`。敌人仍是 Punk / Witch / Soldier。见 `3d5b04b8-pm.md`、`dc20361d-pm.md`。
- 傍晚：控制约定写入 README；生物挂钩先空转。随后加载狗、渡鸦、猫、鼠、狼人、森林怪物、巨鼠。高地镜头不再把草地当墙。见 `3d5b04b8-controls.md`、`3d5b04b8-rpg-combat.md`、`3d5b04b8-height.md`。
- 夜里：跳跃绑十字键上 / `V`，峰值 `y=1.0616168`，Space 仍翻滚。六格背包，喝药后药瓶 2。装备栏：开局右手 Heavy Sword，左手无盾，Kite Shield 在背包；`5` / 十字键右装备，`4` / 十字键左卸下。夜里最后一份步行报告的 exe 是 `21:55:28`。见 `3d5b04b8-jump.md`、`3d5b04b8-bag.md`、`3d5b04b8-loadout.md`。

### 城市

- 凌晨场景 899 entity。白天先走通八个地标 HUD，再换主脊废墟，再补商场和农场剪影。见 `02250879.md`、`02250879-pm.md`。
- 两轮 hires 进城后，下午报告写场景 1023 entity，`city/hires` 53 个 GLB，场景引用 52 个。`z=48` 沿街当时仍看不见北侧咖啡车。见 `02250879-pm.md`。
- 傍晚到夜里：低模楼大量撤掉，改成整栋公寓、厂房、教堂、堡垒、仓库。地下诊所东侧加了 Kenney 地牢临时壳。户外件 `place on ground`，农场坡上不再埋地。路砖按 1 m 实测改成 `scale=12`，南北 `yaw=90`，东西 `yaw=0`。见 `02250879-city.md`、`02250879-height.md`、`02250879-ready.md`、`02250879-expand.md`、`02250879-fill.md`、`02250879-roads.md`。
- 夜里补楼和内街又拍过几轮。`99dabf31-unused.md` 重数场景 919 entity、`city/hires` 97 个 GLB。`MASTER.md` 核对时刻也写 919。`02250879-fill4.md` 仍写商场南侧和堡垒西侧屋顶线没完整进画。

### 资产

- `hires-urban` 64 个嵌 2K 贴图 GLB 验收通过。`hires-env/packed` 36 个自包含 GLB。工业包仍是 BLEND。见 `99dabf31-pm.md`、`157b3ac7-pm.md`。
- 城市大件进 `hires-city`：堡垒、教堂、公寓、仓库、扩库楼。过大或过小的楼给出了缩放建议。见 `157b3ac7-city.md`、`157b3ac7-expand.md`、`99dabf31-city.md`、`99dabf31-expand.md`。
- Rocketbox male 01/02、female 02 和 Heavy Sword 进 `souls-cast`。军事四具和 Female_Adult_01 的 FBX 路径下午仍未修。见 `dc20361d-pm.md`。
- 夜里入库 Kite Shield、圆盾、匕首、短剑，以及握持用 GLB。动物和怪物进 `view/assets/creatures/`。见 `dc20361d-shield.md`、`dc20361d-grip.md`、`dc20361d-creatures.md`。
- `pbr_textured_building` 约 391 m × 408 m，只入库，没有按原尺摆进这座城。见 `02250879-pm.md`、`99dabf31-unused.md`。

### 战斗与 RPG

- 第一圈：生命、耐力、魂、药瓶、灰港篝火、掉魂、升级。白天无窗脚本留下日志。见 `3d5b04b8-pm.md`。
- 对照 Veloren / OpenMW 后补上：收招、耐力回复、受击硬直、格挡、轻击连段、可见架势、敌人追击、篝火力量。见 `3d5b04b8-rpg-combat.md`、`3d5b04b8-deepen.md`。
- `3d5b04b8-grip.md` 写过一版柄心进拳。随后跳跃、背包、装备栏报告都写握持仍停着。`dc20361d-grip.md` 写步行当时仍加载旧 `HeavySword.glb`。
- 傍晚战斗对照截图写敌人余 6，并出现军事敌人和怪物。`MASTER.md` 仍写三名 Punk / Witch / Soldier。本总结不把这两句合成一句。

### 文档、规则、代理

- 凌晨重写了分路回顾。`GOLDEN_RULES.md`、`MODULES.md`、`AGENTS.md` 成为开工依据。见 `235abcbc.md`、`MASTER.md`。
- 文档工人当天多次对盘改计划。`PLAN.md` 仍落后于夜里 exe。见 `235abcbc.md`、当前 `PLAN.md`。
- 冻结线只重写回顾，没有新实现：`57f49bfa.md`、`557c0048.md`、`40919dce.md`、`f98833fd.md`、`ada737c3.md`、`bedc1b8e.md`、`36b6ba87.md`。
- 参照图：`ecd28144-bones-play.md` 拆了 `bones-play-map`；`01c68f23-bones-world.md` 拆了 `bones-world-map`。
- 提交：`d3031259.md` 写到凌晨 `HEAD` 为 `707291c`。`MASTER.md` 写本地快照 `7512529`，GitHub 可玩子集停在 `66c1225`，`main` 仍是 `707291c`，下午改动未再上传。

## 3. 12 月 31 日结束时仍开放

- D1 / D4：映射和无窗日志已有。开窗实按、手柄手感、RPG 闭环仍要玩家确认。见 `3d5b04b8-pm.md`、`3d5b04b8-loadout.md`、`CONTINUE.md`。
- D2 / D3：中午贴墙和 Witch / Soldier 打倒图里的玩家还是 Adventurer。`3d5b04b8-pm.md` 写换装后没有重拍。`MASTER.md` 缺口表后来写已重拍，分路稿没有对应报告，本总结不把它写成已完成。
- 握持：夜里报告写仍停着。格挡背视里左手盾不够清楚。见 `3d5b04b8-loadout.md`、`CONTINUE.md`。
- 城市：商场南侧和堡垒西侧屋顶线未完整进画。`z=108` 管线有一张对准图，告示牌仍不是主体。室内没有做成可进门成品。地下壳玩家没有完整走下楼梯。见 `02250879-fill4.md`、`02250879-city.md`。
- 资产：军事 Rocketbox 下午未 adopt。工业 BLEND、下水道 BLEND、中世纪教堂 DAE 未转换。`pbr_textured_building` 不能按原尺进城。见 `dc20361d-pm.md`、`157b3ac7-city.md`。
- 文档：`PLAN.md`、`CONTINUE.md`、`MASTER.md` 都有落后句。观察者和本地 LLM 继续冻结。
- 法术、多人当天明确不做。见 `CONTINUE.md`。

## 4. 证据

exe 时间戳，按报告出现顺序：

| 时刻 | exe | 出处 |
| --- | --- | --- |
| 12-30 23:53:32 | 凌晨城市 RPG 切片 | `3d5b04b8.md` |
| 12-31 17:09:04 | Rocketbox 换装 | `3d5b04b8-pm.md` |
| 12-31 17:47:02 | B3 出生验收，未重编 | `01c68f23-pm.md` |
| 12-31 19:20 | 城市组团后重编 | `02250879-city.md` |
| 12-31 19:49:08 | 战斗收招与生物 | `3d5b04b8-rpg-combat.md` |
| 12-31 20:12:40 | 格挡、连段、架势 | `3d5b04b8-deepen.md` |
| 12-31 21:55:28 | 装备栏；夜里城市补拍也用这个 exe | `3d5b04b8-loadout.md`、`02250879-roads.md` |

关键截图：

- `theword_walk_d5_back.png` / `d5_side.png` / `d5_lock.png`：17:09，Rocketbox 与 Heavy Sword。侧视能认出剑面和护手。
- `theword_walk_b3_spawn.png`：17:55，HUD 灰港，Rocketbox 身体。这张背视没有证实大剑。
- `theword_walk_deepen_spawn.png`：架势、背包、格挡提示。当时剑还横在体外。
- `theword_walk_jump_apex.png`：跳跃离地。
- `theword_walk_bag_flask.png`：喝药后药瓶 2。
- `theword_walk_loadout_spawn.png` / `loadout_shield.png`：装备栏 HUD。
- `theword_walk_city_road_ns.png` / `road_ew.png`：重铺后的南北路和 `z=48` 横路。
- `theword_walk_e3_*.png`、`hires2_reach_*.png`：八地标到达。

关键报告：`MASTER.md`，`3d5b04b8-pm.md`，`3d5b04b8-loadout.md`，`02250879-pm.md`，`02250879-roads.md`，`02250879-fill4.md`，`99dabf31-pm.md`，`dc20361d-pm.md`，`01c68f23-pm.md`，`d3031259.md`。

观察者 exe 当天没有新编，仍是 `2026-12-30 18:05:11`。见 `PLAN.md` 冻结记录。

## 5. 这一天可以带走的判断

12 月 31 日把产品收成一座可走的废土城里的魂类切片：成人身体、大剑、手柄、第一圈 RPG，后来又加上跳跃、背包和装备栏。城市从低模积木街，推进到高精度立面、整栋楼、重铺路面和高地贴地。资产库从 Kenney 套件扩到可验收的 PBR 包、Rocketbox 和生物。

同一天也证明了四层时钟：文档反复落后，截图文件名可以不变而画面已换，沿街主镜头看不见的道具不能写成已经看见。夜里切片能玩，但还不是做完的魂类游戏。开窗手感、握持收口、补楼全貌、室内，都还留在 12 月 31 日结束时。
