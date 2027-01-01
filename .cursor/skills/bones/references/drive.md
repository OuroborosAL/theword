# Driving the pieces

One whole game that uses what games most often look up. Copy from it.
`tools/bones new my_moor --kind third --empty` makes the files around it; this replaces `my_moor.blood` (delete `my_moor_tests.blood`).

```blood
/// Moor: touch five stones in a wide land.
namespace my_moor

/// The land, in the words of `tools/bones terrain guide`. `tools/bones check` reads it and names a wrong word.
const LAND: str = """
    terrain size=1024 samples=512 seed=4 rain=0.8
    noise kind=smooth height=30 scale=300
    flatten x=0 z=0 radius=30 blend=60 height=6
    ground kind=grass
    ground kind=rock slope=38..91~7
    tint kind=grass r=0.11 g=0.15 b=0.045
    """
/// A named function can be a value and lie in a field or a table; a closure cannot: it stands only in the call that takes it.
struct Kind { name: str, rises: fn(f32) -> f32 }
fn slowly(t: f32) -> f32 { 0.6 + 0.2 * (t * 1.5).sin() }
fn quickly(t: f32) -> f32 { 0.6 + 0.3 * (t * 5.0).sin().abs() }
fn kinds() -> [Kind; 2] { [Kind { name: "a calm stone", rises: slowly }, Kind { name: "a lively stone", rises: quickly }] }
fn rise(kind: u64, t: f32) -> f32 {
    let f = kinds()[kind].rises                             // `kinds()[kind].rises(t)` would look for a method
    f(t)
}

struct Stone { at: math.Vec3, kind: u64, taken: bool = false }
pub struct Game { pub k: kit.Kit, land: kit.Country, world: phys.World, hero: kit.Hero, stones: Vec<Stone> = [], ball: u32, green: f32 = 1.0, dice: logic.Rng }

pub fn init() -> Game needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    let k = kit.Kit.open(kit.KitDesc {
        title: "Moor", tagline: "Touch all five stones", camera: "orbit distance 6 height 1.6 pitch -12"
        more: ["How to play"]                               // a page of your own on the title: `k.picked`, `k.aside`
        sun: 24.0, bearing: 250.0, weather: sky.Weather.FAIR    // the sky lights everything. `sky: false` leaves it out: then `k.env` is yours
    })
    k.bind("jump", "Jump", app.KEY_SPACE, kit.PAD_A)        // walking, looking, touch, pause and settings are there
    k.bind("run", "Run", app.KEY_LSHIFT, kit.PAD_X)
    k.ready()                                               // once, after the last `bind`
    k.sound("touch", "soft bright bell")
    let map = kit.land_from(LAND)
    let world = phys.World.new()                            // a `kit.Level` brings its own: `level.world`
    let _ = world.add(phys.BodyDesc { shape: world.heights(map.heights), kind: .Static })
    let land = kit.Country.new(mut k, map, kit.CountryDesc { grass: 180.0 })
    let hero = kit.Hero.new(mut k, mut world, anim.HumanDesc {}, math.Vec3.new(0.0, land.height(0.0, 0.0), 0.0), 0.0)
    let ball = k.batch.add_mesh(geo.sphere(0.5, 32), geo.Material { albedo: math.Vec3.new(0.8, 0.5, 0.2), rough: 0.4 })
    // Another number at every start, always 1 for tools and tests: two playtests are the same game. `SEED=7 tools/bones run my_moor`, `?SEED=7` in a browser.
    let dice = logic.Rng.new(k.seed, "stones")
    Game { k, land, world, hero, ball, dice }
}

/// A round begins: put everything back.
fn Game.restart(mut g: Game) {
    g.hero.place(mut g.world, math.Vec3.new(0.0, g.land.height(0.0, 0.0), 0.0), 0.0)
    g.stones = []
    for i in 0..5u64 {
        let (turn, far) = (g.dice.range(0.0, 6.28), g.dice.range(8.0, 24.0))
        let (x, z) = (turn.cos() * far, turn.sin() * far)
        g.stones.push(Stone { at: math.Vec3.new(x, g.land.height(x, z), z), kind: i % 2 })
    }
    g.k.app.log("round: ${g.stones.len()} stones, seed ${g.k.seed}")
}

/// The rules: 60 times a second, never in a menu. No clock and no picture here.
fn Game.step(mut g: Game) needs { std.tasks.Tasks } {
    if g.k.ticks == 1 { g.restart() }
    g.hero.step(mut g.world, g.k.move_world(), g.k.actions.held("run"), g.k.actions.pressed("jump"), true)
    g.world.step()                                          // the hero first, then the world; `level.step(mut k, feet)` does it for a level
    if g.k.actions.pressed("jump") { g.k.app.log("jump at tick ${g.k.ticks}") }
    let feet = g.hero.body.pos
    for i in 0..g.stones.len() {
        if g.stones[i].taken || g.stones[i].at.distance(feet) > 1.2 { continue }
        g.stones[i].taken = true
        g.k.hear_at("touch", g.stones[i].at)
        g.k.app.log("touched ${kinds()[g.stones[i].kind].name} at tick ${g.k.ticks}")
    }
    if g.left() == 0 { g.k.ended("All five", "The moor is quiet again.", true, [ui.Score { label: "Time", value: "${g.k.ticks / 60} s" }]) }
}
fn Game.left(g: Game) -> u64 { [s.kind for s in g.stones if !s.taken].len() }

/// Light, camera and colour, to be turned while the game runs: `tools/bones set sun 8`. The values you like then go into `open` above.
fn Game.tune(mut g: Game) {
    g.k.agent.tune("sun", mut g.k.desc.sun, -20.0, 90.0)                        // below 0 is night
    g.k.agent.tune("bearing", mut g.k.desc.bearing, 0.0, 360.0)
    g.k.agent.tune("fog", mut g.k.desc.weather.fog, 0.0, 0.1)
    g.k.agent.tune("warmth", mut g.k.frame.post.temperature, -1.0, 1.0)         // `tools/bones api gfx.Post`: contrast, saturation, bloom …
    g.k.agent.tune("distance", mut g.k.rig.desc.distance, 2.0, 12.0)
    g.k.agent.tune("green", mut g.green, 0.0, 2.0)
}

/// The page behind "How to play". The kit shows no menu while `aside` is true.
fn Game.page(mut g: Game) {
    g.k.ui.dialog("how", ui.Area { w: .Px(420.0), gap: 12.0 })
    g.k.ui.heading("How to play")
    g.k.ui.text("Walk to the stones and touch them. ${g.k.keys("jump")} jumps.")
    if g.k.ui.button("Back") { g.k.aside = false }
    g.k.ui.close()
}

/// One picture. This order holds for every game with `kit`.
pub fn frame(mut g: Game) needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    if !g.k.begin() { return }                              // 1. input, menus. With a level: `if level.follow(mut k) { restart }` next
    if g.k.picked == .Some(0) { g.k.aside = true }
    g.tune()
    if g.k.aside { g.page() }                               // over a round: `k.lay_aside(true)`, and `false` to go on
    while g.k.tick() { g.step() }                           // 2. the rules
    g.land.tick(g.k.ticks.to_f64() / 60.0)                  //    its sea
    g.k.follow_over(g.hero.subject(g.k.alpha()), g.land.map.heights)    // 3. the camera. With a level: `hero.film(mut k, level.world)`
    g.k.agent.player(g.hero.body.pos, g.hero.yaw)           //    for tools: where the player is, what they must reach, and where it lies
    for i in 0..g.stones.len() {
        g.k.agent.goal("stone ${i + 1}", g.stones[i].taken)
        if !g.stones[i].taken { g.k.agent.marker("stone ${i + 1}", g.stones[i].at) }
    }
    if !g.k.drawing() { return }                            // 4. a tool may want the rules only
    g.hero.draw(mut g.k)                                    // 5. everything into `k.batch`, `k.light`, `k.burst`
    let t = g.k.app.time.to_f32()
    for s in g.stones { if !s.taken { g.k.batch.push_tinted(g.ball, math.Mat4.from_translation(s.at.add(math.Vec3.new(0.0, rise(s.kind, t), 0.0))), math.Vec4.new(1.0, g.green, 1.0, 1.0)) } }
    if g.k.playing() { g.k.caption("${g.left()} left") }    //    and words; lists: `tools/bones api ui`
    g.land.show(mut g.k, [])                                // 6. ends the picture. Without a `Country`: `g.k.show()`
}
```

## Instead of a page of your own
The game above has what people write such a page for.

**Turn light, camera and colours while it runs**, and look, without building again.
```sh
tools/bones run my_moor
tools/bones play "wait 1s"                             # it stands still between two commands
tools/bones set sun 6
tools/bones set warmth 0.4
tools/bones look --out build/low_sun.png
tools/bones stop my_moor
```
The same for a player, on a page of the game: `let _ = g.k.ui.slider("Sun", mut g.k.desc.sun, -20.0, 90.0, 1.0)`.

**Test the page you deliver, with real keys.** After `tools/build-web.sh my_moor` write this to `build/keys.mjs` and run `node build/keys.mjs`:
```js
import { visit } from '../tools/browser.mjs'
const v = await visit('build/web/my_moor')
await v.page.keyboard.press('Enter')
console.log(await v.said(/round: 5 stones/))                // waits for that line of the console
await v.page.keyboard.press('Space')
console.log(await v.said(/jump at tick/))
await v.page.keyboard.down('KeyW'); await v.page.waitForTimeout(1000); await v.page.keyboard.up('KeyW')
await v.page.screenshot({ path: 'build/keys.png' })
await v.close()    // fails when the page or the graphics card reported an error
```

## What is asked most
- **Keys** are `app.KEY_P`, `app.KEY_7`, `app.KEY_F1`, `app.KEY_LSHIFT`, `app.KEY_UP` and so on: [the table](../../../engine/input/README.md).
- **The console.** `app.log(line)`, or `g.k.app.log(line)` where there is no `needs { plat.Plat }`, writes to the terminal, and in a browser to the page's console. For a state that a tester reads, one line in ten pictures is plenty. `app.mistake(line)` says that something in the game is wrong: `check`, `playtest` and `screenshot` report it.
- **Chance.** Only `logic.Rng.new(k.seed, "a name for this use")`, never the clock.
- **Quality** climbs by itself while the picture is calm. `k.settings.quality = 1` after `ready` holds a step (0 low to 3 ultra), `k.quality.pick([20.0, 40.0, 60.0, 80.0])` is a number for each step.
- **Storing a function**: as in `Kind` above, in a table that a function gives, not in `Game`, which tools save. An `enum` with a `match` can be saved.
- **A page over a round**: `k.lay_aside(true)`, draw it while `k.aside`, `k.lay_aside(false)`. For the pause menu `KitDesc.more_paused` and `k.picked_paused`.
- **The sky changes**: `k.air_now` is the weather and sun of one picture.
- **A late moment at once**: a setting of your own, asked where the round begins, `if app.env("START") == .Some("boss") { g.to_boss() }` (`needs { plat.Plat }`). Then `tools/bones screenshot my_moor --env START=boss`, for `playtest` too; in a browser `?START=boss`.
- **A moment that no time names**: `tools/bones screenshot my_moor --until lost` plays on undrawn until a round is lost and films its closing screen. Also `won`, `"lives < 3"`, `"score changes"`, `"goal door"`, `"time >= 90"`; input of `--play` goes first.
- **A goal that needs more than walking there**: the tester turns to the marker and tries each key, held up to 4 s too. What it cannot guess say beside the goal, by its name and `by`: `g.k.agent.note("safe by", "press 1, press 4, hold use 3s")`, input as for `--play`.
- **Title and closing screen**: a tool starts in the round and goes on with the next. `tools/bones screenshot my_moor --menus --play "press Enter, …"` has both, with their buttons.
- **Anything else**: `tools/bones api kit`, `tools/bones api --find "shake the camera"`.
