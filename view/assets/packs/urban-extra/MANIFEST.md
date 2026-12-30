# urban-extra staging manifest

Staged 2026-12-30 for the cyberpunk urban wasteland viewer.
All packs below are Kenney, CC0 1.0. Each pack folder keeps `License.txt` and `SOURCE.txt`.
Live scenes, `env-kits` GLBs, `view/assets/kenney`, and `city-wasteland` were not rewritten.

Skipped as already fully present under `view/assets/packs/env-kits`:
city-kit-industrial, retro-urban-kit, factory-kit, car-kit, city-kit-roads, survival-kit,
road-block-kit GLBs, modular-cave-kit GLBs, retro-fantasy-kit GLBs.

## New kits

| Pack | URL | License | GLB | PNG | Texture status |
| --- | --- | --- | ---: | ---: | --- |
| city-kit-suburban | https://kenney.nl/assets/city-kit-suburban (OGA mirror `kenney_city-kit-suburban_2.0.zip`) | CC0 1.0 | 40 | 1 | `Textures/colormap.png` present |
| city-kit-commercial | https://kenney.nl/assets/city-kit-commercial | CC0 1.0 | 41 | 1 | `Textures/colormap.png` present. Not fully present under env-kits; `view/assets/kenney` copy is incomplete |
| modular-buildings | https://kenney.nl/assets/modular-buildings (OGA mirror `kenney_modular-buildings.zip`) | CC0 1.0 | 108 | 1 | `Textures/colormap.png` present |
| building-kit | https://kenney.nl/assets/building-kit | CC0 1.0 | 79 | 1 | `Textures/colormap.png` present. OGA mirror failed; Kenney download succeeded |
| train-kit | https://kenney.nl/assets/train-kit (OGA mirror `kenney_train-kit_0.zip`) | CC0 1.0 | 103 | 1 | `Textures/colormap.png` present |
| prototype-kit | https://kenney.nl/assets/prototype-kit (OGA mirror `kenney_prototype-kit.zip`) | CC0 1.0 | 145 | 1 | `Textures/colormap.png` present |
| furniture-kit | https://kenney.nl/assets/furniture-kit | CC0 1.0 | 140 | 0 | Kenney GLB zip has no sidecar colormap; GLBs have no external texture refs. Older OGA `kenney_furniturePack.zip` was OBJ/FBX only and was replaced |
| blaster-kit | https://kenney.nl/assets/blaster-kit (OGA mirror `kenney_blaster-kit_2.1.zip`) | CC0 1.0 | 40 | 1 | `Textures/colormap.png` present |
| modular-space-kit | https://kenney.nl/assets/modular-space-kit (OGA mirror `kenney_modular-space-kit_1.0.zip`) | CC0 1.0 | 40 | 1 | `Textures/colormap.png` present |
| mini-arena | https://kenney.nl/assets/mini-arena (OGA mirror `mini-arena-1.0.zip`) | CC0 1.0 | 22 | 1 | `Textures/colormap.png` present |
| racing-kit | https://kenney.nl/assets/racing-kit | CC0 1.0 | 112 | 3 | Sidecar `Textures/checkers.png`, `net.png`, `tankco.png`. Older OGA racing zip had glTF/OBJ, not GLB, and was replaced |
| road-textures | https://kenney.nl/assets/road-textures | CC0 1.0 | 0 | 274 | Current Kenney 2D road tiles, tilesheet, and SVG. Older OGA `roads_textures.zip` had only 7 PNGs and was replaced |

New-kit totals: **870 GLB**, **286 PNG**.

## Texture recovery

These kits already had GLBs under `view/assets/packs/env-kits`, but the sidecar textures were missing. Recovered files sit here only.

| Pack | URL | License | PNG | Texture status |
| --- | --- | --- | ---: | --- |
| texture-recovery/modular-cave-kit | https://kenney.nl/assets/modular-cave-kit (OGA mirror `kenney_modular-cave-kit_1.0.zip`) | CC0 1.0 | 3 | Recovered `Textures/colormap.png` plus `variation-a.png` and `variation-b.png`. env-kits GLBs still reference `Textures/colormap.png` |
| texture-recovery/road-block-kit | https://kenney.nl/assets/road-block-kit (OGA mirror `kenney_road-block-kit_2.0.zip`) | CC0 1.0 | 3 | Recovered `Textures/colormap.png` plus `variation-a.png` and `variation-b.png` |
| texture-recovery/retro-fantasy-kit | https://kenney.nl/assets/retro-fantasy-kit | CC0 1.0 | 10 | Recovered GLB sidecar maps: barrel, cobblestone, cobblestoneAlternative, cobblestonePainted, details, fence, planks, roof, tree, water. OGA page for this kit returned 404 |

## Failed or unused

- Quaternius homepage timed out; no Quaternius packs staged.
- OpenGameArt `retro-fantasy-kit` page 404; recovered from Kenney instead.
- OpenGameArt `building-kit` zip failed; recovered from Kenney instead.
- OpenGameArt furniture and racing mirrors were older non-GLB archives; replaced with current Kenney GLB zips.
- Kenney `conveyor-kit` redirects to factory-kit, already on disk.
- Kenney `racing-kit-2`, `shooter-kit`, `arena-kit`, `modular-buildings-kit`, `retro-textures`, and `building-textures` returned 404.

Source zips remain under `_zips/` for re-extract. They are staging leftovers, not live scene assets.
