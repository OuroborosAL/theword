# Place map for the found pack

Maps copied files in this folder onto the sixteen named places. Paths are relative to `view/assets/packs/found/`.

Bones `.txt` / `.sfx` / `.tune` files are procedural recipes. They dress a Bones view; they are not `.glb` / `.wav`.

**CJK HUD:** `C:\World\theword-git\view\assets\fonts\zh.ttf` remains the Chinese HUD font even though its license is unclear (黑体 / SimHei, not copied into this pack). Latin display faces below are for titles and labels only.

**Weak fit** means the file can stand in, but it is the wrong era, the wrong object, or only a generic prop.

No place is empty. Five places have **no strong dedicated asset** and are dressed only with weak or generic stand-ins: 地下诊所, 净水站, 屋顶农场, 沼泽渡口, 绞刑场.

---

## Wasteland — 高科技都市的废土末日

Shared wasteland HUD faces: `fonts/wasteland/terminal.ttf`, `fonts/wasteland/future.ttf`. Tune bed: `tunes/night_circuit.tune`.

### 中央车站

- `models/wasteland/train.txt` — **weak fit**: Bones recipe is a green/red steam locomotive, not a maglev or metro set.
- `models/shared/bench.txt` — platform seating.
- `models/wasteland/street_lamp.txt`
- `models/wasteland/trash_can.txt`
- `sounds/wasteland/lift_ding.sfx` — **weak fit**: elevator chime, not a train PA.

Also usable: `sounds/shared/step_stone.sfx`, `fonts/wasteland/stencil.ttf` for station signage.

### 废弃商场

- `models/wasteland/vending_machine.txt`
- `models/wasteland/trash_can.txt`
- `models/wasteland/desk_lamp.txt` — **weak fit**: office lamp, not a shop fixture.
- `models/wasteland/camera.txt` — **weak fit**: handheld photo camera, not CCTV.
- `sounds/wasteland/storm_rain_loop.sfx` — leaky roof / broken skylight.

Also usable: `models/shared/lowpoly_crate.txt`, `sounds/wasteland/electric_hum_loop.sfx`.

### 地下诊所

No clinic bed, cabinet, or medical kit is in the found pack.

- `models/wasteland/desk_lamp.txt` — **weak fit**: exam-table lamp stand-in.
- `models/wasteland/console.txt` — **weak fit**: diagnostic terminal, not a clinic.
- `models/shared/bucket.txt` — **weak fit**: wash bucket.
- `models/shared/chair.txt` — **weak fit**: waiting chair.
- `sounds/dark-fantasy/spell_heal.sfx` — **weak fit**: holy heal chord, wrong genre.

Also usable: `sounds/wasteland/power_down_machine.sfx`, `tunes/deep_caves.tune` as underground bed.

### 数据塔

- `models/wasteland/satellite_dish.txt`
- `models/wasteland/console.txt`
- `models/wasteland/drone.txt`
- `sounds/wasteland/electric_hum_loop.sfx`
- `fonts/wasteland/terminal.ttf`

Also usable: `sounds/wasteland/forcefield_on.sfx`, `models/kenney-cc0/alien.glb` (**weak fit**: Kenney alien, not a server rack).

### 净水站

No pump hall, tank, or pipe kit is in the found pack.

- `models/wasteland/fire_hydrant.txt` — **weak fit**: street hydrant, not a treatment plant.
- `models/shared/bucket.txt` — **weak fit**: water carry.
- `models/dark-fantasy/well.txt` — **weak fit**: medieval wishing well.
- `sounds/wasteland/factory_loop.sfx` — **weak fit**: industrial machines, not waterworks.
- `sounds/shared/drizzle_loop.sfx` — **weak fit**: rain, not flowing process water.

### 黑市巷

- `models/wasteland/sci_crate.txt`
- `models/wasteland/jerrycan.txt`
- `models/wasteland/trash_can.txt`
- `models/wasteland/radio.txt` — **weak fit**: table radio, not a stall.
- `sounds/wasteland/pistol_shot.sfx`

Also usable: `models/wasteland/street_lamp.txt`, `sounds/wasteland/gun_reload.sfx`, `fonts/wasteland/typewriter.ttf`.

### 屋顶农场

No planter, crop, or greenhouse mesh is in the found pack. `hay_bale`, `wheelbarrow`, and `potted_plant` exist in Bones but were not copied.

- `models/shared/lowpoly_fence.txt` — **weak fit**: paddock rail on a roof.
- `models/shared/bucket.txt` — **weak fit**: watering.
- `models/dark-fantasy/well.txt` — **weak fit**: village well, not a roof cistern.
- `models/shared/pine_tree.txt` — **weak fit**: full pine, not a crop bed.
- `sculpts/ground.txt` — **weak fit**: generic ground sculpt.

Also usable: `sounds/wasteland/desert_wind_loop.sfx`.

### 封锁桥

- `models/wasteland/traffic_cone.txt`
- `models/wasteland/bollard.txt`
- `models/wasteland/turret.txt`
- `models/wasteland/car.txt` — **weak fit**: intact sports car, not a wreck.
- `sounds/wasteland/howling_wind_loop.sfx`

Also usable: `sounds/wasteland/forcefield_on.sfx`, `models/wasteland/traffic_light.txt`, `sculpts/ram.txt` as a barricade body (**weak fit**).

---

## Dark fantasy — 黑暗奇幻中世纪

Shared fantasy HUD faces: `fonts/dark-fantasy/carved.ttf`, `fonts/dark-fantasy/timber.ttf`. Combat bed: `tunes/last_gate.tune`.

### 城堡门

- `sculpts/gatehouse.txt`
- `sounds/dark-fantasy/iron_gate.sfx`
- `models/dark-fantasy/knight.fbx`
- `sculpts/knight.txt`
- `tunes/last_gate.tune`

Also usable: `models/dark-fantasy/cannon.txt`, `models/dark-fantasy/shield.txt`, `sculpts/masonry.txt`.

### 礼拜堂

No chapel or nave mesh is in the found pack. `tower.txt` is a castle keep, not a church.

- `sounds/dark-fantasy/church_bell.sfx`
- `models/dark-fantasy/candlestick.txt`
- `models/dark-fantasy/wall_torch.txt`
- `fonts/dark-fantasy/starry.ttf`
- `sounds/dark-fantasy/spell_heal.sfx` — **weak fit**: heal chord, not liturgy.

Also usable: `models/shared/bench.txt` as pews (**weak fit**), `sculpts/hermit.txt` as a cleric (**weak fit**).

### 铁匠铺

- `sounds/dark-fantasy/anvil_hit.sfx`
- `models/dark-fantasy/hammer.txt`
- `models/dark-fantasy/firewood.txt`
- `models/dark-fantasy/sword.txt`
- `sounds/dark-fantasy/campfire_loop.sfx`

Also usable: `models/dark-fantasy/axe.txt`, `sounds/dark-fantasy/pickaxe_hit.sfx`.

### 沼泽渡口

No boat, ferry, or swamp kit is in the found pack. `rowboat` and `swamp_night_loop` exist in Bones but were not copied.

- `sculpts/diver.txt` — **weak fit**: brass diving suit, not a ferryman.
- `models/dark-fantasy/boulders.txt` — **weak fit**: rocks at a landing.
- `sounds/shared/drizzle_loop.sfx` — **weak fit**: rain, not marsh insects.
- `sounds/dark-fantasy/cave_drips_loop.sfx` — **weak fit**: cave drips, not a ferry.
- `models/dark-fantasy/lantern.txt` — **weak fit**: landing light.

### 墓园

- `models/dark-fantasy/gravestone.txt`
- `models/dark-fantasy/shovel.txt`
- `sounds/dark-fantasy/ghost_wail.sfx`
- `sounds/dark-fantasy/owl_hoot.sfx`
- `models/dark-fantasy/fence.txt`

Also usable: `sounds/dark-fantasy/wolf_howl.sfx`, `models/shared/tree_stump.txt`.

### 酒馆

- `sounds/dark-fantasy/tavern_loop.sfx`
- `models/dark-fantasy/barrel.txt`
- `models/shared/stool.txt`
- `models/shared/table.txt`
- `models/dark-fantasy/lantern.txt`

Also usable: `sounds/shared/step_wood.sfx`, `models/dark-fantasy/candlestick.txt`, `fonts/dark-fantasy/brass.ttf`.

### 法师塔

- `models/dark-fantasy/tower.txt`
- `models/dark-fantasy/crystal.txt`
- `models/dark-fantasy/potion.txt`
- `models/dark-fantasy/bookshelf.txt`
- `tunes/deep_caves.tune`

Also usable: `sounds/dark-fantasy/spell_fire.sfx`, `sounds/dark-fantasy/spell_lightning.sfx`, `fonts/dark-fantasy/starry.ttf`.

### 绞刑场

No gallows, gibbet, or scaffold mesh is in the found pack.

- `models/dark-fantasy/iron_cage.txt` — **weak fit**: hanging prison cage, not a gallows.
- `models/dark-fantasy/gravestone.txt` — **weak fit**: grave marker beside the square.
- `models/dark-fantasy/fence.txt` — **weak fit**: enclosure.
- `sounds/shared/player_death.sfx` — **weak fit**: generic death, not a hanging.
- `sounds/dark-fantasy/church_bell.sfx` — **weak fit**: civic bell.

Also usable: `sculpts/masonry.txt`, `sounds/shared/step_stone.sfx`.

---

## Places with no strong dedicated asset

| Place | Why |
|---|---|
| 地下诊所 | No medical props; only lamp, console, chair, bucket |
| 净水站 | No treatment-plant props; hydrant / well / bucket only |
| 屋顶农场 | No crops or planters in the copied pack |
| 沼泽渡口 | No boat or swamp loop in the copied pack |
| 绞刑场 | No gallows; cage and gravestone only |

Every place still has 2–5 found files listed above, including weak fits.
