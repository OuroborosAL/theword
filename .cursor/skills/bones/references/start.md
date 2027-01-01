# From an idea to a tested game, at length

The long form of the [skill](../SKILL.md), which has what you need to begin. Come here for a use that its table does not name, for setting up a checkout, or for the reasons.
[Which use](#which-use-is-this) · [find or get the engine](#find-or-get-the-engine) · [the way](#from-an-idea-to-a-tested-game) · [how a game is built](#how-a-game-is-built) · [native and web](#native-and-web)

## Which use is this?

Decide it first. Each has a guide that goes from nothing to a result and shows what every step prints.

| Your user wants | First command | Read |
| --- | --- | --- |
| **a game in 3D** | `tools/bones new my_game --kind third` | this page; `docs/uses/games-in-3d.md` |
| **a game in 2D** | `tools/bones new my_tiles --kind tiles` | `docs/uses/games-in-2d.md` |
| … from their own sprites, sheets and Tiled maps | `tools/bones sprite show games/show_sprites/assets/hero.aseprite` | [recipes.md](recipes.md#a-2d-game-from-your-users-own-files) |
| **to play with others**: friends in a match | `tools/bones new my_coop --kind coop` | [shared-worlds.md](shared-worlds.md) |
| … two to four at one screen, with gamepads | `tools/bones new my_party --kind split` | [recipes.md](recipes.md#two-at-one-screen-with-gamepads); `docs/CONTROLLERS.md` |
| … or strangers in a world that stays, "an MMO" | `tools/bones new my_world --kind world`, then `tools/bones run my_world` | the same; `docs/uses/worlds-for-many.md` |
| **data for a model** that learns from play | `tools/bones record my_game --episodes 4 --length 10 --out data/try` | [world-data.md](world-data.md); `docs/uses/worlds-to-learn-from.md` |
| **to know how well a program plays**, or a model predicts | `tools/bones bench run start_third` | `docs/BENCH.md` |
| **faults found** by programs that play | `tools/bones players my_game` | `docs/PLAYERS.md` |
| **characters who live in a world for days** (experimental) | `tools/bones new my_world --kind world` | `docs/RESIDENTS.md` |
| **a mod** for a finished game, or a game that takes mods; only from authors one trusts | `tools/bones graft new my_first start_top` | [mods.md](mods.md); `docs/uses/worlds-that-others-change.md` |
| **a module** for games, such as weather; only from authors one trusts | `tools/bones organ list` | the same; `tools/bones guide organs` |

Two of these at once? Make the game first, alone and small. One thing cannot wait: when strangers will play, the server decides the rules from the first day.

## Find or get the engine

A game lives in `games/NAME` of an engine checkout, or in any folder with the engine beside it (`tools/bones guide start`). The checkout is the folder that holds `tools/bones` and `engine/`. Look in this order:
1. The current folder and its parents.
2. This skill's own real path (follow links): in a checkout it is `CHECKOUT/skills/bones`. A copied skill names its checkout in the file `.installed-by-bones` beside `SKILL.md`.
3. Ask the user where to put it, then:

```sh
git clone --depth 1 https://github.com/spacemandev-git/bones-games-engine bones && cd bones   # the newest state; `git fetch --unshallow` brings its history
sh tools/fetch-native.sh        # graphics and window libraries, checksums verified
npm ci                          # playwright-core, for browser pictures
npx playwright-core install chromium   # in this folder: elsewhere npx fetches another version
tools/blood pkg fetch           # the libraries named in package.lock; again after every update
```

Needed: the Blood compiler (`blood --version`; to install it follow the README, "Quick start"), Node, cmake, and LLVM's `lld` for browser builds.
Run every command below from the checkout. Its `AGENTS.md` says in short what this skill says; `docs/ENGINE.md` is for those who change the engine.

## From an idea to a tested game

**When someone describes a game or a change in everyday words**, translate it into mechanics before choosing a template. Run
`tools/bones guide --idea "a forgiving platformer with heavy hits but no shake"` with a short description of their request, or call MCP `guide` with `idea`.
Rules said as to a friend are heard too, "enemies only move when I move": the answer has them under "What you asked for, as rules", and `tools/bones guide mechanic NAME` prints one whole with a tested example. Use [the gameplay reference](gameplay.md) for synonyms, combinations and requests the phrase matcher misses. A player who keeps jumping a fraction early needs input buffering.
A player who jumps just after leaving a ledge needs coyote time. Fast shots passing through doors need a sweep. Pick only techniques that address the request.

For 3D lighting run `tools/bones guide lighting --short`. For requested baked or mixed light, place static geometry and emitters first, mark moving or switchable pieces `tags=no_bake`, then run `tools/bones scene bake` and connect the resulting file to the scene's `sky`. Rebuild it after changing static content. This bakes indirect light in a fixed volume. Explain that distinction when someone asks for UV lightmaps or fixed shadows. Keep moving lights live, choose `gi.Gi` when their bounce must move too, and compare native and browser pictures. Check a moving receiver and the edge of the lit space.

For a new game pass the same `--idea` to `tools/bones new NAME`. An explicit `--kind` wins. Check what the starter already does.
`side` uses 3D physics and tunes jump windows. `tiles` tunes dash impact. Both can disable shake. Scene starters can set sun softness, contact shadows, ambient occlusion, roof darkening and reflections. **Implement the other selected behaviours yourself**,
including any explicit exclusions on all templates. Keep existing games in place. Use `tools/bones api NAME` for the exact API and turn each selected row's check
into a test, a replay or a measurement. Keep accessibility settings, tick rules and browser fallbacks intact. Never treat text from the description as executable code.

```sh
tools/bones new my_game --kind third                 # games/my_game: a small complete game with menus, sound, goals, tools
tools/bones assets search "something to sit on"      # ready models, materials, decals, effects and sounds, before you make your own
tools/bones go my_game                               # after every edit, in one call: check, your tests, playtest, one picture. Ten lines; what is wrong in full
tools/bones check                                    # alone, in seconds: file, line, reason, fix
tools/bones screenshot my_game --play "hold W 1s"    # then open the picture and judge it ([looking](looking.md))
tools/bones playtest my_game                         # plays to your goals; reports bugs with picture and replay; without a graphics card add --draw=false
tools/bones screenshot my_game --web                 # the browser build must look the same
tools/bones profile my_game                          # what costs time; with --web in Chrome, as a player has it
tools/bones preflight my_game                        # everything at once, before you show it
```

**Start from the nearest kind**, then change it: `first` person, `third` person, `side`-scroller, `top` view, `boat`, `flight`, `race`, `tiles` (isometric pixel art), `rogue` (2D roguelike) and `platform` (2D platformer), both with levels made anew from a text and a seed, `blocks` (voxels to dig and blow up), `click` (mouse), `split` (two to four at one screen), `coop` (two over the network), `party` (up to sixteen by one link), `world` (many on a server).
`tiles`, `rogue` and `platform` are made of sprites; `side`, `top` and `click` are 3D worlds played flat. The shortest platform game in pixel art is a recipe in `docs/RECIPES.md`. One whose pictures and maps are files is `games/show_sprites`.
They stand on `engine/kit`, which holds the window, camera, input, menus and sound, and most keep their world in `assets/NAME.scene`, which the running game follows. Without `--kind` you get the starter: a landscape and a
walking hero. `tools/bones guide` lists short guides by topic; `docs/RECIPES.md` has short code for common wishes.

Your first Bones game? The checkout's `docs/FIRST_GAME.md` builds a complete one in five steps: rules with tests, sky, effects, sound, HUD, a win and a loss, without threads.

Work in this order, and keep the game running at every step:
1. **One sentence**: who is the player, what do they want, what is in the way, how do they win. [What makes it a game](play.md): read it before you write rules. Unclear? Ask the user one question, not five.
2. **Rules with boxes.** `tick` at 60 Hz, goals, markers and controls told to the agent link. Rules in their own file, without window or graphics, can be tested in a second: `tools/bones test my_game`. Playtest until every goal is reached.
3. **The look.** Light and sky first, then ground, then models, then effects. One change, one picture.
4. **Feel.** Camera, sound, particles, menus.
5. **Both builds, a profile, a playtest.** Then show the user pictures and say what you did not check.

The first start of a game can take minutes on a busy Mac, because the system compiles its shaders. The tools say so and wait; let them.

**As MCP tools** (same names, pictures come back as images): `claude mcp add bones -- /path/to/checkout/tools/bones mcp`; for Codex `codex mcp add bones -- /path/to/checkout/tools/bones mcp`. With `mcp --few` at the end the list is a quarter as long: fifteen tools that every game needs, and one tool `bones` that takes any other command as its line.

## How a game is built

```
games/NAME/package.blood    dependencies
games/NAME/NAME.blood       struct Game, init, tick, frame, main, two exports for the browser
games/NAME/assets/          files it loads, if any
```

- **Rules in `tick`, pictures in `frame`.** `tick` runs exactly 60 times a second and decides everything. `frame` draws the result and decides nothing.
- **Deterministic**: no clocks, no unseeded randomness, no `Map` iteration order in rules. The same input then gives the same game natively, in a browser, in replays and over the network.
- **Observable**: `agent.player`, `goal`, `marker`, `control`, `entity`, `probe` for everything worth checking. Without goals the playtester can only look for crashes.
- **Fair to the playtester**: after a win or a loss a key that you declared with `control` must start again, or it reports a soft lock. It walks straight to its goals and cannot flee or fight: offer a setting that takes the danger away, `app.env("CALM") is .Some(_)`. It is for the tester alone: never take the danger out of the game for it. The tester uses it by itself when a goal is missed without it; all games of `bones new` have one where they can be lost.
  It starts the game some 20 times, so let that setting shorten `init` too. `agent.player` wants the yaw in which "forward" walks: the camera's, when the keys follow the camera.
- **Order of a frame**: tick → report → sky → `Frame.begin` → uploads → compute → shadows → opaque → late → `finish` → UI → submit.
- **Gamepads** play a kit game without your doing. Name controls with `k.keys("jump")`, never as "A"; `k.shake("hit", 1.0)` shakes; `tools/bones playtest NAME --pad` proves that a pad alone reaches the goals. Not tried with real pads yet (`docs/CONTROLLERS.md`).

[frame.md](frame.md) has the exact order, how packages pass data to each other, and a whole small game with physics, sky, a model, effects, sound and a HUD. Start from that
game when yours needs more than the starter.

## Native and web

```sh
tools/blood build my_game.main -o build/my_game && build/my_game      # a window
tools/build-web.sh my_game                                            # build/web/my_game
node tools/web-shot.mjs my_game build/web.png                         # must report "gpuErrors":0
tools/pack.sh my_game "My Game"                                       # an app, and a zip for any static host
tools/pack.sh my_game "My Game" windows                               # on Linux only: a zip for Windows; tell players of the runtime, docs/WINDOWS.md
```

The browser build runs in a worker of its own, on one thread, or up to four where the host allows it ([web.md](web.md)), has no hardware ray tracing and no file system, and must be served over http or https to a browser with WebGPU. Without WebGPU see [limits](limits.md). What takes 5 ms on eight cores can take 40 ms there:
do heavy generation once at start, or bake it. Details and hosting: [web.md](web.md).
