# Tile map · Fireflies

Walk with WASD and collect six lights. Hold Space for a burst of speed. Avoid the red fireball. Each blow costs three seconds.

```sh
node skills/bones/game.mjs tiles fireflies
tools/bones check fireflies
tools/bones test fireflies
tools/bones screenshot fireflies --play "hold D 0.4s"
tools/bones playtest fireflies --web
```

The first command makes the whole game. Or take `tools/bones new fireflies --kind tiles --empty` and apply these ten changes in order. In `games/fireflies/fireflies.blood`, → replaces text and ↓ adds the next line. A written `\n` starts another line.

The map is text. Keep every row the same length. Movement is in cells with Y down. Drawing uses pixels, so multiply by CELL.

- **Hero** `0xd9542f` → `0x29a4ca` changes the shirt.
- **Place** `#..##.......####.......#` → `#..##..###..####.......#`
- **Light** `sprite.Sky {}` → `sprite.Sky { open: ui.rgb(0xffdfbd) }`.
- **Camera** `min_w: 288.0, min_h: 162.0` → `min_w: 256.0, min_h: 144.0`.
- **Goal** `#......*...............#` → `#......*.......*.......#`
- **Foes** `let at = g.at` ↓ `if g.k.ticks % 20 == 0 && at.distance(guard(g.k.ticks)) < 0.65 {\n    g.round.left = (g.round.left - 3.0).max(0.0)\n    g.k.hear("caught")\n}`. `const CELL: f32 = 16.0` ↓ `fn guard(t: u64) -> math.Vec2 { math.Vec2.new(11.0 + 3.0 * (t.to_f32() / 45.0).sin(), 6.5) }`
  In Blood `g.batch.tiles(g.map, 0, false)` ↓ `let p = guard(g.k.ticks).scale(CELL)\ng.batch.blob(p.x, p.y, 10.0, ui.rgb(0xff2020), 2, 1.5)`.
- **Words** `Bring all points home before the shade gets you` → `Bring six lights home and dodge red`. `"${g.round.home} / ${g.round.need} home"` → `"Lights  ${g.round.home} / ${g.round.need}"`
- **End** `"All home", "Five in one load count 25, one by one 5."` → `"All six", "Six in one load count 36."`
- **Sound** `("point", "coin")` → `("point", "soft bright bell")`.
- **Keys** `k.ready()` → `k.bind("dash", "Dash", app.KEY_SPACE, kit.PAD_A)\nk.ready()`. `let m = g.k.move_stick()` → `let m = g.k.move_stick().scale(if g.k.actions.held("dash") { 1.5 } else { 1.0 })`
