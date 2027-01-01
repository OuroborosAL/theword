# Commands

Run from the engine folder. `tools/bones help COMMAND` prints every option; an MCP client gets the same commands as tools with the same names.

## One table

| Want | Command |
| --- | --- |
| What exists | `tools/bones list` |
| What a package offers; one thing in full; a name by what it does | `tools/bones api kit` · `tools/bones api gfx.Batch` · `tools/bones api --find WORDS` |
| A search of all guides and sources | `tools/bones docs shadows` |
| A new game | `tools/bones new NAME --kind third`; `tools/bones help new` lists the kinds, and without one you get the starter |
| Something ready: models, materials, decals, effects, sounds | `tools/bones assets search "something to sit on"`, then `tools/bones assets use chair NAME` |
| How to go about a topic | `tools/bones guide`, `tools/bones guide scenes` |
| Type errors | `tools/bones check NAME`; without a name, of everything |
| One picture | `tools/bones screenshot NAME --play "hold W 2s, look left 45" --out build/a.png` |
| Many moments | `tools/bones sheet NAME --times 0.5,1,2 --play "hold W 2s"` |
| All round | `tools/bones sheet NAME --orbit 6` |
| The browser build | `tools/bones screenshot NAME --web` |
| The finished page, with real keys | `tools/bones playtest NAME --quick --keys "shot title, Enter, hold W 2s, shot walk"`; from a script of your own `visit` of `tools/browser.mjs`: [an example](drive.md#instead-of-a-page-of-your-own) |
| What to mend first in its pictures | `tools/bones look at NAME`, then the same with `--web` |
| Two pictures | `tools/bones compare build/a.png build/b.png` |
| Play it to its goals | `tools/bones playtest NAME`; `--pad` on a gamepad alone |
| A game for friends by one link, on one port, for a tunnel of the user's choice | `tools/bones share NAME` (goes on until it is stopped) |
| Faults that programs find who play by what they see | `tools/bones players NAME --minutes 1` |
| Who plays better, yours or ours | `tools/bones bench run start_third` |
| A figure, from all sides | `tools/bones character sheet ranger` |
| The user's own sprites and maps | `tools/bones sprite show FILE`; `tools/bones sprite check NAME` says what is wrong with all of a game's, and what to do; for pixel art `sprite check FILE.png --with "palette=8-bit size=16x24"`, for a screenshot `--with screen` |
| Cards, icons and other stills in one sheet | `tools/bones sprite pack A.png,B.png --with static --save games/NAME/assets/cards.png`; without `static`, `ruby-1` and `ruby-3` become a clip `ruby` |
| A whole scene for another program | `tools/bones scene export NAME --save build/level.glb`: names, pivots, parents, materials, lamps, in the places of the scene file; `--light` in fewer bytes. It says what it leaves out: sky, grass, water, people, effects |
| One model recipe in many colours, sizes or views | `tools/bones model view RECIPE --variants LIST --save games/NAME/assets/all.png`, or `model export … --save FOLDER`; `model check … --variants LIST` says which are sound; pieces for a board: `--base 38 --view "35 11; map=35 54"`; the list: `tools/bones model guide variants` |
| A card, badge or icon from a text recipe, or a sheet of them | `tools/bones sprite draw FILE --with "rank=7 size=512"`; `--save games/NAME/assets/cards.png`; one recipe with many settings: `--variants LIST`, one variant a line; the language: `tools/bones sprite guide` |
| A running game in an art style | `tools/bones style list --what looks`; `tools/bones screenshot NAME --env BONES_STYLE=cel`; to keep it `style art=cel` in the scene |
| Levels of a 2D game from a text and a seed | `tools/bones level show FILE --seed 3`, `level check` and `level many` (faults, and what is dull in how many levels); `tools/bones guide levels` |
| A screen from a text file: display, bag, shop, abilities | `tools/bones ui look FILE`, `ui check FILE`, `ui add NAME bag`; `tools/bones guide screens`, `guide abilities` |
| Armour, clothes and tools that people change while the game runs | `tools/bones guide equipment`; `tools/bones ui add NAME wardrobe` |
| A film from a file | `tools/bones video add film.mov NAME`, `video check NAME`; `tools/bones guide videos` |
| Whether a village, dungeon, land or scene is good with other seeds too | `tools/bones world many "river village" --seeds 24`: a sheet, and what is wrong or dull in words; also a scene, a recipe, a game with a `survey_of` |
| A finely detailed figure, ship or building with painted maps | `tools/bones sculpt guide`; `sculpt look FILE`, `sculpt export FILE --save build/x.glb` |
| Towns and castles from pieces that fit | `tools/bones pieces print harbour --save build/mine.pieces`, `pieces check`, `pieces look`; `tools/bones pieces guide` |
| Another look for drawings and models | `tools/bones style list`; `tools/bones style sheet --out build/styles.png`; then `--style NAME` on `sprite draw` and `model`, or `games/NAME/assets/styles.txt` for the whole game |
| Texts a language of the game lacks | `tools/bones words NAME --lang ar` |
| What a model file holds, and what was left out | `tools/bones assets info FILE` |
| Everything before others play it | `tools/bones preflight NAME` |
| Where the time goes | `tools/bones profile NAME`; `--save` keeps a baseline to compare with |
| Why it is slow or stutters in a browser | `tools/bones profile NAME --web`; in the running game Ctrl+Alt+P shows a panel (`docs/PERFORMANCE.md`) |
| Data for models that learn worlds | `tools/bones record NAME --hours 1 --layers rgb,depth`; `tools/bones record --help` |
| Tests of a package | `tools/bones test NAME` |
| Style | `tools/bones lint` |

`--out` files must be under `build/`. Set `BONES_SESSION=name` when several agents share a checkout.

## A game that stays open

```sh
tools/bones run NAME                          # headless and paused; --window shows it to a person
tools/bones play "hold W 1s, press Space"
tools/bones time step 60
tools/bones state                             # player, goals, controls, entities, probes, as text
tools/bones look --camera 8,5,8,0,1,0         # free camera: eye, then target
tools/bones set "jump speed" 8                # anything the game offers with agent.tune
tools/bones call restart                      # anything it offers with agent.command
tools/bones log
tools/bones stop
```

Input is text, one step after another: `wait 1s`, `hold W+Shift 2s`, `press Space`, `look left 90 0.5s`, `click left 640 360`, `tap 200 600`, `type "text"`,
`3x(press E, wait 0.5s)`. Overlap with `down W, wait 1s, press Space, up W`.
[All keys](../../../engine/input/README.md), by their words here and their constants in code: letters and digits, `Shift` is `app.KEY_LSHIFT`.

## Reading a playtest

```
FAIL beacons: 1 finding
goals 3/3: beacon 1 at 3.4 s, beacon 2 at 6.9 s, beacon 3 at 9.3 s; controls 5/5 work; frame 4.0 ms median, 413.9 ms worst at 320x180; … the machine is busy (load 21 on 10 cores): times are too high
1. FRAME SPIKE at 5.4 s: 35 slow frames …
   replay: bones play beacons --script build/agent/skill/playtest/beacons-1-frame-spike.txt --frame 323
```

This is real output. All goals were reached and all keys work; the spike was measured while other programs filled the machine, and the report says so. Measure again when
it is quiet before changing code. Replay a finding with the printed line before and after your fix. The tester walks and jumps on the ground plane: for menus, puzzles, flying or
combat, give it the way with `--play`, take the danger away with a setting of your own (`--env CALM=1`), or offer a number that shrinks towards the goal, `agent.probe("key distance", d)`.

## When something fails

| Symptom | Cause and cure |
| --- | --- |
| a tool prints `waiting for the system to compile its shaders` | the first start of a game, or after a shader change, can take minutes on a busy Mac. Let it run: it waits while the count grows, and later starts take seconds |
| `NAME draws frames but did not open its link` | the game lacks `Agent.open` in `init`, or `agent.begin` after `app.begin` |
| the picture is black, or `gpuErrors` is not 0 | read the first GPU message in the output; later ones follow from it |
| `bones set` or `bones call` says `Settable: none` | the game has not run a tick yet: `tools/bones time step 1` first |
| `wasm-ld` is missing | install LLVM's `lld` (macOS: `brew install lld`) |
| a menu or an end screen is half transparent in `tools/bones screenshot` | it fades in over drawn frames, and tools skip most of them. Use `tools/shot.sh NAME build/a.png 800` |
| the figure is missing or the camera lags in `sheet` or `screenshot --play` | tools skip most drawn frames. Ease the camera before `if !agent.drawing()`, not after it |
| the tester walks past its markers | `agent.player` got the figure's yaw while the keys follow the camera: give it the camera's |
| `playwright-core, which drives the browser, is not installed` | `npm ci`, in the checkout. Only what opens a browser needs it |
| the browser picture finds no Chromium | `npx playwright-core install chromium`, in the checkout |
| a build stops with `superseded by a newer owner` | another build runs in the same checkout. Wait for it, or give each a store of its own: `BONES_STORE=NAME` before the command |
| `test` says "does not compile" and names a game that no longer exists | the compiler's memory is stale: `tools/bones check`, then test again |
| `check` names another game that does not load | `tools/bones check NAME` leaves it out and checks yours alone; builds and tests wait until it is mended or moved out of `games/` |

## More tools

| Command | For |
| --- | --- |
| `tools/dev.sh NAME` | plays in a window and swaps in every edit while it runs, keeping the state |
| `tools/play.sh NAME record FILE`, then `check FILE [web]` | a run that must give the same result every time; for games that use `logic.Recorder` |
| `tools/net-two.sh NAME "120 20 5"` | two players on this machine with 120 ms delay, 20 ms jitter, 5 % loss |
| `tools/assets.sh` | checks, converts and packs models, pictures and sounds; without a verb it lists them |
| `tools/pack.sh NAME "Title"` | a release: a macOS app or Linux archive, and a zip for any static web host; with `windows` behind the title, a zip for Windows (`docs/WINDOWS.md`) |

### What `tools/dev.sh` keeps

The state survives every edit of code. When you change a type inside `Game`, the game starts over, and after a crash it starts over with your next edit; both are
said in one line. `par.chunks` runs on one thread there. To keep the state over changed types and crashes too, and to use threads, give the game a small second package, `NAME_dev`: `engine/hotload/README.md` has both of its files.
