# 大地图推进计划：赛博废土魂类城市

日期：2026-12-30。读者：一个人加编码代理。

本文件规划并启动一张可步行的大城市。`theword_walk.exe` 现在加载 `world_wasteland_city.scene`。36 m 圆环是观察者旧图，观察者已搁置，不再当作步行目标地图。

类型：黑暗奇幻气质的魂类 RPG。作品标签（用户 2027-01-01 明确）：**黑暗奇幻 · 类魂 · 废土末日 · 科技 · ARPG · 日系游戏 · 日系剧情**；设定为高科技文明在末日之后的黑暗奇幻世界，旧称“赛博朋克都市废土”仅指城市街区的表层景观；美术追求精致高模、真实建筑、机械生物、怪兽、龙。操作以手柄优先。观察者和本地 LLM 推演一起搁置，不再推进。不跑推理，不把浏览器当验收。

本轮新写入：

- 本计划：`C:\World\theword-git\docs\settings\LARGE_MAP.md`
- 城市场景：`C:\World\theword-git\view\assets\world_wasteland_city.scene`
- 步行树副本：`C:\World\bones-games-engine\games\theword_walk\assets\world_wasteland_city.scene`
- 新城资产子集：`view/assets/city/` 与 `games/theword_walk/assets/city/`

步行已切到新城：`theword_walk.blood` 加载 `world_wasteland_city`。观察者旧图留在盘上，观察者已搁置。未改 `crates/`、`runs/`、观察者 Blood。未提交 git。

---

## 1. 为什么 36 m 圆环和 130 m 地形撑不起魂类

当前废土观察图把 8 个地点钉在半径 36 m 的圆周上，地形 `size=130`，场景盒大约 `min=-90,-40,-90 max=90,40,90`。这能让一张俯视截图同时看见全部地名，也能让步行切片在几十秒内走到车站和净水站。它不是城市。

魂类要的是：

1. **路程。** 从出生点走到下一个地标，中间要有街道、拐角、遮挡和回头路。36 m 环上，相邻地点大约 27 m，第三人称几步就到。没有“走进一座城”的时间。
2. **街区，不是图钉。** 圆环把地点摆成展览。魂类城市要有出生区、干道、侧巷、高地、封锁口。地点是街区里的地标，不是圆周上的展品。
3. **高差。** 130 m 地形 `relief=3`，几乎是一块平地。魂类靠坡、桥、台地、下沉巷制造视线和战斗空间。
4. **战斗空间。** 近战要有可绕的柱、可退的巷、可据的门口。圆环空地加几栋放大积木，撑不起锁定、闪避和多人围攻。
5. **镜头。** 第三人称手柄镜头在 36 m 环上会频繁撞到对面建筑，也看不见远地标。城市尺度下，镜头要能沿街看 40–80 m，并在窄巷收近。
6. **外围。** 魂类地图通常有城内和城外。130 m 地形边缘离地点只有几十米，没有废墟郊野。

所以：保留 8 个已有地名，但把它们放进更大的街区。圆环图继续当观察玩具。

---

## 2. 目标

做一张**可步行的赛博废土城市**：

- 场面是高科技都市废墟：干土、沙尘天、残楼、集装箱、水塔、霓虹残骸、路障。
- 气质偏黑暗奇幻魂类：雾、封锁、诊所避难、黑市、高塔、桥头关卡。不改成中世纪城堡图。
- 玩家用手柄走、跑、转镜头。键鼠可以并存，但镜头距离、锁定和交互按手柄来定。
- 本地 LLM 不进这一阶段。世界真值仍在模拟器导出；画面层先把城铺出来。
- 第一张可玩目标不是 8 个钉子，而是出生区加至少四个连通街区，外加外围。

建议尺度：

| 项 | 数值 |
| --- | --- |
| 可步行城区 | 约 420 m × 420 m |
| 地形边长 | 500 m |
| 场景盒 | `min=-260,-24,-260 max=260,90,260` |
| 外围带 | 城区外再留约 40–50 m 碎石和枯树 |
| 出生点 | 灰港，`(0, 8, 92)`，南于地下诊所，HUD 默认读灰港 |
| 主路宽度 | 12 m（Kenney 路砖原尺寸 1 m，`scale=12`。南北向 `yaw=90`，东西向 `yaw=0`） |
| 人行余量 | 路缘到建筑大约 6–10 m |

第一张 blockout 已按这个尺度写下。它还不是成品城：楼是重复积木，路是直道网，高差主要靠地形起伏，室内还没有。

---

## 3. 街区，不是圆环上的 8 个钉子

8 个旧地名全部保留，改成街区里的地标。

| 街区 | 角色 | 地标 | blockout 大约位置 |
| --- | --- | --- | --- |
| 灰港 | 出生 / 避难 | 地下诊所 | `(18, 62)`，出生点改到南侧 `(0, 92)` |
| 车站枢纽 | 北部门户 | 中央车站 | HUD 钉 `(0, -156)`，塔楼 `(0, -170)`，广场在南侧 |
| 商贸废墟 | 东城商业残区 | 废弃商场、黑市巷 | 商场 `(156, -28)`，黑市 `(118, 108)` |
| 工业带 | 西城和南厂 | 数据塔、净水站 | 数据塔 `(-156, -48)`，净水站 `(-132, 148)` |
| 农垦台 | 东北台地 | 屋顶农场 | `(162, -156)` |
| 封锁高架 | 西北关卡 | 封锁桥 | 桥面 `(-96, -168)` |

连通关系：

- 南北主脊 `x=0`，从封锁桥南侧穿过车站、灰港，直到南工业路口。
- 东西干道：`z=48` 诊所纬线、`z=-36` 中城、`z=-144` 北线、`z=132` 南线。出生点在主脊南段 `(0, 92)`。
- 东环 `x=144`，西环 `x=-144`。
- 商贸内街 `x=72`，工业内街 `x=-72`。
- 旧 `roads.yaml` 的 11 条地点邻接，改走这些街区道路，不再沿 36 m 弦铺砖。

从灰港出生后，手柄向前可上主脊去车站；向东进商场和黑市；向西进数据塔和净水站；向北经车站可到农场或封锁桥。这是城市路程，不是绕圈点名。

---

## 4. 碰撞、路宽、镜头、室内

这些先定规则，再交给步行/战斗工人接线。本轮不改 `theword_walk`。

**碰撞**

- 地标楼和街区填充楼保持实体，挡住胶囊。
- 路砖、车辆、霓虹、碎石、锥桶、小太阳能板：`tags=ghost`。Bones `engine/kit/level.blood` 对 `ghost` 只画不站碰撞。
- 以后战斗掩体要单独标：矮墙实体，碎玻璃 ghost。
- 桥面先 ghost，避免第一版把玩家卡在桥沿；关卡阶段再决定桥栏是否实体。

**路宽**

- 主路 12 m，够第三人称和以后的锁定侧移。
- 黑市巷可以收到 6–8 m，但第一版仍走 12 m 砖，避免窄砖和现有碰撞打架。
- 路口用 `road-crossroad.glb`，同样 12 m。

**镜头**

- 手柄右摇杆转镜头。默认距离大约 4.5–6 m，巷内收到 3 m，开阔干道放到 7 m。
- 镜头碰撞打实体楼，不打 ghost 路砖。
- 远地标要能在 80–150 m 外看见剪影：车站塔、数据塔、水塔、封锁桥。

**室内（后期）**

- 第一版全是外观。诊所、商场、车站、数据塔都还不能进。
- 室内另开场景或同一场景的内部门洞，不在 blockout 里假装有房间。
- Kenney 商业楼是外壳。工厂 `structure-doorway` 以后可做门洞，但要先内嵌贴图。

---

## 5. 资产需求

按魂类废土城列需求。已有的写“磁盘已有”，没有的写“仍缺”。

| 类别 | 需要 | 磁盘现状 |
| --- | --- | --- |
| 建筑 | 残楼、商场外壳、厂房、水塔、高塔、棚屋 | Kenney 商业/工业楼已有，但是完整低模城，不是倒塌废墟 |
| 道路 | 直道、路口、弯道、桥、路障 | `kenney/wasteland/city-kit-roads` 已内嵌贴图，blockout 已用 |
| 道具 | 箱、桶、栅栏、管线、屏幕、太阳能 | 观察图用过一小撮；factory / industrial 全包还在 `packs/` |
| 车辆 | 废车、警车、救护、货车 | `car-kit` 全包 50 个 GLB 在 `packs/wasteland/car-kit`；场景只用了少数 |
| 废墟 | 断墙、碎玻璃、钢筋、塌楼 | 现有 `wasteland/*.txt` 配方可暂代；专用废墟包仍缺 |
| 霓虹 | 残牌、灯箱、全息 | 只有 `neon_sign.txt` 配方 |
| 残骸 | 轮胎、车门、路障、集装箱 | car-kit 有 debris，尚未接入城市场景 |
| 角色 | 玩家、市民、敌对人形 | KayKit / Quaternius 包在 `packs/characters`，未进大地图 |
| 武器 | 近战、枪、盾 | Quaternius 奇幻武器和 KayKit 剑在角色包里；赛博枪械网格仍缺 |
| 敌人 | 骷髅、机械、人形敌 | KayKit 骷髅 GLB 已有；赛博敌人仍缺 |

Kenney 包能铺出“能认出来的城”，铺不出魂类废墟密度。缺口优先用 Bones 配方补：断楼、垂缆、碎幕墙、混凝土里的枯枝。下载工人继续找 CC0 时，本路等资产落地后再 dressing，不在本轮改 live 场景。

---

## 6. 分阶段顺序

1. **计划。** 本文件。定尺度、街区、碰撞和资产缺口。
2. **入库 CC0。** 下载工人把新包放进 `view/assets/packs/`。每包保留许可证。GLB 必须能内嵌或自带贴图。没有 colormap 的包不进场景。
3. **城市 blockout。** 本轮已写出 `world_wasteland_city.scene`：500 m 地形、六街区、八地标、路网。不切换 `theword_walk.exe`。
4. **Dressing。** 等新资产落地后，把重复积木换成更多楼型、残骸、霓虹、废车。仍先写新城市场景，不抢步行工人的 live 图。
5. **战斗空间。** 在灰港、黑市巷、封锁桥、数据塔脚下做可打的院子和巷战。手柄锁定、闪避、敌人出生点。室内最后做。

切换步行程序到新城，要等战斗工人的 live 场景稳定，并由明确指令改 `theword_walk` 加载名。本轮不做。

---

## 7. 其他下载工人在取什么

磁盘上已经能看见、且本路会在落地后 dressing 的来源：

- `view/assets/packs/env-kits/`：环境工人已放下 13 个 Kenney 包。废土侧有 industrial、retro-urban、factory、car、roads、road-block、survival。中世纪侧有 castle、fantasy-town、graveyard、modular-dungeon、retro-fantasy、modular-cave。`MANIFEST.txt` 写明当时没下到 Quaternius 官网包，OpenGameArt 废墟/地牢 zip 不完整。
- `view/assets/packs/wasteland/` 与 `darkfantasy/`：较早的 Kenney 地点包，带 colormap。
- `view/assets/packs/characters/`：角色工人放下的 KayKit Adventurers / Skeletons、Quaternius Universal / Modular / UAL。部分是镜像残包。骷髅 FBX 缺失，GLB 还在。
- `view/assets/packs/found/`：配方、音效、少量模型，给观察器配景用。
- `_tex_fetch/` 里仍有未下完的 zip。那是补 colormap 的残留，不是可摆资产。

本路不重新下载。road-block、retro-urban、cave、retro-fantasy 在 env-kits 目录里没有可用 colormap，blockout 不用它们。dressing 要等：完整贴图、废墟件、赛博武器和敌人、以及角色包正式接入。

---

## 8. 磁盘资产清点（写计划时）

### 8.1 `view/assets/kenney`：60 个已内嵌贴图的 GLB

这是当前场景真正能直接加载且有颜色的子集。

废土：

- `city-kit-commercial`：楼、雨棚、宽楼
- `city-kit-industrial`：水塔、罐、集装箱、太阳能
- `factory-kit`：屏幕、扫描器、阀门
- `car-kit`：出租、救护、警车、厢货、锥桶
- `survival-kit`：床垫、瓶、加固篱、草皮、锄、砧
- `city-kit-roads`：直道、弯道、路口、十字、桥、路障、锥、施工篱

奇幻（大地图本轮不用）：castle、fantasy-town、graveyard、survival 砧、modular-dungeon 四件。

每包旁有 `License.txt`。`ATTRIBUTION.md` 在 `kenney/wasteland` 与 `kenney/darkfantasy`。

### 8.2 `view/assets/packs`

| 目录 | 大约数量 | 说明 |
| --- | --- | --- |
| `packs/wasteland` | 351 GLB | 商业 41、工业 37、工厂 143、车 50、生存等；GLB 仍指向外部 `Textures/colormap.png`，colormap 文件在包内 |
| `packs/darkfantasy` | 373 GLB | 城堡、奇幻镇、墓园、地牢；本城 blockout 不用 |
| `packs/env-kits` | 1436 GLB，另有 72 FBX | 含 `_tex_fetch` 残留。13 个 Kenney 目录本身约 1364 GLB |
| `packs/characters` | 64 GLB、41 glTF、45 FBX | 见下 |
| `packs/found` | 少量模型/配方/音效 | 观察器配景，不是城市场景主库 |
| `packs/KENNEY_PLACE_MAP.md` | — | 旧 8 地点弱映射，仍有效，但坐标要改到街区 |

`packs/` 里的 Kenney GLB 多数还没内嵌贴图。Bones kit 只给 FBX 自动带 sidecar 图。直接把 `packs/` 路径写进场景，会再刷 `texture was not supplied`。所以 blockout 只用已经内嵌的 `kenney/` 子集。

### 8.3 `view/assets/packs/env-kits` 分目录

废土 GLB 数（SOURCE.txt / 回顾清点）：

- city-kit-industrial 37
- retro-urban 124
- factory 143
- car 50
- city-kit-roads 95
- road-block 317
- survival 80

中世纪：castle 76、fantasy-town 167、graveyard 91、modular-dungeon 39、retro-fantasy 105、modular-cave 40。

env-kits 废土目录当前没有 `colormap.png`。retro-urban 的路砖还指向 `Textures/tiles.png` 和 `Textures/asphalt.png`。这些包要先补图并内嵌，才能进大地图。

### 8.4 角色

`view/assets/packs/characters/`：

- KayKit Adventurers：Knight、Mage、Rogue、Rogue_Hooded、Barbarian，GLB+FBX
- KayKit Skeletons：Warrior、Mage、Rogue、Minion 的 GLB；FBX 缺失
- Quaternius Universal：部分身体、服装、头发、奇幻武器、UAL1/UAL2
- Quaternius Modular Men/Women：21 个已绑定人形，含 Swat、Punk、Soldier、SciFi、Witch
- `adopt/`：Knight、Swat 的 adopt 记录

大地图 blockout 没有放角色。手柄魂类以后从这些包选玩家和敌人，但要先做绑定和动作验收。

### 8.5 配方和声音

- `view/assets/wasteland/*.txt`：霓虹、碎石、栅栏、油桶等，blockout 已少量使用
- `view/assets/sounds/`：观察器环境声和 UI 声，大地图尚未接线

---

## 9. 引擎限制（本轮查到的）

1. **场景地形采样上限。** `engine/kit/land.blood` 里 `Land.map` 把采样数夹在 32 到 384：`n = clamp(size/0.5, 32, 384) + 1`。边长超过约 192 m 后，格子不再保持 0.5 m。`size=500` 时格子大约 1.30 m。能走，但比小图粗。文档和示例里已有 `terrain size=640` 的山谷，所以 500 m 在引擎允许范围内。
2. **场景盒没有写死 90 m。** 示例有 `min=-320 ... max=320` 的山谷，也有更大的飞行盒。本图用 ±260 m，盖住 500 m 地形。
3. **GLB 外链贴图。** `Level.sides` 只给 FBX 收集旁边的图。新城只能用已内嵌的 `kenney/` GLB，或先把新 GLB 内嵌再摆。
4. **实体数量。** 文档写几千个物件可以。本 blockout 365 个 entity，其中路砖约 261。还没到批次上限。
5. **`theword_walk` 写死加载 `world_wasteland`。** 所以新场景现在不会进步行程序。这是所有权，不是引擎不能加载大图。
6. **Windows 工具链默认截图走浏览器。** 本项目验收仍应走原生 exe。观察者和步行程序目前都按设定加载 `world_wasteland`，不改 Blood 就拍不到新城。本轮只核对两棵树里的场景和引用资产都在。

---

## 10. 第一张 blockout 实际写下了什么

文件：`C:\World\theword-git\view\assets\world_wasteland_city.scene`

- 场景名 `world_wasteland_city`
- 地形 500 m，沙尘天，干地，枯树
- 出生点灰港 `(0, 8, 92)`
- 六街区，八地标不在 36 m 环上
- 12 m 路网连接各区
- 封锁桥有桥面和路障
- 只用 `kenney/` 已内嵌 GLB 和已有废土配方

仍是 blockout：楼型重复，没有室内，没有敌人，没有手柄镜头参数，没有把 `theword_walk` 切过来。

---

## 11. Dressing 结果（2026-12-30 晚）

资产已落地后，本路把 blockout 加成更密的赛博废土城。场景仍是同一文件，现为 **513** 个 entity。

### 11.1 用了哪些包

拷进 `view/assets/city/` 的子集，场景实际引用这些：

- Quaternius post-apocalypse：桶、集装箱、路障、路灯、水塔、轮胎、管、托盘、砖、垃圾袋、破沙发、消防栓、镇牌、步枪、霰弹枪
- Quaternius cyberpunk game kit：霓虹牌、电视塔、天线、路灯、空调、电缆、电脑、电视、支架、平台、炮塔、坦克
- urban-clutter：垃圾箱、碎堆、砖墙、围栏、路障、轮胎、丙烷罐、油桶、纸箱、砖堆、路灯
- city-pack-a / city-pack-b：大楼、楼房、医院、广告牌未用（原生尺寸过大）、汽车
- survival-pack：帐篷、篝火、急救包
- scifi-pack：箱、桶、柱
- military-vehicles：吉普、军卡
- Kenney：commercial 补楼、industrial 厂房和烟囱、factory 吊车/机器/管道、car 废车和残骸、modular-buildings 样板楼、road-block 石堆/柱/路墙
- Majadroid apocalyptic buildings：`building-01` 到 `building-07`、残骸、广告牌、消防梯，FBX 加旁边贴图

没有把 33+12 个包整包倒进游戏目录。角色包和 `souls-cast` 本轮不摆。

### 11.2 贴图

- 新拷的 102 个 GLB：40 个从 sidecar 内嵌 colormap，62 个原本已内嵌。抽查 102 个都没有外部 `uri`。
- 没有文件因超过 2048 被跳过。本子集没有用到 city-props 里 2302 px 的 J-Toastie 模型。
- FBX 废墟按 Bones 规则带旁边贴图，不内嵌。
- DAE / BLEND 未转换，未进场景：`oga-3td-industrial`、`oga-3td-harbour`、`oga-cyberpunk-workstation`。

### 11.3 场面

- 六街区和八地标位置不变。
- 灰港有医院外壳、帐篷、篝火、诊所废件。旧出生街 `x=0, z≈58` 仍留空。本轮出生点改到 `(0, 8, 92)`。
- 车站加了更多塔楼、废车、路灯。
- 商场和黑市加了集装箱、桶、武器静物、霓虹。
- 数据塔加了电视塔、天线、电缆、炮塔。
- 净水站加了第二座水塔、料斗、吊车、烟囱、管线。
- 农场加了样板房和货箱。
- 封锁桥加了军车、坦克、砖墙、路障、废墟。
- 干道两侧补了路灯、垃圾、残骸和更多楼型。
- 路、车、灯、小垃圾：`tags=ghost`。楼和废墟外壳保持实体。主路仍是 12 m。

### 11.4 同步

- 场景已写到 `view/assets` 和 `games/theword_walk/assets`。
- `city/`、废土 `kenney/`、废土配方已同步到步行资产树。
- 140 个场景引用路径在 `view/assets` 下都能找到。
- `theword_walk.blood` 现在是 `Level.open(..., "world_wasteland_city")`。

### 11.5 仍缺

- 室内、可进的诊所/商场/车站。
- 角色、敌人、手柄战斗空间。
- 洞穴、复古奇幻本城不用。
- 3TD 工业/港口 DAE 未转换。
- 部分楼仍是完整低模，不是塌楼。FBX 废墟只放了几栋。
- 步行已切到新城。原生截图：`build\theword_walk_city_spawn.png`、`build\theword_walk_city_combat.png`、`build\theword_walk_city_station.png`。
- 观察者旧圆环图留在盘上，观察者已搁置。

---

## 12. 下一步

1. 步行已加载 `world_wasteland_city`。本轮加密后出生 HUD 应读灰港，数据塔东侧广场可接近地标。
2. 补室内、更多战斗院子，以及中央车站方向的稳定北向路程。
3. 若还要更破的楼，再转换 DAE 或继续用 FBX 废墟。
4. 不要把 live `world_wasteland.scene` 改回 36 m 环当目标地图。
5. 步行 Blood 仍把地下诊所钉在 `(18, 62)`，`PLACE_REACH=24`。若以后再挪诊所，要同步改步行坐标。

---

## 13. 加密与碰撞（2026-12-30 夜）

用户仍觉得场面太空。本轮只改城市场景、`city/` 子集和步行资产副本，不改步行 Blood。

场景现为 **890** 个 entity。六街区沿 12 m 路网补了临街楼、废墟外壳、废车、路障、垃圾和霓虹。路、车、灯、小垃圾继续 `tags=ghost`。楼和废墟外壳保持实体。

### 13.1 新拷资产

又拷了 44 个 GLB 进 `view/assets/city/`：Kenney commercial `building-i` 到 `n`、`low-a`、`wide-a`，industrial 若干厂房，factory 高架和箱子，car kit 的 hatchback/van/taxi，modular tower/house，Quaternius taxi/sports，以及沙发、开盖垃圾桶、木板、交通灯、轮胎、托盘、空调、电缆、方灯。33 个从 sidecar 内嵌 colormap，11 个原本已内嵌。146 个 city GLB 都没有外部 `uri`。没有超过 2048 的贴图。

### 13.2 出生点

旧出生 `(0, 8, 58)` 距步行 Blood 的地下诊所 `(18, 62)` 约 18.4 m，小于 `PLACE_REACH=24`，所以开局 HUD 读「地下诊所」。

现出生点：`entity start at=0,8,92`。距 `(18, 62)` 约 35.0 m，开局 HUD 读「灰港」。诊所地标仍在 `(18, 62)`，往北走仍能进诊所范围。原生截图 `build\theword_walk_city_dense_spawn.png` 日志为 `here=灰港`。

地形植物 `clear` 从 70 改到 130，避免新出生点落在树干碰撞里。

### 13.3 数据塔碰撞

旧步行在 `(-154.8, -29.9)` 顶住实体。当时附近有实体屏幕 `dat_12`、电视塔和后补的临街厂房。

现处理：

- `dat_12` 改到 `(-176, -16)` 并标 `tags=ghost`
- `dat_11` 改到 `(-118, -12)`
- `d3_tvtower` 改到 `(-188, -20)`
- `d3_support` 改到 `(-180, -64)`
- `d3_pillar` 改 `tags=ghost`
- 数据塔广场 `x=-162..-138, z=-58..-28` 只留地标塔实体，东侧从西环 `x=-144` 走进广场
- 12 m 主路净空按半宽 8.5 m 把临街实体楼推离路面

数据塔地标仍在 `(-156, -48)`。

### 13.5 车站广场（2026-12-30 夜）

旧步行沿主脊走到 `z≈-150` 后顶住 `station`。塔楼 `building-skyscraper-a` 在 `(0, -156)`、`scale=9`，南立面约 `z=-149.9`。

现坐标：

- 步行 HUD 仍钉 `(0, -156)`，本路不改 Blood
- 视觉塔楼 `station at=0,0,-170 yaw=180 scale=9`，南立面约 `z=-163.9`
- `station_block` 改到 `(32, -176)`，`scale=7`，离开主脊
- 广场大约 `x=-18..18, z=-136..-162`，主脊 `x=0` 可从南面走进 HUD 钉
- 战斗院子：四根实体柱在 `x=±12`，残骸和箱子靠东/西，不封死广场

脚本北上已越过旧卡点，日志到 `z=-152.38` 仍在 `x=0`，随后顶到塔楼南立面 `z≈-163.91`。截图：`build\theword_walk_city_station_plaza.png`，HUD 读中央车站。

Majadroid FBX 废墟脚印大约 50 m，不能再摆在 `x=±16` 的临街点。本轮把若干 Kenney 临街壳换成这些 FBX，并按真实脚印推离主脊。

场景现为 **989** 个 entity。

### 13.5 E4 街区剪影

不看 HUD 也能认出至少四个街区。本轮只改剪影，不整图换废墟，HUD 钉未动。

- 灰港：医院外壳、帐篷、篝火、救护车。诊所广场挪开挡视线的临街楼。截图 `build\theword_walk_e4_harbor.png`。
- 车站枢纽：车站立面、广场柱、出租车。截图 `build\theword_walk_e4_station.png`。
- 工业带：水塔、储罐、厂房坡顶。截图 `build\theword_walk_e4_water.png`。
- 封锁高架：桥面、桥柱。截图 `build\theword_walk_e4_bridge.png`。
- 商贸废墟：商场街面有空广告牌架、店面残壳和货箱。截图 `build\theword_walk_gap_mall.png`。
- 农垦台：水塔、料斗、储罐和低太阳能板。原先挡视线的藤蔓废墟已后移。截图 `build\theword_walk_gap_farm.png`。

路、车、灯、小垃圾继续 `tags=ghost`。地标楼保持实体。主路 12 m 仍可走。本轮未改 `theword_walk.blood`。

### 13.6 E5 废墟替换

主路两侧不再是同一栋楼重复。Majadroid FBX 废墟保持原尺寸，不按 Kenney 放大。临街重复积木换成错开的 `building-01` 到 `building-07`，并补了厂房、烟囱、民居等混合体量。

- 替换前：主脊两侧是同一类完整 Kenney 商业楼。截图 `build\theword_walk_e5_before_spine_n.png`、`e5_before_ew48.png`。
- 替换后：主脊左侧废墟、右侧中楼和藤蔓废墟错开。截图 `build\theword_walk_e5_after_spine_look.png`。
- 替换后：`z=48` 左侧藤蔓废墟，右侧插入民居、烟囱和错开废墟。截图 `build\theword_walk_gap_ew48_look.png`。
- 内街 `x=±72`、`z=108`、`z=132` 的重复 Kenney 商业楼已换成厂房、烟囱、料斗、储罐和错开废墟。截图 `build\theword_walk_gap_inner72.png`、`gap_z108.png`。
- 八个地标脚本仍走到 HUD。路、车、灯、小垃圾继续 ghost。本轮未改 `theword_walk.blood`。

### 13.7 hires-urban 进城

从 `packs/hires-urban` 拷了 28 个已嵌 2K 贴图的 GLB 到 `view/assets/city/hires/`。Poly Haven 按真实尺寸摆，没有按 Kenney 放大。公寓立面约 52 m、厂房立面约 53 m，只作远郊地标，没有铺满每个地块。

- 东郊公寓立面：`build\theword_walk_hires_east.png`
- 西郊厂房立面：`build\theword_walk_hires_west.png`
- 灰港出生街路灯、消防栓、盖布车、路障：`build\theword_walk_hires_spawn.png`
- 商场街油桶：`build\theword_walk_hires_mallstreet.png`
- 八个地标脚本仍走到 HUD。

### 13.4 同步与仍缺

- 场景和 `city/` 已同步到 `games/theword_walk/assets`。步行树里误套的 `city/city` 已去掉。
- 场景引用路径都能在 `view/assets` 找到。`hires-env` 里已有 glTF 立面，尚未转成可进城的内嵌 GLB。
- 仍缺室内、可进门洞、更多塌楼。3TD DAE 仍未转换。观察者已搁置。
- 本轮未改 `theword_walk.blood`。步行工人若改敌人出生点，需对着新的 `(0, 92)` 出生街。
