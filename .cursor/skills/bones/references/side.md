# Side view · Lamp Lane

Run with A and D, jump with Space. The world is 3D; the hero stays on the line z = 0. Find the key and the oil, hold E at the door of the yard, hold E at the lamp inside before night falls. R opens a note.
This one game has what nearly every small 3D game needs, each once and under its true name. Make it, run it, then turn it into yours. It is all you need to begin: no other page, and no file of the engine.

```sh
node skills/bones/game.mjs side lamp_lane      # writes games/lamp_lane from this page; any other name works
tools/bones go lamp_lane                         # after every edit, in one call: check, tests, playtest, one picture. Ten lines; what is wrong in full
tools/bones check lamp_lane                      # alone, in seconds: file, line, reason, fix
tools/bones test lamp_lane                       # alone: the rules, without a window
tools/bones screenshot lamp_lane --play "hold D 1s"
tools/bones playtest lamp_lane                   # alone: plays it to its goals
```

`lamp_lane.blood`
```blood
/// lamp_lane: bring the oil to the lamp and light it before night falls. Everything a small game needs, once each.
/// - Rules: `Round.tick`, no drawing, so `bones test lamp_lane` can play them. Things in the world: assets/world.scene.
/// - `init` once, `Game.step` 60 times a second, `frame` once a picture. Chance: `logic.Rng.new(k.seed, "loot")`, never the clock.
namespace lamp_lane

/// Seconds from dusk to night.
const DUSK: f32 = 150.0
/// A decal from a recipe: a dark oil stain, 0.9 m wide.
const STAIN: str = """
size = 0.9
r = pow((u-0.5)*(u-0.5) + (v-0.5)*(v-0.5), 0.5)*2
color = #14110d
rough = 0.3
opacity = 1 - smooth(r + (fbm(6, octaves=4)-0.5)*0.8, 0.3, 0.9)
"""
@derive(Copy, Eq) pub enum End { Open, Won, Lost }
@derive(Copy) pub struct Round { pub left: f32 = DUSK, pub key: bool = false, pub oil: bool = false, pub door: f32 = 0.0, pub pour: f32 = 0.0 }
/// One tick of 1/60 s. `hold` is the use key held down: the door opens in a second of it, the lamp is full after one and a half.
pub fn Round.tick(mut r: Round, hold: bool, at_door: bool, at_lamp: bool) -> End {
    r.left = (r.left - kit.TICK).max(0.0)
    if hold && at_door && r.key { r.door = (r.door + kit.TICK).min(1.0) }
    if hold && at_lamp && r.oil { r.pour += kit.TICK }
    if r.pour >= 1.5 { .Won } else if r.left == 0.0 { .Lost } else { .Open }
}
/// What is kept between visits: `logic.save` writes it, `logic.load` reads it.
@derive(logic.State) pub struct Best { pub seconds: f32 = 0.0 }

pub struct Game {
    pub k: kit.Kit
    level: kit.Level
    hero: kit.Hero
    /// Another person is another `kit.Hero`: it walks, stands and waves. (One who only stands or wanders: `npc` in the scene.)
    friend: kit.Hero
    /// An animal is a `cast.Being`; a list, so that the game goes on without one that could not be made.
    pet: Vec<cast.Being>
    round: Round = Round {}
    best: Best = Best {}
    /// The can in the hand: a mesh of the game's own.
    can: u32
    dusk: sky.Look
    night: sky.Look
    /// The note lies open over the picture.
    reading: bool = false
}

pub fn init() -> Game needs { rhi.Host, plat.Plat } {
    let k = kit.Kit.open(kit.KitDesc {
        title: "Lamp Lane", tagline: "Light the lamp before night falls", assets: "games/lamp_lane/assets"
        camera: "side distance 12 height 2.1 pitch -7 lead 0.55 lead_max 3.2 window_x 0.5 window_y 1.6", mouse_look: false, song: .Some(mixer.SongDesc { mood: .Calm })
    })
    k.unbind("forward")
    k.unbind("back")
    k.bind("jump", "Jump", app.KEY_SPACE, kit.PAD_A)
    k.bind("use", "Use", app.KEY_E, kit.PAD_X)
    k.bind("read", "Read the note", app.KEY_R, kit.PAD_Y)
    k.ready()
    k.frame.lamps_yield = true    // by day weak lamps rest
    k.sound("take", "coin")
    k.sound("door", "heavy wooden door creaks")
    k.sound("bark", "growl")
    k.sound("pour", "small splash of water")
    k.sound("step", "soft footstep on gravel")
    k.sound("lit", "soft bright bell")
    k.effect("sparks", "small burst of golden sparks")
    k.add_decal("stain", STAIN)
    let can = k.batch.add_mesh(geo.box(math.Vec3.new(0.16, 0.24, 0.1)), geo.Material { albedo: math.Vec3.new(0.5, 0.12, 0.08), rough: 0.4 })
    let level = kit.Level.open(k, "world")
    let hero = kit.Hero.new(mut k, mut level.world, anim.HumanDesc { shirt: math.Vec3.new(0.05, 0.4, 0.36) }, math.Vec3.ZERO, 0.0)
    let friend = kit.Hero.cast(mut k, mut level.world, "baker-1", cast.Options {}, math.Vec3.ZERO, 0.0)
    // A move of the whole body by its name, and a gesture of your own in words: seconds, then parts and degrees.
    friend.learn_whole("wave", "wave", false)
    hero.learn("cheer", "0 idle; 0.3 arms up 150, head up 10; 1.0 hold; 1.4 idle")
    // Ready animals: wolf fox hound cat tiger lion bear horse stag bull boar hare elephant caiman dragon songbird heron raptor.
    let pet: Vec<cast.Being> = []
    let why = try {
        pet.push(cast.Being.new(mut k.batch, cast.creature("hound", cast.Options {})?))
        ""
    } catch { cast.Bad { why } => why }
    if why != "" { app.mistake("hound: $why") }
    let best = Best {}
    let _ = logic.load("best", mut best)
    Game { k, level, hero, friend, pet, best, can, dusk: sky.Look.named("golden_hour") ?? sky.Look {}, night: sky.Look.named("moonlit") ?? sky.Look {} }
}
/// A new round: everything back to where the scene has it.
fn Game.restart(mut g: Game) {
    g.level.reset()
    g.hero.spawn(mut g.level, "player")
    g.friend.place(mut g.level.world, g.level.find("friend") ?? math.Vec3.ZERO, 3.1)
    for b in mut g.pet {
        b.walk.at = g.hero.body.pos.add(math.Vec3.new(1.5, 0.0, 1.0))
        b.walk.reset()
    }
    g.round = Round {}
    g.reading = false
}
fn Game.near(g: Game, name: str, reach: f32) -> bool { g.hero.body.pos.distance(g.level.find(name) ?? math.Vec3.ZERO) < reach }
fn Game.step(mut g: Game) needs { plat.Plat, std.tasks.Tasks } {
    if g.k.ticks == 1 { g.restart() }
    // Press: true in one tick. Hold: true as long as the key is down.
    // All of it is 3D, but the hero stays on the line z = 0.
    g.hero.body.pos.z = 0.0
    g.hero.step(mut g.level.world, math.Vec3.new(g.k.move_stick().x, 0.0, 0.0), true, g.k.actions.pressed("jump"), true)
    let feet = g.hero.body.pos
    if g.hero.steps() { g.k.hear_at("step", feet) }
    // Pick up: `pickup what=key` in the scene; `take` answers (what, worth, where) for each one in reach.
    for thing in g.level.take(feet, 0.9) {
        if thing.0 == "key" { g.round.key = true } else { g.round.oil = true }
        g.k.hear_at("take", thing.2)
    }
    // The friend walks up and down while the hero is far, and stands and waves when the hero comes near.
    let home = g.level.find("friend") ?? math.Vec3.ZERO
    let to = home.add(math.Vec3.new(if g.k.ticks / 300 % 2 == 0 { 3.0 } else { -3.0 }, 0.0, 0.0)).sub(g.friend.body.pos)
    let close = g.friend.body.pos.distance(feet) < 4.0
    if close && g.friend.doing() == "" && g.friend.acting() > 3.0 { g.friend.act("wave") }
    g.friend.step(mut g.level.world, if close || to.length() < 0.3 { math.Vec3.ZERO } else { math.Vec3.new(to.x, 0.0, to.z).normalize_or_zero().scale(0.5) }, false, false, true)
    // The hound runs after the hero and sits down beside, wagging: a facing (0 looks along -Z), a speed, a point to look at, and the ground.
    // Moves of an animal: sit rest eat shake roar attack pounce; a bird has call, fly and display for the last three.
    let barks: Vec<math.Vec3> = []
    for b in mut g.pet {
        let to = feet.sub(b.walk.at)
        let far = to.length() > 2.5
        b.walk.yaw = (-to.x).atan2(-to.z)
        if far && b.doing() == "sit" { b.stop() }
        if !far && b.doing() == "" { try { b.play("sit")? } catch { cast.Bad { .. } => {} } }
        b.tick(cast.Act { go: anim.Move { forward: if far { 3.0 } else { 0.0 } }, look: .Some(feet.add(math.Vec3.new(0.0, 1.2, 0.0))) }, kit.TICK) { _x, _z => feet.y }
        // Knobs are set after `tick`: `wag` 0..1 swings the tail. A move leaves marks: `roar` in the tick the mouth opens, for the bark.
        for i in 0..b.creature.knobs.len() { if !far && b.creature.knobs[i] == "wag" { b.knob[i] = 1.0 } }
        for i in 0..b.marks.len() { if b.marks[i] == "roar" { barks.push(b.walk.at) } }
    }
    for at in barks { g.k.hear_at("bark", at) }
    let was = g.round
    let end = g.round.tick(g.k.actions.held("use"), g.near("door", 2.2), g.near("lamp", 2.4))
    // A door: `script name=slide to=…` in the scene, moved 0..1 by the game. It is solid where it stands.
    g.level.slide("door", g.round.door)
    if was.door == 0.0 && g.round.door > 0.0 { g.k.hear_at("door", g.level.find("door") ?? feet) }
    if was.door == 0.0 && g.round.door > 0.0 { for b in mut g.pet { try { b.play("roar")? } catch { cast.Bad { .. } => {} } } }
    if was.pour == 0.0 && g.round.pour > 0.0 { g.k.hear("pour") }
    g.level.step(mut g.k, feet)
    // For `bones playtest`: where to walk, by the name of the goal, and what must be reached. Each `pickup` is a goal by itself.
    // `g.k.app.log("door open")` writes a line: the answers of `screenshot`, `play` and `playtest` end with the last ones.
    g.k.agent.marker("door", g.level.find("door") ?? feet)
    g.k.agent.marker("lamp", g.level.find("lamp") ?? feet)
    g.k.agent.goal("door", g.round.door == 1.0)
    g.k.agent.goal("lamp", end == .Won)
    // The playtester walks along the line too.
    if g.k.agent.wants_way() is .Some(m) { g.k.agent.way(m.0, [feet, m.1]) }
    if feet.y < -20.0 { g.hero.spawn(mut g.level, "player") }
    if g.k.actions.pressed("read") { g.reading = !g.reading }
    g.k.agent.note("note", if g.reading { "open" } else { "shut" })
    let took = DUSK - g.round.left
    let rows = [ui.Score { label: "Time", value: ui.clock(took) }, ui.Score { label: "Best", value: ui.clock(if g.best.seconds > 0.0 { g.best.seconds.min(took) } else { took }) }]
    match end {
        .Won => {
            let lamp = g.level.find("lamp") ?? feet
            g.k.hear("lit")
            g.hero.act("cheer")
            let _ = g.k.burst("sparks", lamp.add(math.Vec3.new(0.0, 2.6, 0.0)))
            g.k.mark("stain", lamp.add(math.Vec3.new(0.6, 0.0, 0.3)), math.Vec3.Y, 0.4)
            if g.best.seconds == 0.0 || took < g.best.seconds {
                g.best.seconds = took
                let _ = logic.save("best", g.best, 1)
            }
            g.k.ended("The lamp burns", "The village sees its way home.", true, rows)
        }
        .Lost => g.k.ended("Night has fallen", "The lamp stayed dark.", false, rows)
        .Open => {}
    }
}
/// What stands on the picture while one plays: a count, and a hint with the key's own name.
fn Game.hud(mut g: Game) {
    let hint = if g.near("door", 2.2) && g.round.door < 1.0 { if g.round.key { "Hold to open" } else { "Locked" } } else if g.near("lamp", 2.4) && g.round.oil { "Hold to pour" } else { "" }
    g.k.ui.open("count", ui.Area { anchor: .TopLeft, dx: 22.0, dy: g.k.corner(), gap: 4.0 })
    g.k.ui.scene_text(if g.round.oil { "Oil in hand" } else if g.round.key { "Key in hand" } else { "Find the key" }, 26.0)
    g.k.ui.scene_text("Night in ${g.round.left.ceil().to_u32()} s", 20.0)
    g.k.ui.close()
    if hint != "" {
        g.k.ui.open("hint", ui.Area { anchor: .Bottom, dy: 40.0 })
        g.k.ui.prompt(g.k.keys("use"), hint)
        g.k.ui.close()
    }
    // A page to read: a panel in the middle, opened and shut by a key.
    if g.reading {
        g.k.ui.panel("note", ui.Area { anchor: .Center, pad: 28.0, gap: 12.0, max_w: 460.0 })
        g.k.ui.text("The key lies in the grass, the oil by the well. The lamp stands in the yard: fill it before night.")
        g.k.ui.small("${g.k.keys("read")} shuts this note.")
        g.k.ui.close()
    }
}
pub fn frame(mut g: Game) needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    if !g.k.begin() { return }
    g.k.pads_page()
    // True when the world stands anew: at the start, and after every save of its file.
    if g.level.follow(mut g.k) { g.restart() }
    if g.level.ready { while g.k.tick() { g.step() } }
    g.hero.film(mut g.k, g.level.world)
    // Dusk turns to night: one look fades into another.
    g.k.wear(g.dusk.mix(g.night, 1.0 - g.round.left / DUSK))
    if !g.k.drawing() { return }
    g.level.draw(mut g.k)
    g.hero.draw(mut g.k)
    g.friend.draw(mut g.k)
    for b in mut g.pet { b.draw(mut g.k.batch, g.k.view.eye) }
    // Carry: a thing drawn in the right hand. Lamps: a lantern at the belt, and the big lamp once it is filled.
    if g.round.oil { g.k.batch.push(g.can, g.hero.grip(g.k.alpha())) }
    let warm = math.Vec3.new(1.0, 0.62, 0.3)
    g.k.light(gfx.Light { pos: g.hero.at(g.k.alpha()).add(math.Vec3.new(0.0, 1.1, 0.0)), range: 9.0, color: warm.scale(8.0), shadow: false })
    if g.k.menu == .Over && g.round.pour > 0.0 { g.k.light(gfx.Light { pos: (g.level.find("lamp") ?? math.Vec3.ZERO).add(math.Vec3.new(0.0, 2.6, 0.0)), range: 18.0, color: warm.scale(120.0) }) }
    if g.k.playing() { g.hud() }
    g.k.show()
}
```

`assets/world.scene`
```text
// The world of lamp_lane, along the line z = 0: x goes right, y up. Save it while the game runs and see.
scene world min=-90,-40,-90 max=90,40,90

entity view at=0,5,16
  camera target=0,1,0 fov=50
entity air
  // The game fades this into `moonlit`. One word gives hour and weather.
  sky look=golden_hour
entity ground
  terrain size=130 relief=5 scale=30 flat=40 seed=11 color=#4f7049 second=#76734d
  cover meadow
  plants kinds="oak 2, birch 2, bush 5" spacing=6 bare=0.5 clear=30
  // A loop that is heard all over the place.
  sound say="wind in tall grass" range=300 gain=0.5
entity start at=-6,0.1,0 yaw=-90
  spawn who=player
entity friend at=-11,0,0

// A wall behind the line, and a door across it: the door slides 2.6 m up, and is solid where it stands.
entity key at=-2,0,0
  mesh box size=0.25,0.06,0.1 offset=0,0.5,0 color=#ffd257 glow=1.5
  pickup what=key
entity oil at=2,0,0
  mesh cylinder size=0.3,0.4,0.3 color=#7a1e14
  pickup what=oil
entity well at=2,0,-2.4
  mesh tube size=1.6,0.8,1.6 color=#8c8c84
  // power is candela: candle 1, hand lantern 8, torch 20, lamp on a post 120, street lamp 300. By day the sun outshines a weak one.
  light power=20 range=8 kelvin=1900 offset=0,1.4,0
entity yard_back at=10,0,-1.6
  mesh box size=8,2.6,0.2 color=#8a6a4a
entity door at=6,0,0
  mesh box size=0.16,2.4,2.4 color=#5b3a1e
  script slide to=0,2.6,0
entity lamp at=10,0,-0.8
  mesh cylinder size=0.14,2.5,0.14 color=#2a2a2e
  mesh sphere size=0.4,0.4,0.4 offset=0,2.5,0 color=#ffe2a8 glow=0.3
```

`lamp_lane_tests.blood`
```blood
/// The rules of lamp_lane, played without a window: bones test lamp_lane.
namespace lamp_lane

/// Holds the use key for `ticks` at a place.
fn held(mut r: Round, ticks: u32, at_door: bool, at_lamp: bool) -> End {
    for _ in 0..ticks { let end = r.tick(true, at_door, at_lamp); if end != .Open { return end } }
    .Open
}
test "the door needs the key, the lamp the oil and a second and a half" {
    let r = Round {}
    assert held(mut r, 90, true, false) == .Open && r.door == 0.0
    r.key = true
    assert held(mut r, 90, true, false) == .Open && r.door == 1.0
    assert held(mut r, 200, false, true) == .Open
    r.oil = true
    assert held(mut r, 89, false, true) == .Open
    assert held(mut r, 5, false, true) == .Won
}
test "night falls on who waits" {
    let r = Round {}
    for _ in 0..20000u32 { if r.tick(false, false, false) == .Lost { return } }
    assert false
}
```

`package.blood` and `start.blood` stay as `tools/bones new lamp_lane --kind side --empty` makes them.

## What else a small game asks for
These lines stand in `Game.step` (`feet` is `g.hero.body.pos`) unless they say otherwise; each is the whole call.
```blood
fn Game.also(mut g: Game, feet: math.Vec3) {
    // People of the scene: `npc who=smith-7 does=wander reach=6 say="Good evening"`. The nearest one in reach, as (name, words, place).
    if g.level.talker(feet, 2.5) is .Some(who) { g.k.caption(who.1) }
    // Traps and platforms of the scene: `tags=foe` on an entity, `script lift to=6,0,0 period=5` moves it there and back.
    for p in g.level.tagged("foe") { if g.k.ticks % 20 == 0 && feet.distance(p) < 0.95 {
        g.round.left = (g.round.left - 3.0).max(0.0)
        let _ = g.k.hit("light", kit.Hit { pos: feet })
    } }
    // Lives as hearts, a few words, a time as 1:32.
    g.k.hearts(2, 3)
    g.k.caption("Night ${ui.clock(g.round.left)}")
    // A sound with its own loudness and pitch; `looped: true` repeats it until the round ends.
    g.k.play("take", mixer.Play { gain: 0.5, pitch: 1.5 })
    // The ground under a point, the way on foot round walls, and whether a wall stands between two points.
    let ground = g.level.height(feet.x, feet.z)
    let way = g.level.way(feet, g.level.find("lamp") ?? feet)
    let hidden = g.level.hides("", feet, g.level.find("lamp") ?? feet)
    // A mesh of your own at a place, pushed in `frame`. There is no `translate`.
    g.k.batch.push(g.can, math.Mat4.from_translation(math.Vec3.new(2.0, 0.5, 0.0)))
    // A shake of the camera, 0..1. Where the player looks from and to, for a shot or a ray.
    g.k.rig.shake.trauma = 0.35
    let (eye, ahead) = (g.k.view.eye, g.k.view.forward())
    g.k.app.log("ground $ground, ${way.len()} corners, hidden $hidden, eye ${eye.y} ${ahead.y}")
}
/// A person of your own. `tools/bones character describe "stout baker, white apron" --look facet` prints such lines, more of them, and a picture; `--look real` or `painted` for another style.
const LOOK: str = """
look facet
colours skin=#f0c9ab hair=#241a14 light=#e3d8c0 second=#56443a white=#f2ece0 boots=#3a2a20
body height=1.52 belly=1.2
hair cut=bun
bodice color=light
sleeves color=light long=0.5
skirt color=second low=0.22
boots color=boots under=skirt
headwear kind=cook color=white
"""
/// Once, in `init` or at the first tick: the friend looks like LOOK from now on.
fn Game.dress(mut g: Game) needs { rhi.Host, plat.Plat } {
    let made = cast.build("baker", LOOK, cast.Options {}) catch { cast.Bad { why } => {
        app.mistake("baker: $why")
        return
    } }
    g.friend.look = kit.Actor.dress(mut g.k.batch, made)
}
```

| You want | Write |
| --- | --- |
| another hour or weather | `sky look=` in the scene, or `sky.Look.named(..)` in the game: fair spring golden_hour dawn blue_hour moonlit night misty_night dark_night overcast rain rainy_dusk storm snowfall winter mist autumn tropical desert dust noir |
| a lamp that is right in the first picture | Its strength is candela: `power=` in the scene, `color: warm.scale(..)` in `gfx.Light`. Candle 1 · hand lantern 8 · torch 20 · fire in a bowl 40 · lamp on a post 120 · street lamp 300 · floodlight 2000. `range` in metres: 6 · 9 · 10 · 14 · 18 · 25 · 60. A lamp reads as lit where power / distance² is 5 to 20; above 100 the ground burns out. Under `moonlit`, `night` and `blue_hour` one still sees the way; `dark_night` with `sky black=1` leaves only lamps. Colour: `kelvin=1900` candle, `2700` bulb, `4000` white, or `color=#ffd9a0` |
| another person | `kit.Hero.cast(mut k, mut level.world, NAME, cast.Options {}, pos, yaw)`: ranger explorer knight witch robot fox giant keeper · wayfarer wanderer rambler (low-poly) · baker-1 smith-7 child-3 folk-20 (townspeople, any number). Your own looks: `kit.Hero.new` with `anim.HumanDesc { shirt, .. }` |
| an animal | As the hound above, by its name: wolf fox hound cat tiger lion bear horse stag bull boar hare elephant caiman dragon songbird heron raptor. `cast.Options { height: 0.3, colours: [("coat", math.Vec3.new(0.05, 0.05, 0.06))] }` makes it small and black: a cat is `cast.creature("cat", ..)` so. Sitting, wagging and its voice are in the hound's lines. It has no body of its own in the world: your rules say where it may go |
| a move | `learn_whole(name, WORD, false)`, then `act(name)`: jump fall land crouch climb swim sit_down sit stand_up wave punch jab kick throw hit death get_up_back cheer dance_step bow pick_up talk salute block guard shiver roll dodge push carry crawl kneel point clap shrug think beckon nod shake_head laugh cower |
| a pose of your own | `learn(name, "0 idle; 0.3 arm_r up 70, elbow_r bend 130, head up 6; 1.2 hold; 1.6 idle")`: seconds, a whole pose (idle crouch sit kneel) or part, verb, degrees. `arm_l`, `arm_r`, both `arms`. Verbs: head: nod up down tilt_l tilt_r turn_l turn_r · spine, hips: lean lean_back tilt_l tilt_r turn_l turn_r · shoulder: up down forward back · arm: up out in forward back roll_in roll_out · elbow, knee: bend straight · hand: roll_in roll_out bend bend_back tip_up tip_down grip open · leg: forward back out in · foot: up forward back turn_out turn_in heel_up |
| a thing in the world | An `entity` with `mesh box\|sphere\|cylinder\|cone\|capsule\|dome\|wedge\|roof\|arch\|tube\|rock size=x,y,z color=#..`, solid as it stands. A ready model: `tools/bones assets search "barrel"`, then `tools/bones assets use NAME GAME` and `model file=NAME.txt`. Your own model: `tools/bones model guide` is its page; write `assets/NAME.txt`, then `model file=NAME.txt with="w=3"` sets its `param w=`. A house with rooms: `building kind=house style=timber`. Water: `water size=100,100`. Every block with its fields: `tools/bones scene blocks` |
| a sound | `k.sound(name, WORDS)`: a ready one by its name, or plain words about what one hears (`heavy wooden door creaks`); `check` names a word it does not know. Ready: blip coin jump laser explosion whoosh powerup hurt click confirm error rain wind thunder fire stream waves birds crickets crowd door knock creak splash drip bubbles bell gong shatter sword gunshot punch alarm siren sparkle heartbeat steam zap keys horn whistle growl applause drum engine land slide pop. In the scene `sound say="waves" range=300` loops all over the place |
| a recorded sound: a meow, a bark | `tools/bones assets use cat_meow GAME` (or `dog_bark`; `assets search "meow"` finds more), in the scene `sound name=cat_meow file=cat_meow.sfx loop=no`, then `k.hear_at("cat_meow", pos)` |
| smoke, dust, fire | `tools/bones assets use chimney_smoke GAME`, in the scene below an `entity`: `effect name=chimney_smoke file=chimney_smoke.vfx`. One that the game sets off: `assets use landing_dust GAME`, `effect name=landing_dust file=landing_dust.vfx play=no`, then `k.burst("landing_dust", pos)`. By words, as the sparks above: `k.effect(name, WORDS)` |
| a thing one walks through | `tags=ghost` on its entity: seen, not solid. A `pickup` is so by itself |
| a picture on a wall or the floor | `tools/bones assets use poster GAME`, then in the scene `decal file=poster.mat lies=front size=0.8` (`lies=floor` flat). Your own .png the same way |
| an inventory, a shop, a skill tree | `tools/bones ui add GAME bag` (`shop`, `skills`, `hud`, `abilities` with wheel and bars) puts it in: `guide screens`, `guide abilities` |
| a key or a button | `k.bind(name, label, app.KEY_E, kit.PAD_X)` before `k.ready()`; `app.KEY_A` … `KEY_Z`, `KEY_0` … `KEY_9`, `KEY_SPACE KEY_ENTER KEY_TAB KEY_LSHIFT KEY_LCTRL KEY_UP KEY_DOWN KEY_LEFT KEY_RIGHT`; pads `kit.PAD_A PAD_B PAD_X PAD_Y PAD_L1 PAD_R1`. The mouse: `k.clicked()`, `k.pointer()` gives the ray under it |
| chance | `logic.Rng.new(k.seed, "loot")` in a field of `Game`; `rng.range(0.0, 1.0)`. Never the clock |
| the order of a picture | As in `frame` above: `begin`, ticks, camera, `drawing`, then the world (`level.draw`, people, `batch.push`, `k.light`), then words (`hud`), then `show`. What is pushed is drawn by depth, not by order; words always lie on top |

You have what you need: write your game now, and let `tools/bones check` tell you what does not fit. For one call that is not on this page: `tools/bones api kit.Level.take`, several names in one call; by what it does: `tools/bones api --find "shake the camera"`.
