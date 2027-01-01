# 低模下载清理

日期：2027-01-01。作者：环境包工人 `157b3ac7`。报告文件名按任务指定为 `99dabf31-lowpoly-purge.md`。没有提交 git。没有改 `view/walk/*.blood`。没有改 `world_wasteland_city.scene`。

任务：删掉先前下载、步行城已经不用的低模。真源在 `C:\World\theword-git\view\assets`。引擎副本在 `C:\World\bones-games-engine\games\theword_walk\assets`。

写本文件前重读了 Bones 技能、`docs/GOLDEN_RULES.md` 第 5 节、`docs/AGENTS.md`、`docs/reports/20270101/02250879-enterable.md`，并只读解析了 `view/assets/world_wasteland_city.scene` 的全部 `model file=` 路径。步行 Blood 只加载 `world_wasteland_city`，没有指向下列 staging 包。

---

## 1. 结果

合计释放 **690,894,684 字节**（约 659.0 MiB）。

| 批次 | 字节 | 说明 |
| --- | ---: | --- |
| 主路径清理 | 439,461,552 | 真源与引擎副本上的未引用楼壳、`city/buildings`、`city-kit-commercial`、zip 缓存、五个 staging 包。细账见 `_purge_log.txt` |
| 引擎误拷残留 | 36,731,484 | `games/theword_walk/assets/city/city/` 下未引用 Kenney 壳、低模楼、`building-0N.fbx`。细账见 `_purge_log_157b3ac7_nested.txt` |
| 低模角色暂存包 | 214,701,648 | `view/assets/packs/characters/`。步行城和步行 Blood 均无引用 |

删后复查：

- 真源 `world_wasteland_city.scene` 的 183 个唯一 `model file=` 路径，在 `view/assets` 下缺失 0。
- 引擎副本场景的同样 183 个路径，在引擎 `assets` 下缺失 0。
- `node tools/bones scene check games/theword_walk/assets/world_wasteland_city.scene`：`0 errors, 29 warnings, 2 notes`。745 things。警告仍是原先的重叠、悬空、埋地，没有缺模错误。
- Kenney 路砖 `kenney/wasteland/city-kit-roads/glb/road-straight.glb` 仍在真源和引擎副本。
- `city/hires`、`packs/hires-city`、`packs/hires-urban`、`packs/hires-env`、`packs/hires-cast`、`packs/hires-creatures`、`packs/souls-cast`、`kenney/darkfantasy` 仍在。

真源场景哈希 `5D0AD14CCA04070A185F000BE071FD63F81C255408176C1EC908FC00FFBBE7F3`，时间 `2027-01-01 03:23:44`。引擎场景哈希 `0419D6DF73B12C714E855453F2B573734A610C34A409204F2F865E416426F0F4`，时间 `2027-01-01 02:35:51`。两份场景哈希不同，但唯一模型路径集合相同。本工人没有改任何一份场景。

---

## 2. 删了什么

### 2.1 `view/assets/city/kenney/` 未引用楼壳和工业壳

步行城场景没有引用下列文件。真源、引擎 `city/kenney/`、以及引擎误拷 `city/city/kenney/` 都已删。

- `building-b.glb` `building-c.glb` `building-d.glb` `building-f.glb` `building-g.glb` `building-h.glb` `building-i.glb` `building-j.glb` `building-k.glb` `building-l.glb` `building-m.glb` `building-n.glb`
- `skyscraper-b.glb` `skyscraper-d.glb` `skyscraper-e.glb`
- `factory-door.glb` `factory-tall.glb`；误拷目录另有 `factory-wall.glb`
- `ind-a.glb` `ind-b.glb` `ind-c.glb` `ind-d.glb` `ind-e.glb` `ind-f.glb` `ind-g.glb` `ind-h.glb` `ind-j.glb` `ind-k.glb` `ind-m.glb` `ind-o.glb` `ind-q.glb` `ind-s.glb`
- `mod-house-a.glb` `mod-house-b.glb` `mod-house-c.glb`
- `mod-tower-a.glb` `mod-tower-b.glb` `mod-tower-c.glb` `mod-tower-d.glb`
- `chimney-large.glb` `chimney-med.glb`
- `hopper.glb` `machine-plain.glb` `container-c.glb` `low-a.glb` `wide-a.glb` `wide-b.glb` `mod-ac.glb`

真源这一组 5,656,652 字节。引擎正本同样 5,656,652 字节。

### 2.2 未引用低模楼 `city/buildings/`

场景没有引用。已删整目录：

- 真源 `view/assets/city/buildings/`：`quat-building.glb` `skyscraper-poly.glb` `town-house.glb` `hospital.glb` `billboard.glb` `big-building.glb`，5,841,412 字节
- 引擎 `city/buildings/`：同样 5,841,412 字节
- 引擎误拷 `city/city/buildings/`：同样 6 个文件，5,841,412 字节

### 2.3 `kenney/wasteland/city-kit-commercial/`

整包已删，真源和引擎副本各 594,198 字节。步行城不再引用。

冻结观察者 `world_wasteland.scene` 仍写着这些路径：`building-skyscraper-a.glb`、`building-a.glb`、`low-detail-building-wide-a.glb`、`detail-awning-wide.glb`、`building-e.glb`、`building-skyscraper-c.glb`。按本轮命令删除该包，并且不改观察者场景。观察者若再加载，这 6 个模型会缺文件。

### 2.4 zip 缓存

- `view/assets/packs/env-kits/_tex_fetch/*.zip`：19,096,847 字节
- `view/assets/packs/urban-extra/_zips/`：72,828,215 字节

引擎副本没有这些 packs。

### 2.5 未引用 staging 包

步行城场景和 `view/walk/*.blood` 都没有指向这些目录。已删：

- `view/assets/packs/city-wasteland/`
- `view/assets/packs/wasteland/`
- `view/assets/packs/urban-extra/`
- `view/assets/packs/env-kits/`
- `view/assets/packs/darkfantasy/`

`world_darkfantasy.scene` 引用的是 `kenney/darkfantasy/`，不是 `packs/darkfantasy/`。前者留下。

主路径 staging 包在 zip 子目录先删之后，剩余合计 323,351,966 字节。

### 2.6 残留 `building-0N.fbx`

真源 `city/ruins/` 开工时已经没有 `building-0N.fbx`。`packs/city-wasteland/oga-apocalyptic-buildings/building-01.fbx` 到 `building-07.fbx` 随 staging 包一起删。

引擎误拷目录仍有：

- `assets/city/city/ruins/building-01.fbx` … `building-07.fbx`，7 个文件，25,217,348 字节

这 7 个已删。正本 `city/ruins/billboards-4-types.fbx` 和 `wreckage-3-types.fbx` 仍在。

### 2.7 低模角色暂存包

`view/assets/packs/characters/` 已整包删除，214,701,648 字节。里面是 KayKit Adventurers / Skeletons、Quaternius Universal / Modular / UAL 的低模角色、武器和动画。

删除前复查：`world_wasteland_city.scene` 和 `view/walk/*.blood` 都没有引用 `packs/characters/`。引擎步行副本没有对应 packs 目录。包内许可证是各目录的 `LICENSE`、`CC0-1.0-legalcode.txt` 和 `LICENSES.md`。删除记录留在本报告。

`view/assets/packs/found/` 保留。它有字体、许可、配方和声音，观察者 `view/load.blood` 仍会读 `packs/found/`。

---

## 3. 留下的、场景仍引用的低模

下列路径仍被 `world_wasteland_city.scene` 引用，本轮不删。下一步要先换再删。

### Kenney 路与仍在用的 kit

- `kenney/wasteland/city-kit-roads/glb/road-straight.glb`
- `kenney/wasteland/city-kit-roads/glb/road-crossroad.glb`
- `kenney/wasteland/city-kit-roads/glb/road-bridge.glb`
- `kenney/wasteland/city-kit-roads/glb/construction-barrier.glb`
- `kenney/wasteland/city-kit-roads/glb/construction-cone.glb`
- `kenney/wasteland/city-kit-roads/glb/construction-fence.glb`
- `kenney/wasteland/car-kit/glb/ambulance.glb`
- `kenney/wasteland/car-kit/glb/cone.glb`
- `kenney/wasteland/car-kit/glb/police.glb`
- `kenney/wasteland/car-kit/glb/taxi.glb`
- `kenney/wasteland/car-kit/glb/van.glb`
- `kenney/wasteland/city-kit-industrial/glb/detail-tank-large.glb`
- `kenney/wasteland/city-kit-industrial/glb/shipping-container-a.glb`
- `kenney/wasteland/city-kit-industrial/glb/solar-panel-landscape-group.glb`
- `kenney/wasteland/city-kit-industrial/glb/water-tower.glb`
- `kenney/wasteland/factory-kit/glb/pipe-large-valve.glb`
- `kenney/wasteland/factory-kit/glb/scanner-high.glb`
- `kenney/wasteland/factory-kit/glb/screen-panel-wide.glb`
- `kenney/wasteland/survival-kit/glb/bedroll.glb`
- `kenney/wasteland/survival-kit/glb/bottle-large.glb`
- `kenney/wasteland/survival-kit/glb/fence-fortified.glb`
- `kenney/wasteland/survival-kit/glb/patch-grass-large.glb`
- `kenney/wasteland/survival-kit/glb/tool-hoe.glb`
- `kenney/wasteland/survival-kit/glb/workbench-anvil.glb`

### `city/kenney/` 仍引用的 25 个道具和车辆

`box-large.glb` `catwalk.glb` `container-b.glb` `crane.glb` `debris-bumper.glb` `debris-door.glb` `debris-plate.glb` `debris-tire.glb` `delivery.glb` `firetruck.glb` `garbage-truck.glb` `hatchback.glb` `machine.glb` `pillar-long.glb` `pipe-long.glb` `road-wall.glb` `rocks-large.glb` `screen-hang.glb` `sedan.glb` `suv.glb` `tank.glb` `taxi.glb` `truck.glb` `van.glb` `warning.glb`

### 街具、废墟、车辆

- `city/clutter/`：`barrier.glb` `bonfire.glb` `boxes.glb` `bricks.glb` `brick-wall.glb` `debris-pile.glb` `dumpster.glb` `fence-long.glb` `first-aid.glb` `gas-can.glb` `metal-fence.glb` `planks.glb` `propane.glb` `sofa.glb` `street-light.glb` `tent.glb` `tires.glb` `trash-open.glb`
- `city/postapo/`：`barrel.glb` `cinder-block.glb` `container-green.glb` `container-red.glb` `couch.glb` `hydrant.glb` `pallet.glb` `pallet-broken.glb` `pipes.glb` `plastic-barrier.glb` `rifle.glb` `shotgun.glb` `street-light.glb` `town-sign.glb` `traffic-barrier.glb` `traffic-light.glb` `trash-bags.glb` `water-tower.glb` `wheel.glb` `wheels-stack.glb`
- `city/cyber/`：`ac-b.glb` `ac-stacked.glb` `antenna.glb` `cable-long.glb` `computer-large.glb` `light-square.glb` `platform.glb` `scifi-barrel.glb` `scifi-crate.glb` `scifi-pillar.glb` `signs.glb` `streetlight.glb` `support.glb` `tank.glb` `turret.glb` `tv.glb` `tv-tower.glb`
- `city/vehicles/`：`car.glb` `jeep.glb` `mil-truck.glb` `pickup.glb` `police.glb` `sports.glb` `suv.glb` `taxi.glb`
- `city/ruins/billboards-4-types.fbx` `city/ruins/wreckage-3-types.fbx`
- 配方：`wasteland/drum.txt` `wasteland/fence.txt` `wasteland/neon_sign.txt` `wasteland/rubble.txt`

场景还引用一批 `city/hires/**`。那些是高精度件，本轮全部留下。

另外留下、且本轮命令明确要求保留：

- `view/assets/kenney/darkfantasy/` 与 `world_darkfantasy.scene` 所用资产
- 全部 hires 包、角色包、武器包
- `view/assets/packs/found/`

---

## 4. 没有删、以及原因

- 步行城仍引用的 Kenney 路砖、车、工业件、工厂件、生存件，以及 `city/kenney` 剩下的 25 个文件。命令要求先留着，等后续替换。
- `city/clutter`、`city/postapo`、`city/cyber`、`city/vehicles`、`city/ruins` 广告牌和残骸。场景仍引用。
- 全部 hires 与角色武器文件。
- `packs/found`。观察者 `view/load.blood` 仍会读它的配方和声音。
- `kenney/darkfantasy`。那是另一套场景，不在这次清理范围。
- 引擎误拷目录 `assets/city/city/` 里的 hires、clutter、postapo、cyber、vehicles、ruins 广告牌和残骸副本。命令禁止删 hires；该误拷树也没有被整树清掉，只拿走了未引用低模壳、低模楼和 `building-0N.fbx`。
- 观察者场景文件本身。命令要求冻结、不改观察者场景。
- hires 包里的下载 zip。那些不是这次点名的 Kenney 低模缓存。

没有因为“观察者仍引用 commercial 楼”而留下 `city-kit-commercial`。本轮命令写明整包删除，观察者冻结不改。

---

## 5. 还剩什么

街上主路仍是 Kenney `city-kit-roads`。出生街仍有 Kenney 车和街具。这些要等城市工人换完路面和街具后再从盘上删。

冻结观察者 `world_wasteland.scene` 仍指向已删的 commercial 楼。要恢复观察者画面，需要另派任务改那张旧图，或把 commercial 包重新放回。

引擎 `assets/city/city/` 仍是一份误拷城市树。本轮只清了其中的未引用低模壳、低模楼和废墟楼 FBX。

未提交 git。
