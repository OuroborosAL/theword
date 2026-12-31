# CITY_READY

Verified 2026-12-31 for Bones copy into `view/assets/city/`.
This worker did not write `view/assets/city/`.

Checks: GLB header, embedded images, no external uri, no Draco/meshopt/Basis, image edge <= 2048.
Result: **64 pass, 0 fail**. No repairs. No re-download.

Heavy models over 150k triangles. Place sparingly:
- `modular_urban_apartments_facade`: 270045 tris, 41311708 bytes
- `modular_electricity_poles`: 200610 tris, 25856760 bytes
- `modular_factory_facade`: 175014 tris, 51747092 bytes

| Role | GLB | Bytes | Tris | Meshes | Images | Max edge | Ready |
| --- | --- | ---: | ---: | ---: | ---: | ---: | --- |
| facade | `view/assets/packs/hires-urban/polyhaven-models/exterior_aircon_unit/exterior_aircon_unit_2k.glb` | 25432808 | 18986 | 2 | 12 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/large_iron_gate/large_iron_gate_2k.glb` | 8794836 | 38140 | 4 | 3 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/modular_factory_facade/modular_factory_facade_2k.glb` | 51747092 | 175014 | 192 | 16 | 2048 | yes, heavy |
| facade | `view/assets/packs/hires-urban/polyhaven-models/modular_fire_escape/modular_fire_escape_2k.glb` | 16771964 | 11322 | 7 | 6 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/modular_metal_gutter/modular_metal_gutter_2k.glb` | 6361056 | 16490 | 12 | 3 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/modular_urban_apartments_facade/modular_urban_apartments_facade_2k.glb` | 41311708 | 270045 | 147 | 12 | 2048 | yes, heavy |
| facade | `view/assets/packs/hires-urban/polyhaven-models/rollershutter_door/rollershutter_door_2k.glb` | 8663456 | 1104 | 2 | 4 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/rollershutter_window_01/rollershutter_window_01_2k.glb` | 8426892 | 1104 | 2 | 4 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/rollershutter_window_02/rollershutter_window_02_2k.glb` | 7971720 | 1120 | 2 | 4 | 2048 | yes |
| facade | `view/assets/packs/hires-urban/polyhaven-models/rollershutter_window_03/rollershutter_window_03_2k.glb` | 8339544 | 1120 | 2 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/boombox/boombox_2k.glb` | 9078560 | 10168 | 1 | 5 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/CoffeeCart_01/CoffeeCart_01_2k.glb` | 3831288 | 27659 | 3 | 6 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/concrete_road_barrier/concrete_road_barrier_2k.glb` | 10969388 | 60928 | 1 | 3 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/concrete_road_barrier_02/concrete_road_barrier_02_2k.glb` | 9831460 | 23822 | 1 | 3 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/fire_hydrant/fire_hydrant_2k.glb` | 14681060 | 86316 | 10 | 6 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/metal_trash_can/metal_trash_can_2k.glb` | 17469680 | 13960 | 8 | 6 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/modular_chainlink_fence/modular_chainlink_fence_2k.glb` | 16203736 | 89232 | 20 | 6 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/modular_electricity_poles/modular_electricity_poles_2k.glb` | 25856760 | 200610 | 103 | 6 | 2048 | yes, heavy |
| street | `view/assets/packs/hires-urban/polyhaven-models/modular_street_seating/modular_street_seating_2k.glb` | 26413824 | 25156 | 16 | 12 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/security_camera_01/security_camera_01_2k.glb` | 6976996 | 13571 | 1 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/security_camera_02/security_camera_02_2k.glb` | 6880580 | 12477 | 2 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/security_light/security_light_2k.glb` | 10526852 | 4668 | 2 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/street_lamp_01/street_lamp_01_2k.glb` | 6900596 | 30610 | 1 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/street_lamp_02/street_lamp_02_2k.glb` | 6085124 | 20338 | 1 | 4 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/utility_box_01/utility_box_01_2k.glb` | 7053680 | 4404 | 1 | 3 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/utility_box_02/utility_box_02_2k.glb` | 7096040 | 6268 | 1 | 3 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/water_manhole_cover/water_manhole_cover_2k.glb` | 7954336 | 6301 | 2 | 3 | 2048 | yes |
| street | `view/assets/packs/hires-urban/polyhaven-models/WetFloorSign_01/WetFloorSign_01_2k.glb` | 769708 | 228 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/Barrel_01/Barrel_01_2k.glb` | 2386236 | 2682 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/Barrel_02/Barrel_02_2k.glb` | 1180832 | 2688 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/barrel_03/barrel_03_2k.glb` | 2080308 | 1473 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/barrel_stove/barrel_stove_2k.glb` | 7352788 | 9216 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/caged_hanging_light/caged_hanging_light_2k.glb` | 9013524 | 22893 | 1 | 4 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/flood_lights/flood_lights_2k.glb` | 16816432 | 76868 | 60 | 7 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/hand_truck/hand_truck_2k.glb` | 10897760 | 13220 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/hanging_industrial_lamp/hanging_industrial_lamp_2k.glb` | 11972176 | 9530 | 1 | 5 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/industrial_caged_sconce/industrial_caged_sconce_2k.glb` | 8435208 | 26576 | 11 | 4 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/industrial_wall_lamp/industrial_wall_lamp_2k.glb` | 13962916 | 4446 | 1 | 7 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/korean_fire_extinguisher_01/korean_fire_extinguisher_01_2k.glb` | 5474548 | 9913 | 1 | 9 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/ladder_sectioned_01/ladder_sectioned_01_2k.glb` | 6676356 | 29140 | 4 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/metal_jerrycan/metal_jerrycan_2k.glb` | 10586196 | 20022 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_airduct_circular_01/modular_airduct_circular_01_2k.glb` | 5884492 | 14280 | 16 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_airduct_rectangular_01/modular_airduct_rectangular_01_2k.glb` | 4810612 | 45090 | 18 | 6 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_electric_cables/modular_electric_cables_2k.glb` | 17626900 | 42078 | 49 | 6 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_industrial_pipes_01/modular_industrial_pipes_01_2k.glb` | 16611292 | 12340 | 8 | 6 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_pipes/modular_pipes_2k.glb` | 18441244 | 94856 | 106 | 6 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/modular_pipes_plastic_01/modular_pipes_plastic_01_2k.glb` | 6703404 | 47788 | 15 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/mounted_fluorescent_lights/mounted_fluorescent_lights_2k.glb` | 5159808 | 17820 | 7 | 4 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/portable_generator/portable_generator_2k.glb` | 12452184 | 26419 | 4 | 5 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/power_box_01/power_box_01_2k.glb` | 8414248 | 21272 | 2 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/propane_tank/propane_tank_2k.glb` | 7894940 | 5238 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/pull_chain_light_socket/pull_chain_light_socket_2k.glb` | 6214340 | 10902 | 2 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/small_lpg_tank/small_lpg_tank_2k.glb` | 9664616 | 15042 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/steel_frame_shelves_01/steel_frame_shelves_01_2k.glb` | 5567916 | 4348 | 1 | 3 | 2048 | yes |
| industrial | `view/assets/packs/hires-urban/polyhaven-models/worn_metal_rack/worn_metal_rack_2k.glb` | 6788584 | 6372 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/cardboard_box_01/cardboard_box_01_2k.glb` | 6686740 | 16952 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/covered_car/covered_car_2k.glb` | 8052568 | 12592 | 5 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/old_military_crate/old_military_crate_2k.glb` | 9297104 | 10476 | 5 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/old_tyre/old_tyre_2k.glb` | 8669876 | 2880 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/plastic_crate_03/plastic_crate_03_2k.glb` | 9155520 | 21740 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/rusted_wheel_rim_01/rusted_wheel_rim_01_2k.glb` | 7702828 | 16440 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/rusted_wheel_rim_02/rusted_wheel_rim_02_2k.glb` | 7810820 | 15256 | 1 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/spray_paint_bottles_02/spray_paint_bottles_02_2k.glb` | 8039916 | 6576 | 2 | 3 | 2048 | yes |
| debris | `view/assets/packs/hires-urban/polyhaven-models/trashbag/trashbag_2k.glb` | 5272496 | 4482 | 1 | 3 | 2048 | yes |

Copy only the `*_2k.glb` files. Do not copy glTF sidecar folders, `_dl`, or `_probe`.
Lamps and small clutter can be ghost. Facades and the iron gate should stay solid.
