# Mods: grafts and organs

Ask who will add the change.
- **A player, to a finished game**: a **graft**. One file, does only what the game offers. Grafts run in a closed box that nobody independent has checked yet. Switch on only grafts from authors you trust. `docs/GRAFTS.md`.
- **A maker, to a game they build**: an **organ**. Source code, built in, may do everything. `docs/ORGANS.md`.
- **You, to your user's own game, once**: neither. Change the game.

## A graft
```sh
tools/bones graft new my_first start_top       # grafts/my_first; the second name is a game that takes grafts
tools/bones graft build my_first               # build/grafts/my_first.graft
tools/bones graft test my_first                # 20 s of the game without a window, and a picture: open it (no graphics card: BONES_DRAW=0 before it, no picture)
tools/bones graft play my_first                # a window; each later build arrives in the open game
tools/bones graft pack my_first build/my_first-1.0.graft      # the file for players
```
1. **Read `games/GAME_api/api.blood` first.** `Event` is all a graft hears, `World` all it may ask for. When the wish of your user is not in it, say so: no graft can do it, only the game's author, with a new line there.
2. Rules go into `on(mut m: Mine, e: Event)`. What it remembers lives in the struct, with `@derive(nerve.Data)`, so that saves carry it. Chance comes from `nerve.Me.random()`.
3. Models, sounds and pictures lie in its `assets/`. A file with the name of one of the game's replaces it: that alone makes a new look, without code. New armour and weapons (`gear.txt.add`) only in a game that has equipment itself.
4. A graft that breaks, or takes more than 3 million instructions a tick, is let go of, and the log says in which function. It is about 25 times slower than the game's code: a few hundred things, no physics.

## A game that takes grafts
Copy `games/start_top/grafts.blood` and `games/start_top_api`. In this order:
1. `games/NAME_api/api.blood`: `enum Event` and `service World`. Its comments are the manual of everybody who writes a graft.
2. When a round begins, `shelf.round`; each tick `grafts.tick()`, `post` the events, answer every ask or `refuse` it with a reason.
3. The page Mods (`kit.Page`, with `hint: graft.TRUST`, which says whom to trust), and `NAME_api/new.txt`, what a new graft starts from.
4. Write one graft of your own that uses every ask, and one that asks for nonsense: a place that is not a number, a thousand creatures, somebody who is gone.

Offer little at first: adding is easy, taking away breaks grafts. In a room of `net` everybody needs the same grafts: `RoomDesc.extras`.

## An organ
```sh
tools/bones organ list
tools/bones organ add weather my_lake                         # comes with the engine; shows what it brings, changes nothing
tools/bones organ add weather my_lake --yes                   # does it
tools/bones organ add github:owner/tide@v0.1.0 my_lake        # from somebody else, the same way
tools/bones organ undo
tools/bones organ new glow                                    # organs/glow, with tests and a demo
tools/blood test organs/glow
tools/bones organ demo glow                                   # games/glow_demo
```
A game made with `--kind third` is ready for organs; others on `kit` need five lines, `docs/ORGANS.md`, "A game that takes organs".
**An organ from somebody else is code that your user will build and run.** Show them what `add` prints, read the source, above all functions that need `rhi.Host` or `plat.Plat`, and leave `--yes` and `--allow` to their decision.
