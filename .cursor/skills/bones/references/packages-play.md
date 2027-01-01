# Packages in code: people, sound, 2D, several players

For each package what it is for and the smallest code that works: the functions compile as they stand. Dependency lines, and which package for what: [packages.md](packages.md). Pictures, worlds and things that move: [packages-world.md](packages-world.md).

**Contents:** [people and minds](#people-and-minds) · [sound, text, 2d, film](#sound-text-2d-film) · [several players](#several-players) · [figures in 2D](#figures-in-2d)

## People and minds

### anim: people, animals, walking, clips, IK
```blood
fn person(mut b: gfx.Batch) -> (u32, anim.Character) needs { rhi.Host } {
    let c = anim.HumanDesc { height: 1.7, hair_style: .Ponytail }.make()
    (b.add(c.model), c)
}
fn walk(mut w: anim.Walker, rig: anim.Rig, speed: f32, mut pose: Vec<anim.Xf>, mut world: Vec<anim.Xf>, land: geo.Heights) {
    w.tick(rig, anim.Move { forward: speed }, 1.0 / 60.0, mut pose, mut world) { x, z => land.height(x, z) }
}   // start pose and world from rig.rest.clone(); draw: rig.palette(world, mut skin); b.push_skinned(model, w.place().to_mat4(), skin)
```

### cast: finished characters with faces, clothes and gear
```blood
fn ranger(mut b: gfx.Batch, red: math.Vec3) -> cast.Actor needs { rhi.Host, std.tasks.Tasks } fails { cast.Bad } {
    cast.Actor.new(mut b, cast.make("ranger", cast.Options { colours: [("cloak", red)] })?)        // cast.names() lists them
}   // each tick: hero.tick(cast.Act { go: anim.Move { forward: 1.4 } }, 1.0 / 60.0) { x, z => land.height(x, z) }; draw: hero.draw(mut b, eye)
```

### nav: paths and crowds
```blood
fn walkable(land: geo.Heights, crate: geo.Mesh, at: math.Mat4) -> nav.Mesh needs { std.tasks.Tasks } {
    let w = nav.World.new()
    w.ground(land)
    let _ = w.add(crate, at)
    nav.Mesh.bake(w, nav.Bake { walker: nav.Walker.of(phys.CharacterDesc {}.stride(), 5.0) })    // what this body climbs, and leaps at 5 m/s
}
fn way(m: nav.Mesh, a: math.Vec3, b: math.Vec3) -> nav.Path {
    let s = nav.Search.new()
    m.path(mut s, a, b, nav.Filter {})
}
```

### logic: state, input actions, saves, replays, guards, quests
`@derive(logic.State)` on the game's state makes it savable, hashable and replayable. `games/same/errand/sim.blood` uses most parts.
```blood
fn actions() -> logic.Actions {
    let a = logic.Actions.new()
    a.add("jump", "Space PadA TouchR")
    a
}
```

## Sound, text, 2D, film

### mixer: effects from words, engines, music, 3D sound
52 ready sounds: `mixer.Sfx.preset("coin", 1)`, names from `tools/bones api mixer.PRESETS`. `Sfx.explain(words)` tells how each word of a description was taken.
```blood
fn sounds(mut m: mixer.Mixer) -> mixer.Sound { m.add_recipe(mixer.Sfx.describe("heavy metal door slam with long echo")) }
fn slam(mut m: mixer.Mixer, door: mixer.Sound, at: math.Vec3) { let _ = m.play_at(door, at) }
fn hear(mut m: mixer.Mixer, cam: gfx.Camera, dt: f32) needs { plat.Plat } {
    m.listener = mixer.Listener { pos: cam.eye, forward: cam.target.sub(cam.eye).normalize_or_zero() }
    m.pump(dt)                                                         // once a frame
}
```

### ui: menus, bars, text, touch controls
```blood
fn hud(mut u: ui.Ui, a: app.App, pad: ui.Pad, health: f32) {
    u.begin(a.input, pad, a.w, a.h, a.dt)
    u.open("vitals", ui.Area { anchor: .TopLeft, dx: 24.0, dy: 24.0, gap: 10.0 })
    u.bar("health", health, .Heart, .Danger, "", 260.0)
    u.close()
    u.finish()
}   // pad: ui.Pad.new() once, pad.read() each frame; draw after Frame.finish: paint.draw(mut u.canvas, mut c, .None)
```

### sprite: whole 2D games
Its own frame: no `gfx.Frame`. Start from "A platform game in pixels" in `docs/RECIPES.md`, or from `games/show_sprites`, whose pictures and maps are files.
```blood
fn hero(mut b: sprite.Batch) -> u32 { b.sheet.add(sprite.Art.from_text([".r.", "rrr"], [("r", 0xd04040)])) }
```
Do not set pixels one by one for trees, walls, clouds, machines or people: "Painted pixel art" in `docs/RECIPES.md` has the painters, palettes, a walking figure and an old screen. Then look, and run `tools/bones sprite check SHOT.png --with "palette=NAME screen"`.

### standee: pixel figures in 3D
```blood
fn guard(mut k: kit.Kit) -> standee.Kin needs { rhi.Host } { k.doll(sprite.Doll { coat: sprite.ramp(0xa03840, 5) }, 8) }     // once
fn stand(mut k: kit.Kit, g: standee.Kin, at: math.Vec3) { k.stand(g, g.pose("walk", k.app.time.to_f32()), standee.Standee { at }) }   // every frame, before k.show()
```
In a scene without code: `standee coat=#a03840 hat=#708090 clip=walk high=1.8`.

### seq: gameplay cameras, cutscenes, films
```blood
fn chase() -> Option<seq.Rig> {
    let .Ok(desc) = seq.RigDesc.parse("chase distance 8 speed_fov 20") else { return .None }
    .Some(seq.Rig.new(desc))
}   // rig.tick([hero], input, dt, { from, dir, max => cast(from, dir, max) }) returns the view
```

### theatre: a film's sounds, voices, clips and effects, by name
`seq` says what a film wants, `theatre` plays it with `mixer`, `vfx` and `anim`. Example: "A cutscene" in `docs/RECIPES.md`.
```blood
fn queen(mut st: theatre.Stage, mut mix: mixer.Mixer, film: seq.Script) {
    let .Some(voice) = mixer.Talker.preset("woman", 7) else { return }
    st.voice(mut mix, film, "queen", voice, mixer.Play {})   // she speaks her subtitles
}
```

### asset, gltf: files
Models, pictures and level text by name, loaded in the background. Files live in `games/NAME/assets`.
```blood
fn rock(mut store: asset.Store) -> asset.Handle { store.load("rock.glb") }        // store.tick() each frame; store.model(h) when ready
```

## Several players

### net: rollback for 2 to 8, or a host for more
Rollback needs a deterministic tick and three functions, `save`, `load` and `tick`. Copy `games/same/arena/arena.blood`; try it with
`tools/net-two.sh GAME "120 20 5"`. Across the internet: an invitation by chat with no server (`Online.invite`, pages in `games/start_coop/invite.blood`), or a relay you run yourself (`tools/relay`), with direct lines where they are possible (`RoomDesc.direct`).
A room is for people who trust each other. For strangers use `realm`.

### realm: a world on a server, for hundreds of strangers
The server decides everything, keeps accounts and saves the world. Copy `games/realm_demo` (the world and its server) and `games/realm_visitor` (the player). [shared-worlds.md](shared-worlds.md) says what to do in which order.
```blood
@derive(Copy) pub struct Stroller { x: f32 = 0.0 }
impl net.Mover for Stroller {                                    // the one rule that both sides share
    fn step(mut s: Stroller, input: u64) { s.x += (input & 3).to_f32() * 0.2 }
    fn correct(mut s: Stroller, fields: [i32]) { s.x = net.unquant(fields[0], 0.01) }
}
/// The player's side, once a frame. `v` comes from `realm.Visit.open`. Gives the others: number and place.
fn stroll(mut v: realm.Visit, mut me: Stroller, input: u64, now_ms: u64) -> Vec<(u32, f32)> needs { plat.Net } {
    v.pump(now_ms)
    for _ in 0..v.steps() { v.client.drive(mut me, v.uid, input) }
    let others: Vec<(u32, f32)> = []
    for e in v.client.present() { if e.0 != v.uid { if v.client.sample(e.0) is .Some(f) { others.push((e.0, f[0] * 0.01)) } } }
    v.flush(now_ms)
    others
}
```

## Figures in 2D

### puppet: heroes, beasts and crowds of bones, drawn with `sprite`
Text makes the figure; [figures.md](figures.md) has the language. Its feet follow from how `x` changes.
```blood
fn herd(mut b: sprite.Batch) -> Vec<puppet.Player> fails { puppet.Bad } {
    let fox = puppet.figure("fox")?                 // keep it: every later call needs it
    let _ = fox.pack(mut b.sheet)
    [{ let q = puppet.Player.new(fox); let _ = q.go(fox, 0.0); q.x = i.to_f32() * 60.0; q } for i in 0..5u32]
}   // every tick q.x += …; q.tick(fox, 1.0 / 60.0); every picture q.draw(fox, mut b)
```
A flat picture bends with `puppet.bent(art, PINS)`: a line `pin NAME X Y` for each pin, `move` lines or `q.put(p, "tip", x, y, 1.0)` to move them.

### art: your own 2D pictures and maps, from files
`Dep { name: "art", allow_ffi: true }` beside `sprite`. The whole of a hero in a level is a recipe: "A hero and a level from your own files" in `docs/RECIPES.md`. Look first: `tools/bones sprite show FILE`.
```blood
pub struct Pictures { pub shelf: art.Shelf, pub hero: u64, pub level: u64 }
pub fn Pictures.ask(folder: str) -> Pictures {
    let s = art.Shelf.new()
    Pictures { hero: s.look("${folder}hero.aseprite"), level: s.map("${folder}level.tmx"), shelf: s }
}
/// Every frame. False until all is there; afterwards it follows files that are saved.
pub fn Pictures.ready(mut p: Pictures, mut b: sprite.Batch) -> bool needs { plat.Plat } { p.shelf.tick(mut b.sheet) }
```

### draw: cards, badges, icons from a text recipe
`Dep { name: "draw", caps: [.Scheduler] }`. Mostly you need no code: `tools/bones sprite draw FILE --save games/NAME/assets/cards.png`, then load `cards.json` with `art.Shelf`. The language: `tools/bones sprite guide`. In code, for pictures that depend on the game:
```blood
pub fn badge(n: u32) -> sprite.Art fails { model.Bad } {
    let d = draw.pictures("""
        picture badge view=(40,40) size=80
        param n=1
        back: star 8 19 16 at=(20,20) round=2 gold stroke=brown width=1.5 edge=inside
        t: text n at=(20,20) size=18 fit=22 font=heavy brown
        """, "n=$n")?
    sprite.Art { w: d.pictures[0].w, h: d.pictures[0].h, px: d.pictures[0].px.clone() }
}
```

### style: one look for drawings and models
`Dep { name: "style" }`. Mostly you need no code: `style art=comic-ink` in a recipe, `--style NAME` on `tools/bones sprite draw` and `tools/bones model`, or `games/NAME/assets/styles.txt` for a whole game. In code, for a tool or an editor of yours; `lines` is the text of a .style file:
```blood
pub fn card_in(lines: str, recipe: str) -> draw.Drawing fails { model.Bad, style.Bad } {
    let c = style.Choice {}
    c.add(style.parse(lines)?)
    c.command = style.pick("comic-ink main=#bc3541")?
    draw.paint_in(draw.read(recipe)?, "size=512", c)?
}
```
`model.build_text_with(recipe, "", [], c)?` does the same for a model, and `model.ink_of(art, 512)` gives the lines and steps of light for `model.View { ink }`.
