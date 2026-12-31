# Viewer gap: two settings

**搁置。** 观察者和本地 LLM 推演一起搁置，不再推进。本文件只作档案。

**Verified note, 2026-12-30 evening.** This file is a morning snapshot. Later native shots closed several gaps listed below: the 15:40 captures `build/theword_view_wasteland_50.png` and `build/theword_view_darkfantasy_50.png` show setting scenes, graybox buildings, Chinese HUD, two-decimal daylight, and a bottom line that skips ledger JSON. Still open: `strings.zh.txt` unread, Left/Right still step by eid, no `R` reload, places still on a 36 m ring, Kenney GLBs not in the scenes, dark-fantasy sky still `look=fair`. The rest of this note is unchanged.

Date: 2026-12-30. Read-only review of `C:\World\theword-git\view\` and the current export contracts. Nothing in `view/` was built, run or changed for this note. The only picture evidence is the existing capture `view/build/theword_view.png` (2026-12-30 15:06).

Settings to show:

1. 高科技都市的废土末日 (high-tech city, wasteland apocalypse)
2. 黑暗奇幻中世纪 (dark fantasy Middle Ages)

Scope: Windows native only. Browser, WASM and Playwright are out of scope.

## What the native viewer already does

- **Build and launch.** `view/README.md:16-22` builds `theword_view.main` with `blood build ... --release` from the Bones checkout. `C:\World\bones-games-engine\build\theword_view.exe` exists. `docs/BONES_WINDOWS_TOOLCHAIN.md` records the toolchain.
- **Run input.** `view/sync-run.mjs:14` copies `material_pack.json`, `events.jsonl`, `state.json`, `opening.json` and `view_pack.json` into `view/assets/run`. The loader reads `material_pack.json` first, else `events.jsonl` plus `state.json` (`view/load.blood:245-263`), then attaches `opening.json` and `view_pack.json` (`load.blood:213-227`). `THEWORD_RUN` overrides the folder (`load.blood:90-92`); otherwise the path is the literal `games/theword_view/assets/run`.
- **Opening and moves.** The exporter now writes `opening.json` once (from `cards.yaml`, all alive) and `view_pack.json` with the opening and the rows of `moves.jsonl` (`crates/app/src/wiring.rs:1342-1383`). The runner appends a move row after each successful `move_agent` (`crates/app/src/runner.rs:827-833`, `wiring.rs:1386-1407`).
- **Replay.** With an opening, `locate` starts from it, applies moves with `turn <= upto`, then applies events up to the cursor eid (`load.blood:292-309`). Without an opening it starts from the pack's final agents and undoes later events (`load.blood:310-333`).
- **Time text.** `frame_of` gives the twelve 时辰, the daylight value, night flag and the sight sentence (`load.blood:47-88`). The HUD shows it, the turn, the cursor, the actor list with 已故, and the current event (`view/theword_view.blood:96-126`). Key labels and hints are Chinese (`theword_view.blood:60-62,123`).
- **Chinese glyphs.** `k.speak()` runs before `k.show()` (`theword_view.blood:158-159`), and `view/assets/fonts/zh.ttf` (9.7 MB) is present. The capture shows Chinese HUD text rendered.
- **Scene.** One fixed scene: `sky look=fair`, a 130 m meadow with oaks, birches and bushes (`view/assets/world.scene:6-12`). Places are gold spheres on a ring of radius 9 m (`load.blood:341-347`, `theword_view.blood:69,148-151`). Actors are eight cast looks in roster order (`theword_view.blood:9,30,47`); the dead become grey spheres (`theword_view.blood:153-155`).
- **Camera.** A fly rig (`theword_view.blood:58`). When any actor exists the frame calls `k.follow` (`theword_view.blood:136-145`), which passes no fly input (`engine/kit/kit.blood:961`), and `mouse_look: false` disables look input (`engine/kit/kit.blood:764`). The capture shows an empty meadow with no place, actor or label in view, which fits a camera that never moved from its start.

## What the run files give the viewer today

| Need | Where it is | Viewer reads it? |
| --- | --- | --- |
| Place names, in order | `state.json` entry `places` (written at assembly, `crates/world/src/asm/world.rs:1934-1936`); `places.yaml` | No. Places are collected from actor locations, event `where` and moves (`load.blood:173-174,216,221-225`) |
| Roads | `roads.yaml`, pairs of place names (`crates/app/src/scaffold.rs:251-259`) | No |
| Era label | `af_world.yaml` `world_class.era` (`scaffold.rs:312`, `crates/app/src/pipeline.rs:842`) | No |
| Setting id | Nothing. No run file names a setting | No |
| Actor faction | `state.json` entry `agent/<name>/faction` (`crates/world/src/asm/world_social.rs:338-354`) | No |
| Actor state | `state.json` entries `agent/<name>/alive`, `location`, `reputation`, `debts`; pack `agents` | Pack agents only; the fallback reads only top-level `turn` and `hour` (`load.blood:238-243`) |
| Hour and day | pack `clock`, event `when.hour` and `when.day`, `state.json` entry `clock` | Pack `clock.hour` only; `when.hour` is not parsed (`load.blood:124-127`) |
| Weather | Nothing persisted. Weather is recomputed from seed and round on resume (`world.rs:524-533`), and the tier text (`无风`/`浮尘`/`扬沙`/`沙尘暴`/`强沙尘暴`, `crates/world/src/mech/weather.rs:30`) is not written to `state.json`, the pack or the checkpoints (`world.rs:1403-1411`) | No |
| Ambient light | Only inside turn `settle_notes` as `light=` (`crates/world/src/asm/engine.rs:592`) | No |

## Gaps per setting

Both settings share the same gaps. The table gives the target for each.

| Area | Today | 高科技都市的废土末日 | 黑暗奇幻中世纪 |
| --- | --- | --- | --- |
| Place layout | Ring of spheres in first-seen order; places never visited by an actor or event are missing; no labels; actors at one place overlap when their roster index differs by 3 (`load.blood:344`); unknown place maps to slot 0 (`load.blood:337`) | Places from `state.json` `places`, laid out as city blocks or districts on a paved grid, `path ... of=stones` streets, roads from `roads.yaml` drawn between places, Chinese place labels | Places as a village, keep and wilds; `path ... of=cobbles` or trodden earth; roads as tracks; labels |
| Sky and weather | `sky look=fair` fixed; daylight and night from the run never reach the sky | Map run hour to sun height; dust tiers to haze and `sky look=dust`; night to `night` or `dark_night`. Until weather is exported, use a fixed look per setting | Low light: `misty_night`, `moonlit`, `overcast`; `sky black=1` for true darkness lit by torches (`engine/sky/README.md`, looks list) |
| Props | None beyond the ground | Ruined towers from `building kind=tower ruined=0.6 worn=0.7` (`engine/kit/blocks.blood:70-79`); library models `sci_crate`, `car`, `drone`, `turret`, `satellite_dish`, `console`, `traffic_cone`, `trash_can`, `street_lamp`, `vending_machine`, `jerrycan` (`library/models/`) | `building kind=house/inn/smithy/chapel/castle style=stone/timber`; models `wall_torch`, `lantern`, `crystal`, `gravestone`, `sword`, `shield`, `iron_cage`, `well`, `tower`, `cannon`, `potion`, `candlestick`, `boulders`, `tree_stump`, `firewood` |
| Ground | Meadow, green | `cover dry` or `cover none`, grey or brown terrain colours, dead `plants` with high `bare` | `cover forest` or `leaves`, dark terrain colours, pines |
| Actor looks | Eight looks by roster index, including `fox`, `giant`, `robot`; the dead are spheres | Looks such as `explorer`, `courier`, `keeper`, `robot`; colour by faction | Looks such as `knight`, `witch`, `ranger`, `falconer`, `ferryman`; `wears` gear such as sword or cloak (`blocks.blood:107`) |
| Chinese HUD | Works in the capture; daylight printed raw (`天光 0.6241729605771482`); event kind shown as the wire word (`speech`); no era, weather or setting shown | Show setting name, era, 天况 text, two-decimal daylight, Chinese kind names | Same |

### Place layout

- Read the ordered place list from `state.json` `places` so every place exists even when nobody stands there, and keep first-seen order only as a fallback.
- Replace `place_pos` with a per-setting layout table keyed by place index, and spread actors at one place on a small grid instead of `offset % 3`.
- Draw roads from `roads.yaml` as scene `path` lines between the laid-out places.
- Put a Chinese label over each place with `Kit.pixel_of` (`engine/kit/lens.blood:78`) and `ui.scene_text`, or `Kit.marker_at` (`engine/kit/signs.blood:125`).
- Replay defects that move actors to the wrong place: moves are compared with the cursor eid (`load.blood:296`, `m.turn <= upto`), while the runner writes the clock turn (`runner.rs:832`); `previous_place` compares move turns with an eid (`load.blood:285`); every participant of an event is moved to the event `where` (`load.blood:301-306`), which for a death is the acting agent's place (`engine.rs:472,657`).

### Sky and weather

- Drive the sun from the run hour. A scene `sun azimuth height` overrides the look (`engine/kit/level.blood:1617-1621`), and `Kit.wear` changes look at run time (`engine/kit/mood.blood:6-9`). The level rewrites the look when it builds (`level.blood:1610-1613`), so set the run-driven sky after `level.follow` returns true (`engine/kit/README.md:37`).
- Use the selected event's `when.hour`, which needs parsing (`load.blood:124-127`).
- Weather per turn is not in any run file. Either export it (a run-side change, outside the viewer) or show a fixed look per setting and say so in the HUD.
- `daylight_at` uses `x^0.6875` (`load.blood:58-61`) where the kernel uses `powf(0.7)` (`crates/kernel/src/engine/daylight.rs:57`).

### Props

- Props are static scene content. One scene per setting (`world_wasteland.scene`, `world_darkfantasy.scene`) keeps each setting's ground, sky, buildings and props together; the viewer picks the scene at `Level.open` (`theword_view.blood:67`).
- `Level.edit` can add or move entities while running (`engine/kit/level.blood:347`), for props that depend on the run.
- `worn` needs `dirt.mat`, `moss.mat`, `crack.mat`, `water_stain.mat` and `poster.mat` in the assets (`blocks.blood:79`).
- Library models are used by name with `use NAME` or `model file=NAME.txt` (`engine/kit/README.md:78`); confirm each resolves from the viewer's assets folder in a native build.

### Actor looks

- Choose looks from a per-setting list, keyed by a stable hash of the actor name so the look survives stepping, and tint by `agent/<name>/faction` from `state.json`.
- Keep dead actors visible as the same body in a fallen or dimmed state instead of a grey sphere, so the roster stays readable.
- Cards carry no look, gender or age (`crates/world/src/asm/world.rs:111-117`), so looks stay a viewer choice.

### Chinese HUD

- Glyphs work. Format daylight with two decimals, translate the six event kinds, and add lines for setting, era and 天况.
- `zh.ttf` has no licence file beside it; add one before sharing a build.
- Check the HUD at 1280x720 and with long event texts; `scene_text` wraps at the window width (`engine/ui/widgets.blood:76-77`).

### Run selection and settings

- Nothing tells the viewer which setting a run belongs to. Options: a `THEWORD_SETTING` environment variable, a small `setting.json` written beside the run, or a mapping from `world_class.era`. The first two keep the viewer independent of free-text era labels.
- `sync-run.mjs` skips missing files and leaves older copies in place (`sync-run.mjs:15-16`), so a run without a pack can be shown through a stale pack. It also does not copy `places.yaml`, `roads.yaml`, `af_world.yaml` or `cards.yaml`.
- The untracked copy `C:\World\bones-games-engine\games\theword_view` shadows the in-place viewer and goes stale.

## Files later implementers may touch

Viewer side, in `C:\World\theword-git\view\`:

- `load.blood`: place list, roads, era, faction, event hour, daylight power, replay fixes
- `theword_view.blood`: scene choice, sky from run time, looks, labels, HUD lines, camera
- `theword_view_tests.blood`: tests for layout, look choice and hour parsing
- `assets/world.scene`, plus new `assets/world_wasteland.scene` and `assets/world_darkfantasy.scene`
- `assets/fonts/` (licence file), `assets/*.mat` if `worn` is used, optional `assets/styles/`
- `sync-run.mjs`: clear stale files, copy the extra run files
- `README.md`, `package.blood` only if a new dependency is needed

Outside the viewer, only if the user agrees:

- `crates/app/src/wiring.rs` `write_view_pack`: add weather tier, era, places and roads to `view_pack.json`
- `docs/BONES_WINDOWS_TOOLCHAIN.md`, `README.md`: launch notes

Do not touch `C:\World\bones-games-engine\engine\`, `games\theword_view\` or any kernel contract file.

## Ordered next 6 viewer tasks

1. **Run context.** Make `sync-run.mjs` clear `assets/run` before copying and also copy `places.yaml`, `roads.yaml`, `af_world.yaml` and `cards.yaml` (or their JSON equivalents). Teach `load.blood` to read `state.json` `places`, actor `alive`/`location`/`faction`, event `when.hour`, and a setting id from `THEWORD_SETTING` or `setting.json`. Remove the duplicate `games/theword_view`.
2. **Replay correctness.** Compare moves by the event's turn, fix `previous_place`, move only the acting participant, and apply death only to the named actor. Add tests with a real export.
3. **Camera and labels.** Replace the fly-plus-follow mix with one rig that frames all places (for example `group` or `iso wide`), and draw Chinese labels over places and actors.
4. **Two setting scenes.** Write `world_wasteland.scene` and `world_darkfantasy.scene` with ground, sky look, buildings, props and roads, and lay places out per setting from the ordered place list. Pick the scene from the setting id.
5. **Sky from the run.** After the level stands, set sun height from the selected event's hour and the look from the setting; use a fixed weather look per setting until weather is exported. Fix the daylight power and print two decimals.
6. **Looks and HUD.** Choose actor looks per setting by name hash, tint by faction, keep the dead as bodies, and add setting, era and Chinese event-kind lines to the HUD. Capture each setting at the first, middle and last event on Windows and check the labels, looks and sky.
