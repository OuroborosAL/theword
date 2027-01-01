# Found asset pack

Local search only. Nothing was downloaded. Bones was not modified; files were copied out.

Settings:

- **wasteland**: 高科技都市的废土末日
- **dark-fantasy**: 黑暗奇幻中世纪
- **shared**: usable in both, or generic UI / primitives

Copied files below are license-safe (MIT, OFL-1.1, or CC0-1.0). License texts sit in `licenses/`.

Bones library models, sculpts, sounds, and tunes are **procedural recipes** (`.txt` / `.sfx` / `.tune`), not `.glb` / `.wav`. They load in the Bones view layer. There were **no** `.ogg`, `.wav`, `.obj`, or `.bvh` files on the searched paths.

## Copied

### Fonts

| Dest | Source | Setting | License |
|---|---|---|---|
| `fonts/wasteland/future.ttf` | `C:\World\bones-games-engine\engine\ui\packs\future.ttf` | wasteland | OFL-1.1 (Audiowide, renamed Bones Future) |
| `fonts/wasteland/terminal.ttf` | `C:\World\bones-games-engine\engine\ui\packs\terminal.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/wasteland/stencil.ttf` | `C:\World\bones-games-engine\engine\ui\packs\stencil.ttf` | wasteland | OFL-1.1 (Black Ops One) |
| `fonts/wasteland/pixel5.ttf` | `C:\World\bones-games-engine\engine\ui\packs\pixel5.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/wasteland/pixel8.ttf` | `C:\World\bones-games-engine\engine\ui\packs\pixel8.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/wasteland/seven.ttf` | `C:\World\bones-games-engine\engine\ui\packs\seven.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/wasteland/fourteen.ttf` | `C:\World\bones-games-engine\engine\ui\packs\fourteen.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/wasteland/tube.ttf` | `C:\World\bones-games-engine\engine\ui\packs\tube.ttf` | wasteland | OFL-1.1 (Tilt Neon) |
| `fonts/wasteland/typewriter.ttf` | `C:\World\bones-games-engine\engine\ui\packs\typewriter.ttf` | wasteland | MIT (drawn for Bones) |
| `fonts/dark-fantasy/carved.ttf` | `C:\World\bones-games-engine\engine\ui\packs\carved.ttf` | dark-fantasy | OFL-1.1 (Germania One) |
| `fonts/dark-fantasy/timber.ttf` | `C:\World\bones-games-engine\engine\ui\packs\timber.ttf` | dark-fantasy | OFL-1.1 (Almendra) |
| `fonts/dark-fantasy/starry.ttf` | `C:\World\bones-games-engine\engine\ui\packs\starry.ttf` | dark-fantasy | OFL-1.1 (Cinzel Decorative) |
| `fonts/dark-fantasy/brass.ttf` | `C:\World\bones-games-engine\engine\ui\packs\brass.ttf` | dark-fantasy | OFL-1.1 (Limelight) |
| `fonts/shared/latin.ttf` | `C:\World\bones-games-engine\engine\ui\packs\latin.ttf` | shared | OFL-1.1 (Noto Sans subset, renamed Bones Latin) |

OFL copies: `licenses/BONES-OFL-faces.txt`, `licenses/BONES-OFL-Noto.txt`.

### 3D meshes

| Dest | Source | Setting | License |
|---|---|---|---|
| `models/dark-fantasy/knight.fbx` | `C:\World\bones-games-engine\games\recipes\knight.fbx` | dark-fantasy | MIT (Bones-generated FBX) |
| `models/kenney-cc0/alien.glb` | `C:\World\k06-scratch\ai-engines\repos\Noemancer\assets\test\kenney-alien-cake\alien.glb` | wasteland | CC0-1.0 (Kenney Space Kit) |
| `models/kenney-cc0/tile.glb` | `C:\World\k06-scratch\ai-engines\repos\Noemancer\assets\test\kenney-alien-cake\tile.glb` | shared | CC0-1.0 (Kenney Tower Defense Kit) |
| `models/gltf-demo/walker.glb` | `C:\World\bones-games-engine-files\games\gltf_demo\assets\walker.glb` | shared | MIT (Bones glTF test walker; live `bones-games-engine` checkout has no copy) |
| `models/game-gym/cube.gltf` | `C:\World\k06-scratch\ai-engines\repos\game-gym\assets\models\cube.gltf` | shared | MIT (game-gym cube-gen) |
| `models/game-gym/start-pyramid.gltf` | `C:\World\k06-scratch\ai-engines\repos\game-gym\assets\models\start-pyramid.gltf` | shared | MIT (game-gym) |

### Bones model recipes (MIT)

Source folder: `C:\World\bones-games-engine\library\models\`

**wasteland** (`models/wasteland/`): `bollard`, `camera`, `car`, `console`, `desk_lamp`, `drone`, `fire_hydrant`, `jerrycan`, `mailbox`, `radio`, `robot`, `satellite_dish`, `sci_crate`, `spaceship`, `street_lamp`, `traffic_cone`, `traffic_light`, `train`, `trash_can`, `turret`, `vending_machine`, `wheel`, `wrench`.

**dark-fantasy** (`models/dark-fantasy/`): `axe`, `barrel`, `bookshelf`, `boulders`, `candlestick`, `cannon`, `chest`, `crate`, `crystal`, `dragon`, `fence`, `firewood`, `gravestone`, `hammer`, `iron_cage`, `lantern`, `lowpoly_lantern`, `old_key`, `pickaxe`, `potion`, `shield`, `shovel`, `sword`, `tower`, `wall_torch`, `well`, `windmill`.

**shared** (`models/shared/`): `bench`, `bucket`, `chair`, `lowpoly_barrel`, `lowpoly_crate`, `lowpoly_fence`, `pine_tree`, `stool`, `table`, `tree_stump`.

### Bones sculpts (MIT)

Source folder: `C:\World\bones-games-engine\library\sculpts\` → `sculpts/`

`beast`, `courier`, `diver`, `gatehouse`, `gauntlet`, `ground`, `hermit`, `knight`, `masonry`, `ram`, `rock`, `thrower`, `traveller`. Setting: dark-fantasy figures/architecture, plus `rock`/`ground` as shared ruin terrain. `courier`/`diver` are weaker fits and kept as extra bodies.

### Bones sound recipes (MIT)

Source folder: `C:\World\bones-games-engine\library\sounds\`

**wasteland** (`sounds/wasteland/`): `blast_huge`, `blast_small`, `car_horn`, `desert_wind_loop`, `electric_hum_loop`, `engine_start`, `factory_loop`, `forcefield_on`, `gun_reload`, `howling_wind_loop`, `laser_rifle`, `lift_ding`, `phone_ring`, `pistol_shot`, `plasma_shot`, `power_down_machine`, `power_up_machine`, `robot_death`, `rocket_launch`, `shotgun_blast`, `spaceship_hum_loop`, `step_metal`, `storm_rain_loop`, `tyre_screech`, `warp_in`.

**dark-fantasy** (`sounds/dark-fantasy/`): `anvil_hit`, `arrow_hit`, `axe_chop`, `bow_shot`, `campfire_loop`, `cannon_fire`, `cave_drips_loop`, `church_bell`, `door_creak`, `door_slam`, `dragon_breath`, `ghost_wail`, `horse_gallop`, `iron_gate`, `monster_bite`, `monster_roar`, `owl_hoot`, `pickaxe_hit`, `shield_block`, `spell_fire`, `spell_heal`, `spell_ice`, `spell_lightning`, `stone_crumble`, `sword_clash`, `sword_swing`, `tavern_loop`, `wolf_howl`.

**shared** (`sounds/shared/`): `drizzle_loop`, `howling_wind_loop`, `player_death`, `player_hurt`, `step_stone`, `step_wood`, `ui_close`, `ui_deny`, `ui_open`, `ui_success`, `ui_tap_soft`, `ui_tick`.

### Bones tunes (MIT)

| Dest | Source | Setting | License |
|---|---|---|---|
| `tunes/night_circuit.tune` | `C:\World\bones-games-engine\library\tunes\night_circuit.tune` | wasteland | MIT |
| `tunes/last_gate.tune` | `C:\World\bones-games-engine\library\tunes\last_gate.tune` | dark-fantasy | MIT |
| `tunes/deep_caves.tune` | `C:\World\bones-games-engine\library\tunes\deep_caves.tune` | dark-fantasy | MIT |

## Found, not copied

| Path | Setting | License status | Why not copied |
|---|---|---|---|
| `C:\World\theword-git\view\assets\fonts\zh.ttf` (same file in `C:\World\bones-games-engine\games\theword_view\assets\fonts\zh.ttf`) | shared CJK UI | unknown / likely proprietary 黑体 (SimHei) | No license file; Windows CJK fonts are not clearly redistributable |
| `C:\World\ProjectER\Project\Content\` (~186k `.uasset`) | dark-fantasy medieval | not safe (FromSoftware / Elden Ring content). Repo MIT covers tools, not extracted game art | Proprietary game assets |
| `C:\World\k06-scratch\ai-engines\repos\Noemancer\assets\test\kenney-alien-cake\cakeBirthday.glb` | neither | CC0-1.0 | License-safe, not usable for either setting |
| `C:\World\k06-scratch\ai-engines\repos\Noemancer\assets\test\material-reference\material-reference.glb` | neither | CC0-1.0 | Diagnostic material cards, not setting art |
| `C:\World\bones-games-engine-files\games\gltf_demo\assets\swatches.glb` | neither | MIT (Bones test fixture) | Material swatches, not setting art |
| `C:\World\k06-scratch\ai-engines\repos\Noemancer\assets\local-test\mixamo\manifest.json` | shared bodies | Mixamo; manifest says raw FBX redistribution is local-only | FBX files themselves are not on disk |
| `C:\Users\12257\Downloads` | — | — | No matching 3D/audio/font files |
| `C:\World\theword`, `C:\World\k06-scratch` except the Kenney/game-gym files above | — | — | No other matching packs |
| Windows / user Music / Documents / Desktop | — | — | No `.glb` `.gltf` `.fbx` `.obj` `.bvh` `.ogg` `.wav` `.ttf` packs |

## Counts

- Pack files on disk: 167 (`INDEX.md` included)
- Fonts copied: 14
- Mesh files copied: 6 (`.fbx` 1, `.glb` 3, `.gltf` 2)
- Bones model recipes copied: 60
- Bones sculpts copied: 13
- Bones sound recipes copied: 65
- Bones tunes copied: 3
- License sidecars: 5
- `.ogg` / `.wav` / `.obj` / `.bvh` found: 0
