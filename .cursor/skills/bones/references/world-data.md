# Training data from a game

`tools/bones record GAME` plays a game many times without a window and keeps pictures, the input between them and exact labels, in tar files that PyTorch loaders read. `docs/WORLD_DATA.md` describes every field; the walk from nothing
to a batch is `docs/uses/worlds-to-learn-from.md`.

**It needs a graphics card**, also with `--layers none`. Without one, only reading works: `build/record_check --sample data/sample` makes a small exact set to write a loader against.

## Ask the user first
What is learned decides the settings, and a long recording made with the wrong ones is lost time:
- What does the model see, and how large? `--size 256x256 --fps 20` is what you get without asking.
- Which labels? `rgb` alone is a third of the size of all. Labels can be made later from the same episodes (`--again`), other actions cannot.
- What must it not have seen? `--variants N --hold-out 20%` keeps whole worlds apart for testing.

## The order
```sh
tools/bones new sheep_run --kind third                                          # or a game that exists
tools/bones record sheep_run --episodes 4 --length 10 --layers rgb,depth,ids,classes,normals,flow \
    --variants 4 --hold-out 25% --players goals=1,explore=1 --out data/try       # a minute or two
tools/bones record --check data/try                                             # must find no fault
build/record_check --sheet data/try build/sheet.png 6 3                         # open it
python3 docs/world_data.py data/try                                             # reads it back, checks depth against motion
```
Only then `--hours N --jobs M`. The same command goes on where a stopped one ended. Tell the user the time and the space it prints before it starts.

**Look at the sheet as at any picture.** Is the player stuck at a wall in most rows? Do the variants look different? Is it too dark to learn from? A line `thin:` names what the set lacks.

## Making a game a good source
- **Variants**: each frame, `if g.agent.variant() is .Some(v) { g.build(v) }`. It comes once, when an episode begins; make the world from that number alone: another land, sky, season, houses, hero.
  Tell what changed with `g.agent.varied("season", "dry")`. Without this a `kit` game varies only sun, clouds, haze and fog, and any other game shows one world. The starter `third` does it.
- **Only the world in the picture**: `if !g.agent.recording() { g.hud() }`. And nothing may steer in the player's name, or the actions are not what moved the picture.
- **Goals and markers** (`agent.goal`, `agent.marker`) give the player `goals` somewhere to go. `explore` needs none.
- **Rewards and ends**: `agent.reward("coin", 1.0)`, `agent.done("fell into the lake")`.
- Rules in fixed ticks without clocks. The recorder plays a part twice and refuses a game that comes out different.
- An action stands at the picture it follows: picture t, action t, picture t+1.

## Limits to say aloud
Pictures may differ in the last bits on another graphics card; the play does not. Glass, smoke and mirrors have no depth of their own (`marks` tells where). It is a game's world, not nature's.
Speed depends on the game and the machine: measure a minute, then promise. For training read PNG with Pillow or the like: `world_data.picture` needs no library and is far too slow for it.
