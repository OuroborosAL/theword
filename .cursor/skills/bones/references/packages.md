# Which package for what

What each package is for, and its dependency line. The smallest code that works is in two more pages: **[packages-world.md](packages-world.md)** (pictures, worlds,
things that move) and **[packages-play.md](packages-play.md)** (people, sound, interface, 2D, film, several players). A whole game that drives land, hero, sky, a page of its own and chance together is [drive.md](drive.md).
`engine/NAME/README.md` (`tools/bones guide NAME` prints it) has the rest of one package, with measured costs and limits.

## Which package

| Need | Package |
| --- | --- |
| A whole small game: window, camera, input, menus, heroes, levels | `kit` |
| Meshes, light, shadows, materials, post effects | `gfx`, `geo` |
| Any object, from a text recipe | `model` |
| Models thought up while the game runs, without a stop | `k.model` of `kit`, or `live` |
| Surfaces from words | `mat` |
| Sky, clouds, weather, fog, time of day; twenty looks in one word: `sky look=moonlit` in a scene | `sky` |
| Bounce light and reflections | `gi` |
| Scans with millions of triangles | `vgeo` |
| Particle effects from words | `vfx` |
| A finished valley to walk in, with a hero | `stage` |
| Landscapes · forests and grass · villages · cities | `terrain` · `foliage` · `town` · `city` |
| A town, castle or station from pieces that fit, for players to build on | `pieces` |
| Dungeons, sewers, mines, bunkers, space stations with keys and doors | `dungeon` |
| One map that all of these ask and claim places on, and roads between them · a land without an end | `worlds`: `Chart` · `Endless`, copy `games/show_endless` |
| A house from a drawing of its floor plan | `floorplan`, `plans` |
| Planets, rings, asteroids and nebulae to fly among, from a few words: `planet gas storm` in a scene | `space` |
| A whole planet, from orbit to the ground | `globe` |
| Sea, rivers, lakes, floating things | `water` |
| Liquid, sand, smoke, fire you can pour | `fluid` |
| Rigid bodies, joints, a walking character: `tools/bones guide physics` | `phys` |
| Cars, boats, aircraft, tanks | `vehicle` |
| Flags, ropes, soft and breaking things | `cloth` |
| Buildings that break, collapse and burn | `ruin` |
| Worlds of blocks | `voxel` |
| People, animals, walking, clips | `anim` |
| Finished characters with faces, clothes and gear: [characters.md](characters.md) | `cast` |
| Paths and crowds | `nav` |
| Saves, replays, actions, guards, quests | `logic` |
| Turning back time, turns, curses, luck, decks, goods, votes: `tools/bones guide mechanic` | `rule` |
| Sounds from words, engines, music | `mixer` |
| Menus, bars, text, touch controls; one of 15 themes for all of it: `KitDesc.theme: "Timber"` | `ui` |
| Text in 34 scripts, from Arabic to Thai: only the call `k.speak()` before `k.show()`. Several languages with a choice in the settings: `k.texts(TABLE)`, `tools/bones words NAME --lang ar`, steps in `tools/bones guide interface` | `ui` (over `letters` and `lines`) |
| A 2D game; pixel art painted by rule, with palettes and figures that walk | `sprite` |
| Levels of a 2D game from a text and a seed: roguelike, platformer, cave, farm, island; `tools/bones guide levels` | `gen`, `seed`; from the side with `sprite.Jumper` |
| Figures of pixel art that stand in a 3D world, lit and with shadows | `standee` (in `kit`: `k.doll`, `k.stand`, the block `standee`) |
| Screen effects, over 3D and over 2D games: glass tube, dither, a palette, your own | `mat` |
| Cameras, cutscenes, films | `seq` |
| Playing a film's sounds, voices, clips and effects | `theatre` |
| A level as text | `scene` |
| Files: models, pictures, packs | `asset`, `gltf` |
| A match of 2 to 8 friends; encrypted sessions | `net` |
| The pages before a match, a link and invitations, for up to sixteen | `lobby` |
| A server for a world that strangers share: accounts, saving | `realm` (over `net` and `ws`) |
| Recorded play as training data | `episode`, used by `tools/bones record` |
| Tasks, runs and tables: who plays better | `bench`, used by `tools/bones bench` |
| Programs that play your game or look for faults in it, inside the game too | `pilot`, `tester` |
| How your game runs and is played at its players', with their yes: `KitDesc.tells`, `docs/TELEMETRY.md` | `telemetry` |
| Characters with habits and a memory; experimental | `residents` |
| Mods in a closed box, which nobody independent has checked: hosting them · writing them | `graft` · `nerve` (over `wasm`) |
| Modules that a game takes in: weather, fishing, your own | `organ`, and the folder `organs/` |
| Experimental, native only: shadows and reflections traced by the graphics card | `rays` |
| Figures of bones for a 2D game, from text or from DragonBones files, and flat pictures that bend where pins move them: [figures.md](figures.md) | `puppet` (over `sprite`) |
| Figures, moves and models from other programs: `.glb`, `.obj`. **FBX:** versions 6000 to 7700, with skeletons and moves. `tools/bones assets info FILE` says what was left out. Ship .glb: it is smaller and loads faster. Motion capture as `.bvh` for any figure: `Hero.learn_file` of `kit`. | `gltf`, `asset`; "A figure from an FBX file that moves and holds things" in `docs/RECIPES.md` |
| Your own 2D art from files: `.png`, `.gif`, `.webp`, `.jpg`, `.aseprite`, packed sheets, Tiled maps; one picture at most 2046 x 2046; look at it with `tools/bones sprite show FILE` | `art` |
| 2D pictures you make yourself from text, with a clear ground: cards, badges, icons, tiles, whole sheets of them: `tools/bones guide drawings` | `draw` |
| One look for all drawings and models of a game, or for a part of them (comic, cut paper, low poly, your own): `tools/bones guide styles` | `style` (over `draw`, `model`) |
| A whole running game as a cartoon, watercolour, pencil, one bit … or filmed by an old camera: `style art=cel` in the scene, `k.draw_as("cel")` in code | `style` (`games/show_styles`) |

Never guess a signature: `tools/bones api gfx` lists what a package offers, `tools/bones api gfx.Batch` one thing in full. For some packages `games/NAME_demo` is a working scene.

## Dependency lines

**Dependency lines** go in `games/NAME/package.blood`. Most need only a name; these need more:

| Package | Line |
| --- | --- |
| `rhi`, `plat` | `Dep { name: "rhi", allow_ffi: true }, Dep { name: "plat", allow_ffi: true }` |
| `math` | `Dep { name: "math", source: .Blood }` |
| threaded: `rule phys ruin nav anim cast figure model live terrain vgeo par` | `Dep { name: "phys", caps: [.Scheduler] }` |
| threaded and with own GPU code: `foliage cloth logic stage` | `Dep { name: "foliage", caps: [.Scheduler], allow_ffi: true }` |
| `net` | `Dep { name: "net", allow_ffi: true }` |
| `realm` | as in `games/realm_demo/package.blood` for a server, `games/realm_visitor/package.blood` for a player: it needs the rights of a server on both sides |
| all others | `Dep { name: "water" }` |

A threaded package also needs `caps: [.Scheduler]` in your `Package`, `Dep { name: "par", caps: [.Scheduler] }`, and the service
`std.tasks.Tasks`: see "Threads" in [blood.md](blood.md).

## A whole game

### kit: window, camera, input, menus, heroes and levels in one
`tools/bones new NAME --kind KIND` copies a game built on it; read that one rather than starting here. Its world is a scene file. `Dep { name: "kit", caps: [.Scheduler] }`.
```blood
fn open_mill() -> kit.Kit needs { rhi.Host, plat.Plat } {
    let k = kit.Kit.open(kit.KitDesc { title: "Mill", assets: "games/mill/assets", camera: "orbit distance 5" })
    k.bind("jump", "Jump", app.KEY_SPACE, kit.PAD_A)     // moving and looking are there already
    k.ready()
    k
}
```
