# Top view · Watch patrol

Collect five lights with WASD. Jump with F or go around the red patrol. Each blow costs three seconds.

```sh
node skills/bones/game.mjs top watch_patrol
tools/bones check watch_patrol
tools/bones test watch_patrol
tools/bones screenshot watch_patrol --play "hold D 0.5s"
tools/bones playtest watch_patrol --web
```

The first command makes the whole game. Or take `tools/bones new watch_patrol --kind top --empty` and apply these ten changes in order. In `games/watch_patrol/watch_patrol.blood`, → replaces text and ↓ adds the next line. Scene means `assets/world.scene`. A written `\n` starts another line.

`move_world()` turns input to match the view. Keep `mouse_look: false`. Use X and Z for the map, Y for height. Adding `wide` removes perspective. `g.k.reveal(g.hero.at(g.k.alpha()), 3.0)` right after `film` opens roofs and walls round the hero; `look.behind = .Outline` shows figures behind everything else.

- **Hero** `anim.HumanDesc {}` → `anim.HumanDesc { head: 1.35, hair: math.Vec3.new(1.0, 0.35, 0.08), shirt: math.Vec3.new(0.02, 0.55, 0.96) }`
- **Place** Scene `color=#c9835a` → `color=#73849a`
- **Light** Scene `sky look=fair` → `sky look=spring`.
- **Camera** `top distance 14.5 pitch -54 fov 40 lead 0.25` → `top distance 15 pitch -58 wide 13`
- **Goal** Scene `entity point_1 of=point at=0,0,0` → `entity point_1 of=point at=2,0,0`.
- **Foes** Scene `end of scene` ↓ `entity guard at=-3,0,3 tags=foe,ghost\n  mesh sphere size=1,1,1 color=#ef3028 glow=2\n  script lift to=6,0,0 period=5`.
  In Blood `g.level.step(mut g.k, feet)` ↓ `for p in g.level.tagged("foe") { if g.k.ticks % 20 == 0 && feet.distance(p) < 0.95 {\n        g.round.left = (g.round.left - 3.0).max(0.0)\n        let _ = g.k.hit("light", kit.Hit { pos: feet })\n    } }`.
- **Words** `Bring all points home before the shade gets you` → `Avoid the patrol and bring the lights home`. `"${g.round.home} / ${g.round.need} home"` → `"Lights  ${g.round.home} / ${g.round.need}"`
- **End** `"All home", "Five in one load count 25, one by one 5."` → `"Out of sight", "Now all five in one load."`
- **Sound** `k.sound("step", "soft footstep on grass")` → `k.sound("step", "soft footstep on gravel")`. Blows and finds sound by themselves: `g.k.hit(..)`.
- **Keys** `app.KEY_SPACE` → `app.KEY_F` for jump. Bind before `k.ready()`.

Change the radius in the foe rule to adjust difficulty.
