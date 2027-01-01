# Windows native: two settings

**Shelved.** The observer window and local LLM inference are shelved together and are not being advanced. This file is an archive of the observer Windows programs. Current play is `build\theword_walk.exe`; see [`PLAY.txt`](PLAY.txt).

This note covers the observer Windows programs: `target\debug\app.exe` and `build\theword_view.exe`.

The two settings are:

1. 高科技都市的废土末日
2. 黑暗奇幻中世纪

World packs live in `worlds\wasteland\` and `worlds\darkfantasy\`. There is no `worlds\wasteland.yaml` and no `worlds\darkfantasy.yaml`.

Finished offline runs:

- 8-turn对照: `runs\wasteland_offline`, `runs\darkfantasy_offline`
- 50-turn: `runs\wasteland_50` with `runs\wasteland_50_cfg`, `runs\darkfantasy_50` with `runs\darkfantasy_50_cfg`
- Director copies: `runs\wasteland_50_dir2`, `runs\darkfantasy_50_dir2` (currently rewound to turn 40)

`app.exe` writes a run directory. `theword_view.exe` reads that directory and never writes it.

Checked on this machine on 2026-12-30 18:42: `theword_view.exe` is 18:05:11. The 18:05 shots `build\theword_view_wasteland_50.png` (18:05:16) and `build\theword_view_darkfantasy_50.png` (18:05:17) show Kenney silhouettes, factions, filter 「全部可见事件」, last non-ledger events 816 / 835, and the hint 「R 重载本局，F 切换筛选，I 查看账目全表」. The wasteland shot shows road tiles. Dark fantasy sky is night. Places still stand on a 36 m ring. `app.exe` is 18:02:01; `inject` and `rewind` refresh `material_pack.json`. Sound is wired in `view/theword_view.blood`. Headless shots do not prove volume. `theword_walk.exe` is 18:38:54. Walk shots: `theword_walk_wasteland.png` HUD 「你在：废土旷野」, `theword_walk_station.png` HUD 「你在：中央车站」.

Play notes: [`PLAY.txt`](PLAY.txt).

## Out of scope

Leave these out of this path:

- Browser builds, WASM, Playwright, Edge, and `node tools/bones screenshot` / `go` / `playtest`. Those Bones tools play the browser build on Windows.
- Inference setup: no server, no model, no `strata.toml` endpoint, no `STRATA_API_KEY`, no `inference.toml` program. The local LLM simulation entry is shelved for this phase. Do not run `chain` or `resume` without `--offline`. `chain` without `--offline` tries to build the inference client and exits if `STRATA_API_KEY` is unset.
- Editing `crates/` or `view/` source. Setting content lives in the world packs.
- Shipping a live inference process with the game.

`--offline` is a rules game. Planning falls back to local rules. It does not call a model. This phase keeps those offline runs.

## Build `app.exe`

From `C:\World\theword-git`, with the MSVC toolchain on `PATH`:

```powershell
cargo build -p app
```

The program is `C:\World\theword-git\target\debug\app.exe`. Run every `chain` and `resume` from the repository root. Checkpoints are written to a folder named from the run directory, relative to the current directory. `resume` from another directory reports `no checkpoint in run_dir`.

A finished run directory cannot be chained again. `chain` on `runs\wasteland_50` or `runs\darkfantasy_50` fails with `reentrant assembly`. Use `resume --offline` from the repository root to continue, or assemble a new empty run directory.

## Open the existing 50-turn runs

These directories are already assembled and chained. Validate and inspect them. Do not `init` or `chain` them again. Do not `inject` or `rewind` the对照 directories.

```powershell
cd C:\World\theword-git
.\target\debug\app.exe validate --run-dir .\runs\wasteland_50 --config-dir .\runs\wasteland_50_cfg
.\target\debug\app.exe inspect --run-dir .\runs\wasteland_50 --format text
.\target\debug\app.exe export --run-dir .\runs\wasteland_50 --verify-only

.\target\debug\app.exe validate --run-dir .\runs\darkfantasy_50 --config-dir .\runs\darkfantasy_50_cfg
.\target\debug\app.exe inspect --run-dir .\runs\darkfantasy_50 --format text
.\target\debug\app.exe export --run-dir .\runs\darkfantasy_50 --verify-only
```

`validate` is offline: no model, no child process. Success prints `validate ok` with era, 8 places, and 8 actors.

Each 50-turn run has `turns_completed == 50` and `conservation_error == false`. `inspect` is the readable timeline. The pack still contains ledger rows whose `text` is JSON. The native viewer default filter skips those rows.

The pack `cards.yaml` files give each actor `food: 80`. After 50 turns each actor has 30 food left. Do not copy the pack cards over a finished run.

## Assemble a new run from a world pack

`init --partial` reads only `partial.yaml`. That file holds `era`, `world_rules`, and `places`. It does not hold cards. `init` then writes a default `af_world.yaml` whose baseline is still 银本位 / 温和 and whose 地理 list is only the first place, a ring `roads.yaml`, and two default cards.

After `init`, copy the overlay files from the world folder over the run directory, then `validate` and `chain`.

Use a new empty run directory. Do not overlay onto `runs\wasteland_50` or `runs\darkfantasy_50`.

Wasteland pack files:

- `worlds\wasteland\partial.yaml`
- `worlds\wasteland\af_world.yaml`
- `worlds\wasteland\places.yaml`
- `worlds\wasteland\roads.yaml`
- `worlds\wasteland\cards.yaml`

Dark-fantasy pack files:

- `worlds\darkfantasy\partial.yaml`
- `worlds\darkfantasy\af_world.yaml`
- `worlds\darkfantasy\places.yaml`
- `worlds\darkfantasy\roads.yaml`
- `worlds\darkfantasy\cards.yaml`

`af_world.yaml` is JSON text. Keep the six keys `version`, `producer`, `world_class`, `world_rules`, `world_baseline`, `world_chain`. `world_rules` must stay a list of strings. A card `location` must match `places.yaml` exactly.

`roads.yaml` is the movement graph. The ring that `init` writes is not the pack graph. The viewer still places buildings on a 36 m ring and does not read `roads.yaml`. The wasteland scene draws road tiles between those ring places. Both packs also contain `light_obs.yaml`. Copy it when assembling a new run.

Example for a new wasteland run directory `.\runs\wasteland_new` and config directory `.\runs\wasteland_new_cfg`:

```powershell
cd C:\World\theword-git
.\target\debug\app.exe init --run-dir .\runs\wasteland_new --config-dir .\runs\wasteland_new_cfg --partial .\worlds\wasteland\partial.yaml
Copy-Item .\worlds\wasteland\af_world.yaml .\runs\wasteland_new\af_world.yaml -Force
Copy-Item .\worlds\wasteland\places.yaml   .\runs\wasteland_new\places.yaml   -Force
Copy-Item .\worlds\wasteland\roads.yaml    .\runs\wasteland_new\roads.yaml    -Force
Copy-Item .\worlds\wasteland\cards.yaml    .\runs\wasteland_new\cards.yaml    -Force
Copy-Item .\worlds\wasteland\light_obs.yaml .\runs\wasteland_new\light_obs.yaml -Force
.\target\debug\app.exe validate --run-dir .\runs\wasteland_new --config-dir .\runs\wasteland_new_cfg
.\target\debug\app.exe chain --run-dir .\runs\wasteland_new --config-dir .\runs\wasteland_new_cfg --turns 50 --seed 42 --offline --no-cache
```

Same sequence for dark fantasy, with `worlds\darkfantasy\partial.yaml` and the overlay files from that folder.

`chain --offline` does not start an inference process. It writes `events.jsonl`, `state.json`, `material_pack.json`, `opening.json`, and `view_pack.json`. Success ends with `app: worldsim: 完成`. Planner-fallback warnings and degrade lines about empty judge payloads are expected in this mode.

Trade goods in the simulation stay `钱`, `粮食`, and `物料`. Setting flavour belongs in place names, faction names, item names, and `world_rules`.

## Build and run `theword_view.exe`

The picture source is `C:\World\theword-git\view`. Bones builds games from `C:\World\bones-games-engine\games\theword_view`. Copy the Blood sources and the current assets across before a rebuild. The compiler environment is in [`docs/BONES_WINDOWS_TOOLCHAIN.md`](../BONES_WINDOWS_TOOLCHAIN.md): Blood 0.0.26, MSYS2 Clang, and the MSVC `INCLUDE` / `LIB` paths.

```powershell
Copy-Item C:\World\theword-git\view\*.blood C:\World\bones-games-engine\games\theword_view\ -Force
Copy-Item C:\World\theword-git\view\package.blood C:\World\bones-games-engine\games\theword_view\ -Force
Copy-Item C:\World\theword-git\view\assets\* C:\World\bones-games-engine\games\theword_view\assets\ -Recurse -Force

cd C:\World\bones-games-engine
blood check theword_view.main
blood build theword_view.main --release -o build\theword_view.exe
```

That asset copy includes:

- `assets\world.scene` — fallback meadow, used only when the run names no setting
- `assets\world_wasteland.scene` — wasteland ground, dust sky, Kenney GLBs under `assets\kenney\wasteland\`
- `assets\world_darkfantasy.scene` — dark-fantasy ground, `misty_night` sky, Kenney GLBs under `assets\kenney\darkfantasy\`
- `assets\wasteland\` and `assets\darkfantasy\` — recipe dressing
- `assets\packs\` — downloaded Kenney kits, including `env-kits` with 13 packs and 1364 GLBs; scenes use only a subset, copied into `assets\kenney\`
- `assets\ui\strings.zh.txt` — HUD string table, read by Blood
- `assets\fonts\zh.ttf`

`blood build` needs `INCLUDE` and `LIB`. Without them the native link fails on `string.h`.

Run from the Bones checkout so the program finds `games/theword_view/assets`. `SDL3.dll` must sit beside the exe. Point the viewer at a finished 50-turn run with `THEWORD_RUN`:

```powershell
cd C:\World\bones-games-engine
$env:THEWORD_RUN = 'C:\World\theword-git\runs\wasteland_50'
.\build\theword_view.exe
```

```powershell
$env:THEWORD_RUN = 'C:\World\theword-git\runs\darkfantasy_50'
.\build\theword_view.exe
```

A native check without leaving a window up:

```powershell
$env:BONES_HEADLESS = '1'
$env:BONES_FRAMES = '90'
$env:BONES_SHOT = 'C:\World\bones-games-engine\build\theword_view_wasteland_50.png'
$env:THEWORD_RUN = 'C:\World\theword-git\runs\wasteland_50'
.\build\theword_view.exe
```

```powershell
$env:BONES_SHOT = 'C:\World\bones-games-engine\build\theword_view_darkfantasy_50.png'
$env:THEWORD_RUN = 'C:\World\theword-git\runs\darkfantasy_50'
.\build\theword_view.exe
```

`BONES_HEADLESS` still uses the Windows program and Vulkan. It is not a browser check.

Controls: Left / Right step the active filter, Tab changes actor, F cycles 「全部可见事件 / 只看当前角色 / 账目全表」, I toggles the full ledger, R reloads `THEWORD_RUN`, WASD and Q/E fly the camera. The default filter skips ledger rows.

The viewer reads `material_pack.json` first, otherwise `events.jsonl` and `state.json`. `opening.json` and `view_pack.json` supply opening places and moves. `places.yaml`, `af_world.yaml`, and `state.json` supply place order, era, setting, and factions. When `THEWORD_RUN` is unset, the viewer reads `games/theword_view/assets/run`. That fixture currently has a pack, so an unset variable does not always print 「未设置 THEWORD_RUN」.

The walk entry is a separate program:

```powershell
cd C:\World\bones-games-engine
.\build\theword_walk.exe
```

On 2026-12-30 18:42 that exe is 18:38:54. Source lives in `view\walk`. Spawn shot HUD is 「你在：废土旷野」. Station shot HUD is 「你在：中央车站」. `theword_walk_places.log` records `walk: reached 中央车站` and `walk: reached 净水站`. Roads and small dressing use `tags=ghost`. Solid buildings still stop the capsule a few metres short of the place origin; HUD reach is 14 m. First slice: wasteland third-person walk, camera, and reaching places. Combat comes later. Walk controls: WASD walk, mouse look/orbit, Shift run, Space jump.

## Director inject and rewind

Work on a copy, not on `runs\wasteland_50` or `runs\darkfantasy_50`. Copy the run directory, the config directory, and the matching `*_snapshot` folder. Current `inject` and `rewind` rewrite `material_pack.json` on success. Then press R or restart the viewer. A manual `export` still works and is no longer required for the window to see the change.

`--at-hour` currently writes the event onto the current turn timeline. It does not wait for that hour.

## Asset packaging for the two settings

The simulation does not load pictures. Setting art belongs in the Bones game assets.

Current picture state, checked in the 18:05 native shots of the 50-turn runs:

- Two setting scenes. Wasteland uses dry ground, dust sky, Kenney buildings on a 36 m ring, and `city-kit-roads` tiles. The 18:05 wasteland shot shows those roads and event 816. Dark fantasy uses dark ground, Kenney buildings on the same ring, a night sky, and a few `modular-dungeon-kit` pieces in the scene file. The 18:05 dark-fantasy shot shows event 835.
- `assets/world.scene` remains the meadow fallback when a run names no setting.
- Actor looks are chosen per setting. Fox, giant, and robot are not used.
- HUD text is Chinese and comes from `strings.zh.txt`. Factions appear beside actor names. Daylight prints with two decimals.
- Places still stand on a ring. The loader does not read `roads.yaml`. Cave kit `modular-cave-kit` stays unused.
- From 18:34 the wasteland scene marks roads, cars, and small dressing `tags=ghost` so a walking capsule can cross the ring. Place buildings stay solid. The observer exe is still the 18:05 build. The 18:40 observer shot `theword_view_after_walk_scene.png` still shows roads and event 816.
- Default Left / Right skip ledger rows. F and I open the other filters.
- Sound is wired in `view/theword_view.blood`: wasteland loops `desert_wind_loop`, dark fantasy loops `campfire_loop`. Tab / F / R play `ui_tick`. Death plays `player_death`. Director or inject lines play `ui_success`. Ledger rows stay silent. Headless shots do not prove volume.
- `KitDesc.assets` is `games/theword_view/assets`. A development run starts from the Bones checkout.
- Keep the two settings' run exports apart. `THEWORD_RUN` selects which run the same exe shows.
- For a native launch of a 50-turn run, set `THEWORD_RUN`.
- Source Blood and setting scenes currently match `bones-games-engine/games/theword_view/`.

## Shortest working commands

```powershell
cd C:\World\theword-git
.\target\debug\app.exe validate --run-dir .\runs\wasteland_50 --config-dir .\runs\wasteland_50_cfg
.\target\debug\app.exe validate --run-dir .\runs\darkfantasy_50 --config-dir .\runs\darkfantasy_50_cfg

cd C:\World\bones-games-engine
$env:THEWORD_RUN = 'C:\World\theword-git\runs\wasteland_50'
.\build\theword_view.exe
$env:THEWORD_RUN = 'C:\World\theword-git\runs\darkfantasy_50'
.\build\theword_view.exe
```

Screenshot both:

```powershell
cd C:\World\bones-games-engine
$env:BONES_HEADLESS = '1'
$env:BONES_FRAMES = '90'
$env:BONES_SHOT = 'C:\World\bones-games-engine\build\theword_view_wasteland_50.png'
$env:THEWORD_RUN = 'C:\World\theword-git\runs\wasteland_50'
.\build\theword_view.exe
$env:BONES_SHOT = 'C:\World\bones-games-engine\build\theword_view_darkfantasy_50.png'
$env:THEWORD_RUN = 'C:\World\theword-git\runs\darkfantasy_50'
.\build\theword_view.exe
```

`blood build` needs the `INCLUDE` and `LIB` values from `docs/BONES_WINDOWS_TOOLCHAIN.md`.
