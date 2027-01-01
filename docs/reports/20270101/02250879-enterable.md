# 02250879 可进屋建筑与地下缺口

日期：2027-01-01。模块 E6 室内 + E5 废墟替换。未改 `view/walk/`。未提交 git。

## 先回答

地下迷宫仍未做成。地形不能挖洞，步行 Blood 这轮不能埋 `dungeon.Recipe` / `worlds.lid`。埋在地形下的假 `maze_*` 盒已从场景拿掉，避免继续挡碰撞或误导。人走到诊所东侧后日志仍是 `y=0.0`。`theword_walk_city_maze.png` 只证明人还在地面，不当迷宫室内图。

出生点现在能站住。`bones scene check games/theword_walk/assets/world_wasteland_city.scene` 不再报 `spawn-blocked`。原先 `start at=0,8,92` 离地 8 米，查不到一米内可站立面；落到 `y=0` 后又卡进路砖 `rd_22`。现为 `entity start at=0,0.26,92`，平面仍是灰港 `(0, 92)`，没有沉到地下。

## 这轮退回后改了什么

1. 车站图：人停在广场路砖上，`y=0.0`，HUD `中央车站`。镜头看见砖塔门和殖民旅馆体量，角色全身可读。没有灰板挡画面。
2. 商场图：`mall_inn` 挪到 HUD 钉东侧 `(172, -28)`。挡住视线的 `gap_mall_screen` 和广告牌挪开。人停在 `(140.68, -30.83)`，仍在废弃商场 24 米到达半径内，HUD `废弃商场`。砖楼门和体量完整可读。
3. 出生点：查清挡住 `(0, 92)` 的是路砖 `rd_22` 和原先悬空的 `start y=8`，不是新楼或地下盒。新楼在 `x=±18`，离出生点约 18 米。
4. 地下：删除全部 `maze_stair_*` / `maze_floor_*` / `maze_wall_*` / `maze_lamp_*`。`scene check` 不再报这些件 buried。
5. 最终场景改完后五张验收图全部重拍，文件时间都晚于场景 `02:35:51`。

## 出生点核对

`bones scene near start`：最近固体是路砖 `rd_22`、`rd_21`。`haven_inn_e1`、`haven_house_w1` 在西侧约 18 米。地下假盒原先在 `(28, 56)`，不在出生点。

`bones scene check` 现结果：`0 errors, 29 warnings, 2 notes`。无 `spawn-blocked`。无 `maze_*` buried。

## 现在场景里的建筑

| 实体 | 位置 | 用法 |
| --- | --- | --- |
| `haven_house_w1` | `(-18, 78)` | `building kind=house style=brick` |
| `haven_inn_e1` | `(-18, 82)` | `building kind=inn style=colonial`。室内验收走进这栋 |
| `haven_house_w2` | `(-18, 104)` | `building kind=house style=stone` |
| `haven_smith_e2` | `(18, 104)` | `building kind=smithy style=brick` |
| `clinic_chapel` | `(20, 74)` | `building kind=chapel style=stone` |
| `station_tower` | `(18, -156)` | `building kind=tower style=brick` |
| `station_inn` | `(24, -156)` | `building kind=inn style=colonial` |
| `station_house_w` | `(-24, -156)` | `building kind=house style=stone` |
| `mall_inn` | `(172, -28)` | `building kind=inn style=brick`。对准废弃商场钉 |
| `mall_house_w` | `(146, -44)` | `building kind=house style=colonial` |
| `mall_house_e` | `(186, -44)` | `building kind=house style=stone` |
| `road48_house_n` | `(-20, 64)` | `building kind=house style=brick` |
| `road48_inn_n` | `(40, 64)` | `building kind=inn style=colonial` |
| `industry_smith` | `(-156, -20)` | `building kind=smithy style=stone` |
| `black_inn` | `(118, 96)` | `building kind=inn style=brick` |

步行城市场景不再引用 Kenney commercial 楼、废墟 FBX 楼、公寓外壳。

## Kenney commercial 文件

`view/assets/kenney/wasteland/city-kit-commercial/glb/` 里的低模楼文件仍在。冻结的观察者 `world_wasteland.scene` 还引用 `building-skyscraper-a.glb`、`building-a.glb`、`low-detail-building-wide-a.glb`、`building-e.glb`、`building-skyscraper-c.glb`。因此这些文件没有删。步行城 `world_wasteland_city.scene` 不再引用它们。

## 地下仍未做成

引擎 `terrain` 是连续高度场，场景文件不能挖洞。要把房间埋进地下，得先挖坑再盖 `worlds.lid`，或在步行 Blood 里埋 `dungeon.Recipe`。这轮不能改 `view/walk/`。场景 `building` 不能代替地下 crypt。`kit.Level.also` 要步行代码调用，这轮不能加。下一步另派。

## 验收

Windows exe：`C:\World\bones-games-engine\build\theword_walk.exe`  
时间戳：`2027-01-01 01:52:53`。这轮只同步场景，exe 从磁盘读场景，未重编。

最终场景：`C:\World\theword-git\view\assets\world_wasteland_city.scene`  
时间戳：`2027-01-01 02:35:51`  
引擎副本哈希与真源一致：`0419D6DF73B12C714E855453F2B573734A610C34A409204F2F865E416426F0F4`

| 图 | 路径 | 时间 | 日志要点 |
| --- | --- | --- | --- |
| 出生街 | `C:\World\bones-games-engine\build\theword_walk_city_nolow.png` | `02:36:30` | `tick=480 x=0.0 y=0.0 z=90.66 here=灰港`。右侧是带门窗的砖/殖民楼 |
| 室内 | `C:\World\bones-games-engine\build\theword_walk_city_inside.png` | `02:36:45` | `tick=1280 x=-17.12 y=0.095 z=84.60 here=灰港`。人在 `haven_inn_e1` 室内，能看见桌椅、木桶、楼梯、窗 |
| 车站 | `C:\World\bones-games-engine\build\theword_walk_city_station.png` | `02:37:12` | `tick=4800 x=0.0 y=0.0 z=-144.23 here=中央车站`。砖塔门和旅馆体量可读，角色全身可读 |
| 商场 | `C:\World\bones-games-engine\build\theword_walk_city_mall.png` | `02:39:19` | `tick=5160 x=140.68 y=0.0 z=-30.83 here=废弃商场`。砖楼门和体量完整可读 |
| 地下失败 | `C:\World\bones-games-engine\build\theword_walk_city_maze.png` | `02:37:57` | `tick=1580 x=29.70 y=0.0 z=61.45 here=灰港`。地面，不是迷宫。全程无 `y<0` |

`bones check theword_walk`：`ok: theword_walk type checks (1.0 s), and its 42 recipes read well`

`bones scene check games/theword_walk/assets/world_wasteland_city.scene`：`0 errors, 29 warnings, 2 notes`。无 spawn-blocked。无 maze buried。

场景已同步到 `C:\World\bones-games-engine\games\theword_walk\assets\world_wasteland_city.scene`。
