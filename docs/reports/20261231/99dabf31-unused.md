# 城市高精度件盘点 99dabf31

日期：2026-12-31。作者：资产验收工人 `99dabf31`。

本轮只盘点。没有改 `world_wasteland_city.scene`，没有改步行 Blood，没有下载，没有提交。

写本文件前重读了：

- `docs/GOLDEN_RULES.md` 第 5 节
- `view/assets/packs/hires-urban/CITY_READY.md`
- `view/assets/city/hires/ATTRIBUTION.md`
- `view/assets/world_wasteland_city.scene`
- `C:\World\refs\bones-world-map\town-streets-interiors\README.md`

场景和 `city/hires/` 都以当前磁盘重数为准。

---

## 0. 磁盘重数

| 项 | 数量 |
| --- | ---: |
| 场景 `entity` | **919** |
| 场景引用 `city/hires/` | **229** |
| `view/assets/city/hires/` 下 `.glb` | **97** |
| 其中已被场景引用 | **84** |
| 其中未被引用 | **13** |
| 场景引用但磁盘没有的路径 | **0** |

黄金规则第 5 节：街具可 `ghost`，地标楼保持实体，主路留出路宽，超过约 15 万三角的立面和成组电线杆只稀摆。场景注释也写了路宽 12 m、路心留空、户外件 `place on ground`。下一轮内街仍按这个摆：贴地、靠人行道、不占路心。

`pbr_textured_building` 仍在 `city/hires/`，场景 **0 引用**。世界尺寸约 391 × 408 m，**不能按原尺进城**。

---

## 1. `city/hires/` 每个 GLB 的场景引用

| 引用次数 | GLB |
| ---: | --- |
| 21 | `city/hires/apartment-polygoogle/apartment.glb` |
| 21 | `city/hires/street_lamp_01/street_lamp_01_2k.glb` |
| 10 | `city/hires/soviet-apartment/spah9lvl.glb` |
| 9 | `city/hires/fire_hydrant/fire_hydrant_2k.glb` |
| 8 | `city/hires/modular_urban_apartments_facade/modular_urban_apartments_facade_2k.glb` |
| 8 | `city/hires/street_lamp_02/street_lamp_02_2k.glb` |
| 7 | `city/hires/old_military_crate/old_military_crate_2k.glb` |
| 6 | `city/hires/modular_fire_escape/modular_fire_escape_2k.glb` |
| 6 | `city/hires/plastic_crate_03/plastic_crate_03_2k.glb` |
| 6 | `city/hires/rollershutter_door/rollershutter_door_2k.glb` |
| 5 | `city/hires/industrial_caged_sconce/industrial_caged_sconce_2k.glb` |
| 5 | `city/hires/rusted_wheel_rim_02/rusted_wheel_rim_02_2k.glb` |
| 4 | `city/hires/concrete_road_barrier/concrete_road_barrier_2k.glb` |
| 4 | `city/hires/metal_trash_can/metal_trash_can_2k.glb` |
| 4 | `city/hires/modular_chainlink_fence/modular_chainlink_fence_2k.glb` |
| 4 | `city/hires/modular_pipes_plastic_01/modular_pipes_plastic_01_2k.glb` |
| 4 | `city/hires/security_camera_02/security_camera_02_2k.glb` |
| 3 | `city/hires/boombox/boombox_2k.glb` |
| 3 | `city/hires/caged_hanging_light/caged_hanging_light_2k.glb` |
| 3 | `city/hires/CoffeeCart_01/CoffeeCart_01_2k.glb` |
| 3 | `city/hires/korean_fire_extinguisher_01/korean_fire_extinguisher_01_2k.glb` |
| 3 | `city/hires/large_iron_gate/large_iron_gate_2k.glb` |
| 3 | `city/hires/modular_factory_facade/modular_factory_facade_2k.glb` |
| 3 | `city/hires/mounted_fluorescent_lights/mounted_fluorescent_lights_2k.glb` |
| 3 | `city/hires/pull_chain_light_socket/pull_chain_light_socket_2k.glb` |
| 3 | `city/hires/spray_paint_bottles_02/spray_paint_bottles_02_2k.glb` |
| 2 | `city/hires/concrete_road_barrier_02/concrete_road_barrier_02_2k.glb` |
| 2 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1ta_001.glb` |
| 2 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1tc_001.glb` |
| 2 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1td_001.glb` |
| 2 | `city/hires/exterior_aircon_unit/exterior_aircon_unit_2k.glb` |
| 2 | `city/hires/flood_lights/flood_lights_2k.glb` |
| 2 | `city/hires/gothic_statue/gothic_statue_2k.glb` |
| 2 | `city/hires/hand_truck/hand_truck_2k.glb` |
| 2 | `city/hires/modular_airduct_circular_01/modular_airduct_circular_01_2k.glb` |
| 2 | `city/hires/modular_electricity_poles/modular_electricity_poles_2k.glb` |
| 2 | `city/hires/rollershutter_window_01/rollershutter_window_01_2k.glb` |
| 2 | `city/hires/steel_frame_shelves_01/steel_frame_shelves_01_2k.glb` |
| 1 | `city/hires/Barrel_01/Barrel_01_2k.glb` |
| 1 | `city/hires/Barrel_02/Barrel_02_2k.glb` |
| 1 | `city/hires/barrel_03/barrel_03_2k.glb` |
| 1 | `city/hires/barrel_stove/barrel_stove_2k.glb` |
| 1 | `city/hires/cardboard_box_01/cardboard_box_01_2k.glb` |
| 1 | `city/hires/church_polygoogle/church.glb` |
| 1 | `city/hires/church-polygoogle-b/church.glb` |
| 1 | `city/hires/covered_car/covered_car_2k.glb` |
| 1 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1te_001.glb` |
| 1 | `city/hires/factory-polygoogle-a/factory.glb` |
| 1 | `city/hires/factory-polygoogle-b/factory.glb` |
| 1 | `city/hires/hanging_industrial_lamp/hanging_industrial_lamp_2k.glb` |
| 1 | `city/hires/hostel-polygoogle/hostel.glb` |
| 1 | `city/hires/hotel-polygoogle/hotel.glb` |
| 1 | `city/hires/industrial_wall_lamp/industrial_wall_lamp_2k.glb` |
| 1 | `city/hires/ladder_sectioned_01/ladder_sectioned_01_2k.glb` |
| 1 | `city/hires/large_castle_door/large_castle_door_2k.glb` |
| 1 | `city/hires/metal_jerrycan/metal_jerrycan_2k.glb` |
| 1 | `city/hires/modular_airduct_rectangular_01/modular_airduct_rectangular_01_2k.glb` |
| 1 | `city/hires/modular_electric_cables/modular_electric_cables_2k.glb` |
| 1 | `city/hires/modular_fort_01/modular_fort_01_2k.glb` |
| 1 | `city/hires/modular_industrial_pipes_01/modular_industrial_pipes_01_2k.glb` |
| 1 | `city/hires/modular_metal_gutter/modular_metal_gutter_2k.glb` |
| 1 | `city/hires/modular_pipes/modular_pipes_2k.glb` |
| 1 | `city/hires/modular_street_seating/modular_street_seating_2k.glb` |
| 1 | `city/hires/modular-ruins-quaternius/modular-ruins.glb` |
| 1 | `city/hires/old_tyre/old_tyre_2k.glb` |
| 1 | `city/hires/overhead_crane/overhead_crane_2k.glb` |
| 1 | `city/hires/portable_generator/portable_generator_2k.glb` |
| 1 | `city/hires/power_box_01/power_box_01_2k.glb` |
| 1 | `city/hires/propane_tank/propane_tank_2k.glb` |
| 1 | `city/hires/rollershutter_window_02/rollershutter_window_02_2k.glb` |
| 1 | `city/hires/rollershutter_window_03/rollershutter_window_03_2k.glb` |
| 1 | `city/hires/rusted_wheel_rim_01/rusted_wheel_rim_01_2k.glb` |
| 1 | `city/hires/security_camera_01/security_camera_01_2k.glb` |
| 1 | `city/hires/security_light/security_light_2k.glb` |
| 1 | `city/hires/skyscraper-polygoogle/skyscraper.glb` |
| 1 | `city/hires/small_lpg_tank/small_lpg_tank_2k.glb` |
| 1 | `city/hires/temple-polygoogle/temple.glb` |
| 1 | `city/hires/trashbag/trashbag_2k.glb` |
| 1 | `city/hires/utility_box_01/utility_box_01_2k.glb` |
| 1 | `city/hires/utility_box_02/utility_box_02_2k.glb` |
| 1 | `city/hires/warehouse-lavender-harmony/warehouse.glb` |
| 1 | `city/hires/water_manhole_cover/water_manhole_cover_2k.glb` |
| 1 | `city/hires/WetFloorSign_01/WetFloorSign_01_2k.glb` |
| 1 | `city/hires/worn_metal_rack/worn_metal_rack_2k.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1tl_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1tp_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1ts_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1tt_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_1tx_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_2tds_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_2tds_002.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_2tus_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_3td_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_3td_002.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_3tds_001.glb` |
| 0 | `city/hires/dungeon-wall-set-1/dungeon_001_wall_3tus_001.glb` |
| 0 | `city/hires/pbr_textured_building/pbr_textured_building.glb` |

未引用 13 个里，12 个是地牢墙，1 个是 `pbr_textured_building`。Poly Haven 街具和工业件都至少被引用 1 次。

---

## 2. `CITY_READY.md` 的 ready GLB 是否已进城

对照的是任务点名的 `view/assets/packs/hires-urban/CITY_READY.md`。64 个 ready 件全部已在 `view/assets/city/hires/<id>/<id>_2k.glb`。缺件 **0**。

| ready GLB | 已拷进 city/hires | 场景引用 |
| --- | --- | ---: |
| `exterior_aircon_unit_2k.glb` | 是 | 2 |
| `large_iron_gate_2k.glb` | 是 | 3 |
| `modular_factory_facade_2k.glb` | 是 | 3 |
| `modular_fire_escape_2k.glb` | 是 | 6 |
| `modular_metal_gutter_2k.glb` | 是 | 1 |
| `modular_urban_apartments_facade_2k.glb` | 是 | 8 |
| `rollershutter_door_2k.glb` | 是 | 6 |
| `rollershutter_window_01_2k.glb` | 是 | 2 |
| `rollershutter_window_02_2k.glb` | 是 | 1 |
| `rollershutter_window_03_2k.glb` | 是 | 1 |
| `boombox_2k.glb` | 是 | 3 |
| `CoffeeCart_01_2k.glb` | 是 | 3 |
| `concrete_road_barrier_2k.glb` | 是 | 4 |
| `concrete_road_barrier_02_2k.glb` | 是 | 2 |
| `fire_hydrant_2k.glb` | 是 | 9 |
| `metal_trash_can_2k.glb` | 是 | 4 |
| `modular_chainlink_fence_2k.glb` | 是 | 4 |
| `modular_electricity_poles_2k.glb` | 是 | 2 |
| `modular_street_seating_2k.glb` | 是 | 1 |
| `security_camera_01_2k.glb` | 是 | 1 |
| `security_camera_02_2k.glb` | 是 | 4 |
| `security_light_2k.glb` | 是 | 1 |
| `street_lamp_01_2k.glb` | 是 | 21 |
| `street_lamp_02_2k.glb` | 是 | 8 |
| `utility_box_01_2k.glb` | 是 | 1 |
| `utility_box_02_2k.glb` | 是 | 1 |
| `water_manhole_cover_2k.glb` | 是 | 1 |
| `WetFloorSign_01_2k.glb` | 是 | 1 |
| `Barrel_01_2k.glb` | 是 | 1 |
| `Barrel_02_2k.glb` | 是 | 1 |
| `barrel_03_2k.glb` | 是 | 1 |
| `barrel_stove_2k.glb` | 是 | 1 |
| `caged_hanging_light_2k.glb` | 是 | 3 |
| `flood_lights_2k.glb` | 是 | 2 |
| `hand_truck_2k.glb` | 是 | 2 |
| `hanging_industrial_lamp_2k.glb` | 是 | 1 |
| `industrial_caged_sconce_2k.glb` | 是 | 5 |
| `industrial_wall_lamp_2k.glb` | 是 | 1 |
| `korean_fire_extinguisher_01_2k.glb` | 是 | 3 |
| `ladder_sectioned_01_2k.glb` | 是 | 1 |
| `metal_jerrycan_2k.glb` | 是 | 1 |
| `modular_airduct_circular_01_2k.glb` | 是 | 2 |
| `modular_airduct_rectangular_01_2k.glb` | 是 | 1 |
| `modular_electric_cables_2k.glb` | 是 | 1 |
| `modular_industrial_pipes_01_2k.glb` | 是 | 1 |
| `modular_pipes_2k.glb` | 是 | 1 |
| `modular_pipes_plastic_01_2k.glb` | 是 | 4 |
| `mounted_fluorescent_lights_2k.glb` | 是 | 3 |
| `portable_generator_2k.glb` | 是 | 1 |
| `power_box_01_2k.glb` | 是 | 1 |
| `propane_tank_2k.glb` | 是 | 1 |
| `pull_chain_light_socket_2k.glb` | 是 | 3 |
| `small_lpg_tank_2k.glb` | 是 | 1 |
| `steel_frame_shelves_01_2k.glb` | 是 | 2 |
| `worn_metal_rack_2k.glb` | 是 | 1 |
| `cardboard_box_01_2k.glb` | 是 | 1 |
| `covered_car_2k.glb` | 是 | 1 |
| `old_military_crate_2k.glb` | 是 | 7 |
| `old_tyre_2k.glb` | 是 | 1 |
| `plastic_crate_03_2k.glb` | 是 | 6 |
| `rusted_wheel_rim_01_2k.glb` | 是 | 1 |
| `rusted_wheel_rim_02_2k.glb` | 是 | 5 |
| `spray_paint_bottles_02_2k.glb` | 是 | 3 |
| `trashbag_2k.glb` | 是 | 1 |

另外，`hires-city/ready/` 的 60 个 GLB 也都已在 `city/hires/`。`church-polygoogle/church.glb` 进城后目录名是 `church_polygoogle`。这 60 个里，只有 12 个地牢墙还没被场景引用。

---

## 3. 下一轮内街可摆的未引用或少引用件

内街指 `x=±72`、路口 `z=108`、`z=132`。场景注释写明：街具贴地，路心留空。路宽 12 m，道具靠人行道，不要摆到路中。灯、垃圾、小工业件用 `tags=ghost`。

当前这三条街上已经有灯、消防栓、路障、货箱、轮毂、壁灯。下一轮优先补只引用 1 次的街具和工业件。

| 建议 | 路径 | 引用 | 三角 | 摆法 |
| --- | --- | ---: | ---: | --- |
| 1 | `city/hires/modular_street_seating/modular_street_seating_2k.glb` | 1 | 25156 | 人行道，贴地，ghost |
| 2 | `city/hires/utility_box_01/utility_box_01_2k.glb` | 1 | 4404 | 人行道边，贴地，ghost |
| 3 | `city/hires/utility_box_02/utility_box_02_2k.glb` | 1 | 6268 | 人行道边，贴地，ghost |
| 4 | `city/hires/water_manhole_cover/water_manhole_cover_2k.glb` | 1 | 6301 | 可贴路边，不要挡路心 |
| 5 | `city/hires/WetFloorSign_01/WetFloorSign_01_2k.glb` | 1 | 228 | 人行道，贴地，ghost |
| 6 | `city/hires/barrel_stove/barrel_stove_2k.glb` | 1 | 9216 | 墙根，贴地，ghost |
| 7 | `city/hires/modular_pipes/modular_pipes_2k.glb` | 1 | 94856 | 沿墙，贴地或贴墙，ghost |
| 8 | `city/hires/modular_electric_cables/modular_electric_cables_2k.glb` | 1 | 42078 | 沿墙，ghost |

还可补、但不是这 8 个首选：`hanging_industrial_lamp`、`industrial_wall_lamp`、`ladder_sectioned_01`、`metal_jerrycan`、`modular_airduct_rectangular_01`、`modular_industrial_pipes_01`、`modular_metal_gutter`、`worn_metal_rack`。它们现在也都只引用 1 次。

未引用的 12 个地牢墙适合地下，不适合内街地面。

### 重模，单独标出

超过 15 万三角，只稀摆，不要往内街加密：

| GLB | 三角 | 当前引用 |
| --- | ---: | ---: |
| `modular_urban_apartments_facade_2k.glb` | 270045 | 8 |
| `modular_electricity_poles_2k.glb` | 200610 | 2 |
| `modular_factory_facade_2k.glb` | 175014 | 3 |

`modular-ruins-quaternius` 是 141237 三角，未过 15 万，但已经摆了 1 处，不要再往内街加。

### 不可按原尺进城

`city/hires/pbr_textured_building/pbr_textured_building.glb`：场景 0 引用。尺寸约 390.71 × 408.28 × 176.13 m，原点不在网格内。继续标 **不可按原尺进城**。

---

## 4. 交回

- 未引用 GLB：**13**
- 建议先摆的 8 个路径：

1. `C:\World\theword-git\view\assets\city\hires\modular_street_seating\modular_street_seating_2k.glb`
2. `C:\World\theword-git\view\assets\city\hires\utility_box_01\utility_box_01_2k.glb`
3. `C:\World\theword-git\view\assets\city\hires\utility_box_02\utility_box_02_2k.glb`
4. `C:\World\theword-git\view\assets\city\hires\water_manhole_cover\water_manhole_cover_2k.glb`
5. `C:\World\theword-git\view\assets\city\hires\WetFloorSign_01\WetFloorSign_01_2k.glb`
6. `C:\World\theword-git\view\assets\city\hires\barrel_stove\barrel_stove_2k.glb`
7. `C:\World\theword-git\view\assets\city\hires\modular_pipes\modular_pipes_2k.glb`
8. `C:\World\theword-git\view\assets\city\hires\modular_electric_cables\modular_electric_cables_2k.glb`

本工人没有改场景。
