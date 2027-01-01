# A frame, and how packages combine

A game is a struct, `init`, a fixed `tick`, and a `frame` that draws. **All rules live in `tick`; `frame` only shows.** That is what makes a game
replayable, testable by the playtester, and the same natively and in a browser.

## The order

```
app.begin                         input and time; returns false when there is nothing to do
agent.begin                       lets tools pause, step, film
tick × n                          60 a second, n from ticks.due(app): characters, world.step, rules, fx.tick
report                            agent.player, goal, marker, control…; ease the camera, agent.view(cam); then: if !agent.drawing() { return app.end() }
sky.prepare                       gives the Environment
fx.lights(mut lights)             lights of the effects join yours
Frame.begin(w, h, time, camera, environment, lights)
batch.clear, push…, batch.between, batch.upload
X.upload or X.sync                every visual package, after Frame.begin
X.compute(frame, mut c)           foliage, grass, gi, vfx, fluid, vgeo: before any pass
for k in frame.shadows()          begin_shadow(mut c, k); X.cast…; c.end()
sky.compute                       after the shadows: fog reads them
begin_opaque                      batch.draw, X.draw…, sky.draw last; c.end()
begin_late                        water first (it writes depth), sky.draw_late, batch.draw_late, fx.draw_late; c.end()
Frame.finish                      bloom, exposure, depth of field, to the screen
ui.finish, painter.draw           over the finished picture
c.submit, app.end
```

- `frame.shadows()` lists the views to draw this frame: sun cascades, some only now and then, and lamps. A package whose `cast` takes a cascade number, such as `foliage` or `vgeo`, needs `0..gfx.CASCADES` instead.
- `sky.draw_late` draws only the clouds between the eye and the scene; a game that stays under them can leave it out. With a sea, water goes first. That is tried from the ground, not yet from above the clouds.
- Create GPU objects in `init`, never per frame.
- **Even motion:** `app.Ticks` gives every picture of a 60 Hz screen exactly one tick. On others (59.94, 75, 120, 144 Hz) pictures lie between ticks: `ticks.mix(was, now)` gives the place
  of the camera and of what it follows, `batch.between`, `cloth.Drape.between` and `fx.look_back` move the rest. Push models where the newest tick put them, and those that move by the clock at
  `ticks.time(app)`. A loop of your own over `app.dt` gives pictures of 0, 1 and 2 ticks, which people see as jitter. Headless runs always see the newest tick.

## Joining systems without coupling them

Packages do not know each other. Pass plain values:

| From | To |
| --- | --- |
| `geo.Heights` | ground of `terrain`, `foliage`, `town`, `water`, `nav`, `vfx.set_ground`, `phys.World.heights` |
| <code>&#124;x, z&#124; -> f32</code> | feet of `anim`, a `scene` that drops things on the ground |
| `geo.Hit` from a cast | wheels of `vehicle`, cameras of `seq`, bullets |
| `geo.Model` | made by `model`, `town`, `gltf`, `anim`, `scene`; drawn by `Batch.add`, `vgeo.build`; collided with by `phys` and `nav` |
| `phys.World.transform(id)` | `Batch.push(model, matrix)` |

## A whole small game

Three beacons on the hills at dusk; walk to each to light it, kick crates on the way. It uses `phys cast foliage sky model vfx mixer ui agent` together, natively and in the browser.
`games/beacons/package.blood`:

```blood
/// `beacons`: walk the hills and light three beacons.
Package {
    name: "beacons"
    entry: "beacons.main"
    caps: [.Scheduler]
    deps: [Dep { name: "agent" }, Dep { name: "app" }, Dep { name: "input" }, Dep { name: "cast", caps: [.Scheduler] }, Dep { name: "figure", caps: [.Scheduler] }, Dep { name: "anim", caps: [.Scheduler] }, Dep { name: "foliage", caps: [.Scheduler] }, Dep { name: "gfx" }, Dep { name: "geo" }, Dep { name: "model", caps: [.Scheduler] }, Dep { name: "phys", caps: [.Scheduler] }, Dep { name: "sky" }, Dep { name: "vfx" }, Dep { name: "mixer" }, Dep { name: "ui" }, Dep { name: "par", caps: [.Scheduler] }, Dep { name: "plat", allow_ffi: true }, Dep { name: "rhi", allow_ffi: true }, Dep { name: "math", source: .Blood }]
    ffi: Ffi { symbols: ["bones_start", "bones_frame"] }
}
```

`games/beacons/beacons.blood`:

```blood
/// Three beacons on the hills at dusk. Walk to each to light it.
namespace beacons

const STEP: f32 = 0.016666668
const WALK: f32 = 5.0
@derive(Copy) struct Beacon { at: math.Vec3, lit: bool = false }

pub struct Game {
    app: app.App
    agent: agent.Agent
    frame: gfx.Frame
    batch: gfx.Batch
    sky: sky.Sky
    fx: vfx.Vfx
    mix: mixer.Mixer
    ui: ui.Ui
    paint: ui.Painter
    pad: ui.Pad
    // Rules: only `tick` changes these.
    land: geo.Heights
    world: phys.World
    hero: phys.Character
    /// The person seen where `hero` is; more could walk beside.
    people: Vec<cast.Actor>
    crates: Vec<u32>
    beacons: Vec<Beacon>
    jump: bool = false
    ticks: app.Ticks = app.Ticks {}
    was: math.Vec3 = math.Vec3.ZERO
    // Things to show.
    turf: foliage.Turf
    grass: foliage.Grass
    m_crate: u32
    m_post: u32
    fire: vfx.Known
    whoosh: mixer.Sound
}

fn v3(x: f32, y: f32, z: f32) -> math.Vec3 { math.Vec3.new(x, y, z) }

const BRAZIER: str = """
    model brazier
    foot: cylinder 0.42 0.16 at=(0,0.08,0) round=0.03 mat=stone
    stem: cylinder 0.16 0.8 at=(0,0.55,0) mat=stone
    bowl: lathe [(0,0.9),(0.3,0.95),(0.46,1.2),(0.4,1.2),(0.26,1.02),(0,1)] mat=iron
    """
const CRATE: str = """
    model crate
    repeat i 5
      board: box (0.72,0.13,0.72) at=(0,(i-2)*0.145,0) mat=oak bevel=0.015 tint=rand(0.8,1.2)
    ring i 4 r=0.36 start=45
      post: box (0.1,0.8,0.1) at=(0.13,0,0) mat=walnut bevel=0.015
    """
/// Recipes are text. One that does not compile says why, and a box stands in for it.
fn made(mut b: gfx.Batch, recipe: str) -> u32 needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    try { b.add(model.build_text(recipe, "")?.finish(model.Bake {})) } catch { model.Bad { text } => {
        app.log(text)
        b.add_mesh(geo.box(math.Vec3.splat(0.8)), geo.Material {})
    } }
}

pub fn init() -> Game needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    let a = app.App.open("Beacons", 1280, 720)
    let f = gfx.Frame.new()
    let s = sky.Sky.new(mut f, sky.SkyDesc { sun_light: v3(9.0, 7.0, 4.8) })
    let b = gfx.Batch.new(f)
    let land = geo.Heights.from_fn(129, 1.0) { x, z => (x * 0.13).sin() * (z * 0.11).cos() * 1.6 + (x * 0.05 + 1.0).sin() * 2.0 + (z * 0.04).sin() * 3.0 }
    let w = phys.World.new()
    let _ = w.add(phys.BodyDesc { shape: w.heights(land), kind: .Static })
    let box = w.box(math.Vec3.splat(0.8))
    let crates = [w.add(phys.BodyDesc { shape: box, pos: v3(1.0 + i.to_f32() * 0.1, land.height(1.0, -4.0) + 0.6 + i.to_f32() * 0.9, -4.0), density: 60.0 }) for i in 0..4u32]
    let hero = w.character(phys.CharacterDesc { pos: v3(0.0, land.height(0.0, 6.0), 6.0) })
    let fx = vfx.Vfx.new(f, vfx.VfxDesc {})
    fx.set_ground(land)
    let mix = mixer.Mixer.new()
    let people: Vec<cast.Actor> = try { [cast.Actor.new(mut b, cast.make("ranger", cast.Options {})?)] } catch { cast.Bad { why } => {
        app.log(why)
        []
    } }
    // How much grass, litter, moss and flowers grow at x, z.
    let turf = foliage.Turf.new(f, land, foliage.TurfDesc {}) { _x, _z => (1.0, 0.0, 0.0, 0.5) }
    Game {
        agent: agent.Agent.open(), frame: f, sky: s, ui: ui.Ui.new(), paint: ui.Painter.new(), pad: ui.Pad.new()
        beacons: [Beacon { at: v3(x, land.height(x, z), z) } for (x, z) in [(-9.0f32, -6.0f32), (8.0, -12.0), (0.0, -22.0)]]
        grass: foliage.Grass.new(f, turf, foliage.GrassDesc {}), turf, people
        m_crate: made(mut b, CRATE), m_post: made(mut b, BRAZIER)
        fire: fx.define(vfx.Effect.describe("fire with sparks").effect)
        whoosh: mix.add_recipe(mixer.Sfx.describe("soft whoosh"))
        app: a, batch: b, fx, mix, land, world: w, hero, crates
    }
}

/// Physics says where; the body turns that way and finds its steps.
fn follow(mut people: [cast.Actor], at: math.Vec3, go: math.Vec3, land: geo.Heights) {
    let up = at.y - land.height(at.x, at.z)
    for a in mut people {
        let turn = if go.length() > 0.1 { std.f32.atan2(-go.x, -go.z) - a.walker.yaw } else { 0.0 }
        a.walker.yaw += std.f32.atan2(turn.sin(), turn.cos()) * 0.2
        a.walker.at = at
        a.tick(cast.Act { go: anim.Move { forward: go.length() } }, STEP) { x, z => land.height(x, z) + up }
    }
}
/// One sixtieth of a second. The same input always gives the same game.
fn Game.tick(mut g: Game) needs { std.tasks.Tasks } {
    let i = g.app.input
    let go = v3(i.axis(app.KEY_A, app.KEY_D), 0.0, i.axis(app.KEY_W, app.KEY_S)).normalize_or_zero().scale(WALK)
    let hero = g.hero
    hero.step(mut g.world, phys.Walk { go, jump: g.jump })
    g.hero = hero
    g.jump = false
    g.world.step()
    follow(mut g.people, hero.pos, go, g.land)
    for n in 0..g.beacons.len() {
        let b = g.beacons[n]
        if !b.lit && g.hero.pos.sub(b.at).length() < 1.6 {
            g.beacons[n].lit = true
            let top = b.at.add(v3(0.0, 1.2, 0.0))
            let _ = g.fx.play(g.fire, vfx.Place { pos: top, seed: n.to_u32() + 1 })
            let _ = g.mix.play_at(g.whoosh, top)
        }
    }
    let _ = g.fx.tick()
}

pub fn frame(mut g: Game) needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    if !g.app.begin() { return }
    if !g.agent.begin(mut g.app) { return }
    if g.app.input.hit(app.KEY_SPACE) { g.jump = true }
    let due = g.ticks.due(g.app)
    if due > 0 { g.was = g.hero.pos }
    for _ in 0..due { g.tick() }
    let lit = [b for b in g.beacons if b.lit].len()
    g.agent.player(g.hero.pos, 0.0)
    for (name, key) in [("left", app.KEY_A), ("right", app.KEY_D), ("forward", app.KEY_W), ("back", app.KEY_S), ("jump", app.KEY_SPACE)] { g.agent.control(name, key) }
    for n in 0..g.beacons.len() {
        g.agent.marker("beacon ${n + 1}", g.beacons[n].at)
        g.agent.goal("beacon ${n + 1}", g.beacons[n].lit)
    }
    g.agent.bounds(v3(-64.0, -20.0, -64.0), v3(64.0, 40.0, 64.0))
    // The moment of this picture, which may lie between two ticks: camera and models show the same one, or the hero shivers.
    let at = g.ticks.mix(g.was, g.hero.pos)
    // Before `drawing`: tools hear of the camera on frames that are not drawn too, and one that eases with app.dt would lag.
    let cam = g.agent.view(gfx.Camera { eye: at.add(v3(0.0, 2.6, 5.5)), target: at.add(v3(0.0, 1.3, -3.0)) })
    if !g.agent.drawing() { return g.app.end() }

    let env = g.sky.prepare(g.app.w, g.app.h, sky.View { time: g.app.time, eye: cam.eye, heavens: sky.Heavens.angles(7.0, 300.0), weather: sky.Weather.FAIR })
    let lights: Vec<gfx.Light> = []
    g.fx.lights(mut lights)
    g.frame.begin(g.app.w, g.app.h, g.app.time, cam, env, lights)
    g.batch.clear()
    for a in g.people { a.draw(mut g.batch, cam.eye) }
    for id in g.crates { g.batch.push(g.m_crate, g.world.transform(id)) }
    for b in g.beacons { g.batch.push(g.m_post, math.Mat4.from_translation(b.at)) }
    let (t, fresh) = g.ticks.between()
    g.batch.between(t, fresh)
    g.batch.upload()
    g.fx.look_back(g.ticks.back())
    g.fx.upload()
    g.turf.upload(g.frame)
    g.grass.upload(g.frame, g.land, [math.Vec4.new(at.x, at.y, at.z, 0.5)])

    let c = rhi.Cmd.new()
    g.fx.compute(g.frame, mut c, true)
    g.grass.compute(g.frame, g.turf, mut c)
    for k in g.frame.shadows() {
        g.frame.begin_shadow(mut c, k)
        g.batch.cast(mut c)
        g.fx.cast(mut c)
        c.end()
    }
    g.sky.compute(g.frame, mut c)
    g.frame.begin_opaque(mut c)
    g.batch.draw(mut c)
    g.turf.draw(mut c)
    g.grass.draw(g.turf, mut c)
    g.fx.draw(mut c)
    g.sky.draw(mut c)
    c.end()
    g.frame.begin_late(mut c)
    g.sky.draw_late(mut c)
    g.batch.draw_late(mut c)
    g.fx.draw_late(mut c)
    c.end()
    g.frame.finish(mut c)

    g.pad.read()
    g.ui.begin(g.app.input, g.pad, g.app.w, g.app.h, g.app.dt)
    g.ui.open("hud", ui.Area { anchor: .TopLeft, dx: 24.0, dy: 24.0, gap: 8.0 })
    g.ui.title(if lit == 3 { "All three lit." } else { "Beacons lit: ${lit} of 3" })
    g.ui.close()
    g.ui.finish()
    g.paint.draw(mut g.ui.canvas, mut c, .None)
    g.agent.count(c)
    let _ = c.submit()
    g.mix.listener = mixer.Listener { pos: cam.eye, forward: cam.target.sub(cam.eye).normalize_or_zero() }
    g.mix.pump(g.app.dt)
    g.app.end()
}

pub fn main() -> u8 {
    provide { rhi.Host, plat.Plat, std.tasks.PoolTasks } {
        let g = init()
        while !g.app.quit { frame(mut g) }
        app.log("gpu ms: opaque ${rhi.timing(1)} late ${rhi.timing(2)} post ${rhi.timing(3)}")
        0
    }
}
@export("bones_start") pub fn web_start() -> u64 { provide { rhi.Host, plat.Plat, par.Web } { std.hot.box_new(init()) } }
@export("bones_frame") pub fn web_frame(h: u64) {
    provide { rhi.Host, plat.Plat, par.Web } {
        let g: Game = std.hot.box_take(h)
        frame(mut g)
        std.hot.box_put(h, move g)
    }
}
```

## Your own pass

Never make shaders from text that came from a player, a graft or a room.

Need a look no package has? `games/contract/contract.blood` is the model to copy: 120 lines with a WGSL shader in all three passes, lit by the same light,
shadows and fog through `gfx.PRELUDE`. Bind group 0 is the frame's; yours start at 1.
A pass that draws onto `rhi.SCREEN_VIEW` itself should leave alpha at 1: what is seen is the same without, but a page that saves the canvas (`toBlob`) saves that alpha too.
