# hires-urban staging manifest

Staged 2026-12-31 for higher-precision cyberpunk urban wasteland dressing.
This folder does not contain Kenney kits. Those already live in `urban-extra`, `env-kits`, and `city-wasteland`.
Live scenes, `view/assets/city`, walk Blood, `crates/`, and `runs/` were not edited.
`hires-env` and `hires-cast` were not written.

All packs below are CC0 1.0. Each pack folder keeps `License.txt` and `SOURCE.txt`.

## Packs

| Pack | URL | License | Count | Texture status |
| --- | --- | --- | ---: | --- |
| polyhaven-models | https://polyhaven.com / https://api.polyhaven.com | CC0 1.0 | 64 GLB | 2K glTF packed to GLB with embedded JPEG maps. No external uri. No Draco / meshopt / Basis. Native Poly Haven masters go up to 4K/8K; those oversized maps were not downloaded. |
| polyhaven-textures | https://polyhaven.com | CC0 1.0 | 19 materials, 114 JPG | 2K maps, all 2048x2048 |
| ambientcg-2k | https://ambientcg.com | CC0 1.0 | 21 materials, 148 images | 2K JPG PBR sets. Preview PNGs are 512. No map exceeds 2048. |

Totals after the second pass: **64 GLB**, **262 loose PBR images**.

## Poly Haven models

Downloaded as 2K glTF, then packed to `*_2k.glb` with Node. Sidecar glTF, `.bin`, and textures remain under each model's `gltf/` folder.

| Model | Role | Meshes | Embedded images | Author |
| --- | --- | ---: | ---: | --- |
| modular_urban_apartments_facade | detailed apartment facade | 147 | 12 | James Ray Cock |
| modular_factory_facade | industrial shell / facade | 192 | 16 | James Ray Cock |
| modular_fire_escape | facade dressing | 7 | 6 | Juniix |
| rollershutter_door | industrial door | 2 | 4 | MP |
| modular_metal_gutter | facade trim | 12 | 3 | Maxim Domnin |
| modular_chainlink_fence | street barrier | 20 | 6 | James Ray Cock / Amal Kumar |
| modular_electricity_poles | street infrastructure | 103 | 6 | James Ray Cock |
| modular_industrial_pipes_01 | industrial pipes | 8 | 6 | Jorge Camacho |
| modular_airduct_rectangular_01 | industrial ducts | 18 | 6 | James Ray Cock |
| modular_electric_cables | cables | 49 | 6 | Kuutti Siitonen |
| portable_generator | industrial prop | 4 | 5 | James Ray Cock |
| exterior_aircon_unit | facade AC unit | 2 | 12 | Monsta3D |
| street_lamp_01 | street light, neon-capable | 1 | 4 | Josh Dean |
| street_lamp_02 | street light, neon-capable | 1 | 4 | Josh Dean |
| security_light | wall light, neon-capable | 2 | 4 | Maximilian Schuster |
| flood_lights | industrial lights, neon-capable | 60 | 7 | James Ray Cock |
| security_camera_01 | street prop | 1 | 4 | Alexander Otterbeck / Yann Kervran |
| fire_hydrant | street furniture | 10 | 6 | Gonçalo Felício |
| metal_trash_can | street furniture | 8 | 6 | GurJas Studios |
| concrete_road_barrier | street furniture | 1 | 3 | Amal Kumar |
| concrete_road_barrier_02 | street furniture | 1 | 3 | Amal Kumar |
| water_manhole_cover | street furniture | 2 | 3 | Raunox |
| utility_box_01 | street furniture | 1 | 3 | James Ray Cock |
| utility_box_02 | street furniture | 1 | 3 | James Ray Cock |
| modular_street_seating | street furniture | 16 | 12 | Stuart Attenborrow |
| old_tyre | rubble / debris | 1 | 3 | MP |
| rusted_wheel_rim_01 | rubble / debris | 1 | 3 | John Hutcheson |
| trashbag | rubble / debris | 1 | 3 | Benny Weimer |
| cardboard_box_01 | street clutter | 1 | 3 | Rahul Chaudhary |
| Barrel_01 | industrial clutter | 1 | 3 | Jorge Camacho |
| covered_car | abandoned vehicle | 5 | 3 | MP |
| spray_paint_bottles_02 | graffiti props | 2 | 3 | Riley Queen |

## PBR textures

Poly Haven 2K:
`asphalt_02`, `aerial_asphalt_01`, `concrete_floor_worn_001`, `cracked_concrete_wall`, `rusty_metal_02`, `green_metal_rust`, `red_brick`, `metal_plate`.

ambientCG 2K:
`Asphalt033`, `Road012A`, `Concrete034`, `Metal063`, `Facade001`, `Bricks097`, `Rust004`, `Ground037`, `PavingStones070`, `CorrugatedSteel005`.

`city-wasteland/ambientcg-ground` already has 1K versions of Asphalt033, Road012A, Concrete034, and Metal063. This folder adds the 2K sets and extra facade / brick / rust / paving / corrugated / ground materials.

## Ready to copy into `view/assets/city` later

These GLBs already have embedded 2K textures and can be copied as a city subset after a later scene pass:

- Facades: `modular_urban_apartments_facade_2k.glb`, `modular_factory_facade_2k.glb`
- Street: lamps, hydrant, trash can, barriers, manhole, utility boxes, seating, cameras, lights
- Industrial: pipes, ducts, cables, generator, AC unit, fence, poles, fire escape, shutter, gutter
- Debris: tyre, wheel rim, trashbag, cardboard box, barrel, covered car, spray cans

PBR maps can dress ground and walls later. They are not meshes.

Do not copy `_dl/` or `_probe/`. Those are download caches.

## Second pass, 2026-12-31

All probes and downloads in this pass used `curl.exe --noproxy "*"` after clearing `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `http_proxy`, `https_proxy`, and `all_proxy`.

### Direct-connect speeds

Measured with a short direct download. Prefer hosts above 200 KB/s.

| Host | Sample | Speed | Result |
| --- | --- | ---: | --- |
| ambientCG CDN | Asphalt031 2K zip | 1193 KB/s | used |
| ambientCG CDN | Facade002 2K zip | 564 KB/s | used |
| ambientCG CDN | Concrete016 2K zip | 328 KB/s | used |
| Poly Haven dl | street_lamp_01 2K diff | 281 KB/s | used |
| jsDelivr | three.js DamagedHelmet.bin | 262 KB/s | probed only; no urban CC0 pack chosen |
| NASA 3D home | science.nasa.gov/3d-resources | 221 KB/s | page only; no urban mesh downloaded |
| Poly Haven API | assets JSON | 171 KB/s | used for file lists |
| Quaternius.com | homepage | 137 KB/s | pack pages opened; downloads point at Drive / itch |
| ShareTextures | homepage | 110 KB/s | below 200 KB/s |
| poly.pizza | homepage | 74 KB/s | below 200 KB/s; also not higher precision than Kenney for this pass |
| CGBookcase CDN | thumbnail jpg | 80 KB/s | below 200 KB/s |
| CGBookcase | homepage | 66 KB/s | below 200 KB/s |
| NASA 3D earlier home probe | science.nasa.gov | 190 KB/s | below 200 KB/s on first direct sample |
| OpenGameArt | homepage | 34 KB/s | skipped large zips |
| TextureCan | homepage | 17 KB/s | skipped |
| GitHub raw | NASA-3D-Resources README | timeout | skipped |
| Smithsonian 3D | 3d.si.edu | HTTP 403 | skipped |
| 3DTextures | 3dtextures.me | HTTP 403 | skipped |

### New downloads

ambientCG 2K added: `Facade002`, `Facade006`, `Concrete016`, `Asphalt031`, `Road007`, `Metal032`, `PaintedMetal006`, `CorrugatedSteel009`, `Ground048`, `Bricks059`, `MetalPlates006`.

Poly Haven 2K textures added: `asphalt_04`, `asphalt_pit_lane`, `concrete_wall_007`, `concrete_tile_facade`, `rusty_metal_04`, `brick_wall_001`, `broken_brick_wall`, `painted_concrete`, `metal_grate_rusty`, `corrugated_iron`, `road_damaged`.

Poly Haven models added, packed to embedded 2K GLB: `large_iron_gate`, `rollershutter_window_01`, `rollershutter_window_02`, `rollershutter_window_03`, `modular_airduct_circular_01`, `modular_pipes`, `modular_pipes_plastic_01`, `barrel_stove`, `Barrel_02`, `barrel_03`, `rusted_wheel_rim_02`, `security_camera_02`, `power_box_01`, `hanging_industrial_lamp`, `industrial_wall_lamp`, `mounted_fluorescent_lights`, `ladder_sectioned_01`, `hand_truck`, `propane_tank`, `small_lpg_tank`, `plastic_crate_03`, `old_military_crate`, `korean_fire_extinguisher_01`, `WetFloorSign_01`, `boombox`, `CoffeeCart_01`, `worn_metal_rack`, `steel_frame_shelves_01`, `pull_chain_light_socket`, `industrial_caged_sconce`, `caged_hanging_light`, `metal_jerrycan`.

These are higher precision than Kenney: photogrammetry / high-poly PBR meshes and 2K PBR maps, not colormap kits.

### Failed or unused hosts

- Kenney was intentionally not downloaded again.
- Quaternius.com pages are CC0, but Downtown City MegaKit points at itch.io and Cyberpunk Game Kit points at Google Drive. No direct zip on quaternius.com.
- OpenGameArt homepage was 34 KB/s. Large zips were not started.
- poly.pizza responded, but homepage speed was 74 KB/s and the models already staged from that host are not higher precision than Kenney.
- ShareTextures, CGBookcase, and TextureCan responded below 200 KB/s.
- GitHub raw timed out. jsDelivr was fast, but this pass did not find a needed urban pack there.
- Smithsonian 3D homepage returned 403. The public API returned Draco-compressed GLBs, which this pack rejects.
- 3DTextures returned 403.
- NASA 3D is free to download, but the useful models are spacecraft / mission assets, not urban wasteland dressing. GitHub mirror timed out.
- Sketchfab login walls and commercial rips were skipped.
- No commercial rips.

## Bones notes

- Packed GLBs have embedded images and no external texture uri, so they meet the later scene requirement better than sidecar-only Kenney GLBs.
- Textures downloaded for Bones use are 2K or smaller.
- Poly Haven source assets also exist at 4K/8K. Those oversized maps were left on the host.
- ambientCG preview PNGs are 512 and are not the PBR maps.
