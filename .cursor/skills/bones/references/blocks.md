# Blocks · Dig site

Find the lanterns with WASD and mouse look. Dig with Q or left click, build with E or right click, jump with F. Avoid the brick sentry. Time runs nine times faster on contact.

```sh
node skills/bones/game.mjs blocks dig_site
tools/bones check dig_site
tools/bones test dig_site
tools/bones screenshot dig_site --play "hold W 0.4s"
tools/bones playtest dig_site --web
```

The first command makes the whole game. Or take `tools/bones new dig_site --kind blocks --empty` and apply these ten changes in order. In `games/dig_site/dig_site.blood`, → replaces text and ↓ adds the next line. A written `\n` starts another line.

The recipe in LAND makes the ground. THINGS adds shapes relative to the start. X goes right, Y up, negative Z forward. A restart returns the hero and the lanterns but keeps the digging.

- **Hero** `jump_height = 1.25` → `jump_height = 1.6`
- **Place** `box planks at=4,-3,-12 size=4,4,4` → `box planks at=4,-3,-12 size=6,5,3`. Rest lamps on solid ground, even in tall grass. `g.vox.map.get(x, y - 1, z) == 0` → `!g.vox.map.firm(x, y - 1, z)`
- **Light** `camera: "first"` → `camera: "first", sun: 16.0` for low afternoon sun.
- **Camera** `camera: "first"` → `camera: "first fov 66"`. A wider view takes in more blocks.
- **Goal** `(-9, -4)` → `(-8, -3)`. Dug lamps count too. `points: Vec<[i32; 3]> = []` ↓ `taken: [bool; 5] = [false; 5]`. `g.points = []` ↓ `g.taken = [false; 5]`. `if !gone && at.distance` → `if !g.taken[i] && (gone || at.distance`. `< 1.6 {` → `< 1.6) {`. `found += 1` ↓ `g.taken[i] = true`. `, gone)` → `, g.taken[i])`.
- **Foes** `box brick at=-6,-3,-9 size=3,5,3` ↓ `box brick at=2,-2,-4 size=1,4,1`. `let feet = g.hero.body.pos` ↓ `if feet.distance(g.home.add(math.Vec3.new(2.0, 0.0, -4.0))) < 1.6 { g.round.left = (g.round.left - 8.0 * kit.TICK).max(0.0) }`
- **Words** `Gather all points before the time is up` → `Find the lanterns and avoid brick`. `"${g.round.points} / ${g.round.need}"` → `"Lights  ${g.round.points} / ${g.round.need}"`
- **End** `g.k.over("You found them all", if g.round.left > 45.0 { 3 } else { 2 }, rows)` → `g.k.ended("Lamps lit", "All lights collected", true, rows)`
- **Sound** `k.sound("point", "coin")` → `k.sound("point", "high bell")`. The pickup already plays it.
- **Keys** `app.KEY_SPACE` → `app.KEY_F` for jump. Bind before `k.ready()`.

Use `tools/bones api kit.Voxels.strike` for digging or `tools/bones guide voxel` for terrain. The package `blocks` is another thing: compressed textures.
