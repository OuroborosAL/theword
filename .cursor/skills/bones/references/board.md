# Game of moves · Cold store

Push every crate onto a green plate; every move can be taken back.

```sh
node skills/bones/game.mjs board cold_store
tools/bones check cold_store
tools/bones test cold_store
tools/bones screenshot cold_store --play "press right"
tools/bones playtest cold_store --web
```

The first command makes the whole game. Or take `tools/bones new cold_store --kind board --empty` and apply these ten changes in order. In `games/cold_store/cold_store.blood`, → replaces text and ↓ adds the next line. A written `\n` starts another line.

## What the playtester is told
It cannot guess a solution. `Game.tell` says at the start of a round what to press for every level:
- `g.k.agent.goal("level 1", solved)`: what must be reached, said every tick.
- `g.k.agent.note("level 1 by", "wait 2s, press again, press right")`: how. The goal's name and `by`, then input as for `--play`, with the names of `k.bind` for keys. First lay the field out anew. The tester's seed is always 1.
- What is clicked needs a key too, such as a cursor moved by the arrows.

## Another game of moves
Keep `Field`, `Field.play`, `Field.end`, `past` and `ask`. In place of `yard` put:
| Game | In `Field` | A move |
| --- | --- | --- |
| cards | `deck: rule.Deck<u8>`, `luck: logic.Rng` | `Play(u64)`, the card in the hand |
| chess, checkers, tic-tac-toe | `men: Vec<u8>`, `turns: rule.Turns` | from cell, to cell; the other side answers at the end of `Field.play` |
| match three, 2048 | `cells: Vec<u8>`, `luck: logic.Rng` | swap two; all that falls and fills after it is the same move |

`tools/bones guide mechanic NAME` prints a rule with its example: `deck`, `turns`, `offer`, `push`, `rewind`.

## The ten changes
- **Hero** `0x2f7fd6` → `0xd6503a`.
- **Place** `#.@x._#` → `#@x~~_#`: a crate slides on ice. `way: "rr"` → `way: "r"`: each level says how it is solved.
- **Light** `mouse_look: false,` → `sun: 24.0, mouse_look: false,`.
- **Camera** `pitch -64 wide 9` → `pitch -54 wide 10`.
- **Goal** `mine * 4 <= least * 5` → `mine <= least + 10`: two stars.
- **Foes** `if f.yard.held() { return .Won }` ↓ `if f.moves >= 60 { return .Stuck }`: moves run out.
- **Words** `Push every crate onto a plate` → `Put the cold store in order`. `The red crate can never move again: take a move back` → `No way on from here: take a move back`
- **End** `"All solved"` → `"The store is in order"`.
- **Sound** `("fit", "soft bright bell")` → `("fit", "small brass bell")`.
- **Keys** `app.KEY_Z` → `app.KEY_Q`.
