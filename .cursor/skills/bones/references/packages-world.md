# Packages in code: pictures, worlds, things that move

For each package what it is for and the smallest code that works: the functions compile as they stand. Dependency lines, and which package for what: [packages.md](packages.md). People, sound, interface, 2D and several players: [packages-play.md](packages-play.md).

**Contents:** [pictures](#pictures) · [worlds](#worlds) · [things that move](#things-that-move)

## Pictures

### gfx, geo: meshes, light, materials
Always there. The ready shapes are `geo.box` and `geo.sphere`, stretched by the matrix you push; any other shape is a `model` recipe or your own triangles (`Mesh.add`, `Mesh.tri`; see `spiky` in `docs/FIRST_GAME.md`). `Batch` draws models and meshes; `Frame.post` holds exposure, bloom, depth of field and `target_ms` for dynamic resolution.
```blood
fn red_ball(mut b: gfx.Batch) -> u32 needs { rhi.Host } {
    b.add_mesh(geo.sphere(0.5, 48), geo.Material { albedo: math.Vec3.new(0.7, 0.05, 0.03), rough: 0.35, clearcoat: 1.0 })
}
fn lamp(at: math.Vec3) -> gfx.Light { gfx.Light { pos: at, range: 9.0, color: math.Vec3.new(30.0, 18.0, 8.0) } }  // give these to Frame.begin
```

### model: any object, from a text recipe
The language: `build/model_demo guide TOPIC`. How to work with it: [recipes.md](recipes.md#models).
```blood
fn stool(mut b: gfx.Batch) -> u32 needs { rhi.Host, std.tasks.Tasks } fails { model.Bad } {
    let k = model.build_text("""
        model stool
        seat: cylinder 0.2 0.04 at=(0,0.5,0) round=0.012 mat=oak
        ring i 3 r=0.13
          leg: cylinder 0.018 from=(0,0,0) to=(-0.03,0.49,0) mat=walnut
        """, "")?
    b.add(k.finish(model.Bake {}))
}
```

### live: models thought up during play, without a stop
`model.build_text` and `finish` hold the picture for 5 to 200 ms (measured before 0.7): right while the game starts, a stop in play. `k.model` gives the number at once and makes the model over the next frames.
```blood
/// Another sword for every chest.
const SWORD: str = """
    model sword
    param long=0.8 wide=0.05 stone=0
    blade: box (wide,long,0.012) at=(0,long/2+0.1,0) mat=steel bevel=0.005
    guard: box (0.2,0.03,0.04) at=(0,0.09,0) mat=brass round=0.01
    grip: cylinder 0.016 0.16 at=(0,0,0) mat=leather
    pommel: ball 0.028 at=(0,-0.09,0) mat=gem color=at([red,teal,cream,gold],stone)
    """
/// When the chest opens. Show it with `k.batch.push(sword, place)` from this frame on: it is seen when its shape is there, mostly at once, and gets its shade in corners some frames later.
fn forge(mut k: kit.Kit, chest: u32) -> u32 needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    k.model(SWORD, "long=${0.6 + (chest % 7).to_f32() * 0.08} wide=${0.04 + (chest % 3).to_f32() * 0.01} stone=${chest % 4}")
}
/// Sold: its memory goes back. Before it was done, no more work is done for it.
fn sell(mut k: kit.Kit, sword: u32) needs { rhi.Host } { k.batch.remove(sword) }
```
Something to walk into needs a body: `k.model(HOUSE, "", [], 24)`, and `if k.models.hulls(k.batch, id) is .Some(solids) { … }` in each frame until they are there. Its size and place are rules of your game: they must not wait for the model.
In a `Stage`, `world.build(SWORD, "stone=2")` does the same; without either, see [live](../../../engine/live/README.md). For other long work, such as a maze: `par.Later` with `k.spare` ([par](../../../engine/par/README.md)).

### mat: surfaces from words, 66 ready ones, screen effects
Names, and how to write a surface shader: `engine/mat/README.md`. Never make shaders from text that came from a player, a graft or a room.
```blood
fn wall_material(mut paint: mat.Painter) -> u32 needs { rhi.Host } fails { mat.Bad } {
    let baker = mat.Baker.new()
    let m = mat.Material.describe("old mossy brick, wet")?
    paint.material(baker.bake(m.program()?, 1024, .Fine, 0), false)
}
```

### sky: sun, moon, clouds, fog, weather
Returns the `gfx.Environment` that matches, so everything lit by `gfx` follows it.
```blood
fn evening(mut s: sky.Sky, a: app.App, cam: gfx.Camera) -> gfx.Environment needs { rhi.Host } {
    let sun = sky.Heavens.angles(12.0, 230.0)  // degrees above the horizon, bearing
    s.prepare(a.w, a.h, sky.View { time: a.time, eye: cam.eye, heavens: sun, weather: sky.Weather.FAIR })
}  // once: sky.Sky.new(mut frame, sky.SkyDesc {}); each frame: compute after the shadows, draw last in opaque, draw_late first in late
```

### gi: bounce light and reflections
For rooms and polished things. Medium costs about 5.6 ms at 1080p on an M4, Low 2.2 ms.
```blood
fn bounce(mut g: gi.Gi, mut f: gfx.Frame, room: u32, mut c: rhi.Cmd) needs { rhi.Host } {
    g.clear()
    g.push(room, math.Mat4.IDENTITY)  // room = g.add(model), once; push all that blocks or bounces light
    g.upload(mut f)  // after Frame.begin
    g.compute(f, mut c)  // before begin_opaque
}
```

### vgeo: scans and sculptures of millions of triangles
```blood
fn statue(mut v: vgeo.Vgeo, m: geo.Model) -> u32 needs { rhi.Host, std.tasks.Tasks } {
    let kind = v.add(vgeo.build(m))
    v.place(kind, vgeo.Place { pos: math.Vec3.new(0.0, 0.0, -8.0), scale: 2.0 })
}  // each frame: upload, compute, cast(c, k) in each cascade, draw in opaque
```

### vfx: particle effects from words
Ready ones for `vfx.preset(name)`: `fire campfire smoke_column explosion sparks dust_puff footstep_dust rain snow hit_flash muzzle_flash magic_charge magic_burst portal sword_slash lightning shockwave fireworks water_splash waterfall leaves fireflies healing_aura tyre_smoke jet_exhaust`.
`describe` skips words it does not know, and then the colour or shape is wrong: “golden” gives purple, “gold” works. Log `said.unknown`, or list the words with `VFX_DO=list build/vfx_demo`.
```blood
fn load_boom(mut fx: vfx.Vfx) -> vfx.Known needs { rhi.Host } { fx.define(vfx.Effect.describe("blue ice explosion with lingering mist").effect) }
fn boom(mut fx: vfx.Vfx, boom: vfx.Known, at: math.Vec3) { let _ = fx.play(boom, vfx.Place { pos: at, seed: 7 }) }  // then tick() once per 60 Hz step
```

## Worlds

### stage: a finished valley, and a hero to walk in it
```blood
fn valley(window: app.App) -> (stage.Stage, stage.Hero) needs { rhi.Host, plat.Plat, std.tasks.Tasks } {
    let world = stage.Stage.new(stage.Scene { path: [(0.0, 60.0), (4.0, 0.0), (-6.0, -80.0)], hills: 5.0 })
    let hero = stage.Hero.new(mut world, "ranger", cast.Options {}, 0.0, 9.0, 0.0)
    (world, hero)
}  // each frame: world.begin(app); hero.play(mut world, app); hero.show(mut world); let c = world.draw(app, hero.camera(world)); c.submit()
```
The `starter` game is made with it. It draws the frame itself: use it instead of `terrain`, `foliage` and `sky`, not beside them.

### terrain: landscapes from words or steps
```blood
fn alpine() -> terrain.Map needs { std.tasks.Tasks } fails { terrain.Bad } {
    terrain.build(terrain.Recipe.describe("alpine valley with a lake and snowy peaks")?)?  // .heights is the ground for everything else
}
```
Landforms it knows: valley, gorge, canyon, mesas, buttes, badlands, karst, plateau, dunes, oasis, savanna, swamp, delta, meanders, waterfall, sea cliffs, stacks, fjord, island, archipelago, atoll, volcano, craters, tundra.
The same words choose the plants, with their season: `foliage.Wild.describe(words, site)`, then `wild.water(m.heights, m.damp())` (recipe "A land and its plants from one sentence").

### foliage: forests, grass, flowers
```blood
fn wood(f: gfx.Frame, land: geo.Heights) -> (foliage.Forest, foliage.Scatter) needs { rhi.Host, std.tasks.Tasks } {
    let kinds = [foliage.oak(), foliage.birch(), foliage.fern()]
    let plan = foliage.Planting { seed: 3, kinds: [r.kind() for r in kinds], rules: [
        foliage.Rule { species: [foliage.Share { species: 0, weight: 1.0 }, foliage.Share { species: 1, weight: 0.7 }], spacing: 5.0 }
        foliage.Rule { species: [foliage.Share { species: 2, weight: 1.0 }], spacing: 0.9, near: 0, near_max: 6.0 }
    ] }
    let scatter = foliage.Scatter.new(move plan, land)
    let forest = foliage.Forest.new(f, kinds, foliage.ForestDesc {})
    forest.place(mut scatter)
    (forest, scatter)
}
```

### pieces: a town, castle or station from pieces that fit, that players build on
```blood
/// The town, its shapes for each district, and what stops who walks. A set is a text: `tools/bones pieces guide`.
fn hill_town(n: u64) -> (pieces.Set, pieces.Shapes, pieces.Town) needs { std.tasks.Tasks } fails { pieces.Bad, model.Bad } {
    let s = pieces.Set.parse(pieces.HARBOUR)?
    let k = pieces.Shapes.new(s)
    for i in 0..s.pieces.len() { k.take(s, i, model.build_text(s.recipe(i), "")?.finish(model.Bake { apart: true })) }
    let t = s.build(seed.Seed.new(n))
    (s, k, t)
}
/// One storey more where a player points; the districts to shape again with `Batch.remesh`, or why not.
fn storey(s: pieces.Set, mut t: pieces.Town, x: f32, z: f32) -> Result<Vec<u64>, str> {
    let .Some(q) = t.grid.cell_at(x, z) else { return .Err("nothing is there") }
    match t.change(s, q, .Up) { .Ok(c) => .Ok(c.parts), .Err(why) => .Err(why) }
}
```
`k.model(s, t, i)` draws district `i` of `t.parts()`, `k.solid(s, t, i)` is for `phys` and `nav`, `t.save(s)` and `s.load(bytes)` keep it.

### town: houses to walk into, villages, floating islands
```blood
fn village(mut land: geo.Heights) -> town.Town {
    let t = town.Town.describe("river village with a chapel").build(land)
    t.terrace(mut land)  // then make the ground mesh
    t
}  // draw t.placed with t.models; collide with t.solids; t.doors open
```
Styles: timber, stone, alpine, mediterranean, temple, adobe, sky, nordic, colonial, brick. `describe` also hears "ruined", "abandoned" and "castle"; one building: `town.House { kind: "chapel", style: "stone", ruined: 0.6 }.build()`. `house.kit().structure()` lists walls, openings and floors as numbers.

### city: streets, blocks, traffic
```blood
fn downtown(ground: geo.Heights) -> (city.City, city.Traffic) {
    let c = city.generate(city.Recipe { pattern: .Grid, radius: 600.0 }, ground)
    let t = city.Traffic.new(c, city.TrafficDesc { cars: 400, people: 800 })
    (c, t)
}  // from now on the ground is c.ground
```
Collide with `c.collision(lo, hi)` (streets and buildings) and `c.solids(lo, hi)` (boxes: parked cars, posts, trunks, benches).

### dungeon: crypts, sewers, mines, bunkers, space stations, for a roguelike too
Rooms, corridors, stairs, locked doors with keys that can always be had, foes, chests, lamps, furniture. Draw `s.parts[p.part]` for each of `d.placed`, and the leaves of `d.doors`. `engine/dungeon/README.md` shows doors and lamps, `games/together/dungeon_tests.blood` walking.
```blood
fn below(seed: u32) -> (dungeon.Dungeon, dungeon.Shape) {
    let d = dungeon.Recipe { grand: true, style: "crypt", rooms: 16, storeys: 2, locks: 2, seed }.build()  // or Recipe.describe("a grand dark mine")
    let s = d.shape(dungeon.Look {})  // s.model to draw; s.solid for phys and nav, with d.boxes
    (d, s)
}  // d.start, d.goal, d.keys, d.foes, d.chests say where; d.map(0) prints a storey in letters
```
Another `seed`, another level. **`grand`** gives round halls, open courts, galleries and a great hall as the goal. `plan: "ring"` (`wings`, `hub`, `court`, `hall`, with `grand` `citadel`, `cloister`, `nave`, `rotunda`) says what the whole level is; without it the seed picks. `d.notes` says what the recipe asked for and could not have, `d.loops()` how many ways round there are. Rooms you draw by hand (`pieces`, or `room` in the text of a recipe), a gate in a hillside or a stair down from open ground (`gate`), and a level made in steps while the game goes on (`r.builder()`): `engine/dungeon/README.md`.

### worlds: one map of the land that every maker reads and writes
Where is a flat place near water, far from the village? What may a road cross? `Chart` knows heights, slopes, water and who has claimed what. Refusals are sentences to show or log.
```blood
fn settle(mut m: terrain.Map) -> (town.Town, worlds.Road) needs { std.tasks.Tasks } fails { worlds.Refused } {
    let c = worlds.Chart.of(m, 4.0)
    let v = c.find(worlds.Wish { radius: 46.0, relief: 10.0, water: worlds.Span { hi: 80.0 } })?
    let t = c.town(town.Recipe { name: "Ford", x: v.pos.x, z: v.pos.z, houses: 12 }, m.heights)?  // keeps off water and steep ground, bridges the river
    t.terrace(mut m.heights)
    c.look(m.heights)  // the land has changed
    let p = c.find(worlds.Wish { radius: 8.0, relief: 2.0, far: [("Ford", 80.0)] })?
    c.claim("tower", p.pos.x, p.pos.z, 8.0)?
    let road = c.road("track", p.pos, "Ford", worlds.RoadDesc { grade: 0.25 })?
    c.pave(mut m, geo.DIRT)
    (t, road)
}  // draw and collide with a deck for each of road.bridges
```
`games/isle_demo` makes a whole island this way from one seed: beach, village, road, crypt. A land without an end is `worlds.Endless`: `tools/bones guide worlds`, `games/show_endless`.

### floorplan, plans: a drawing of a floor plan becomes a house
Reads walls, doors, windows and rooms from a PNG, crooked scans included; one storey, no stairs.
```blood
fn house(png: Vec<u8>) -> floorplan.House fails { floorplan.Unreadable } {
    let r = floorplan.read(png, floorplan.Read { width: 12.5 })?  // the building's width in metres
    floorplan.build(r.plan, floorplan.Build {})
}
```

### space: planets, moons, rings, asteroids, nebulae, stars
The same words stand in a scene, a block each: `bones guide space`. `k.cosmos[0]` holds what is there.
```blood
fn system(mut k: kit.Kit) needs { rhi.Host, plat.Plat } { k.space("planet gas storm radius=300 at=0,0,-900\nrings\nstars milky_way\nnebula #a8506a #5a98b8") }
fn other_seed(mut k: kit.Kit) { if k.cosmos[0].space.planet(0) is .Some(p) { k.cosmos[0].space.change(0, space.Planet { seed: p.seed + 1, ..p }) } }
```

### globe: a whole planet, from orbit to the ground
From a seed or from map data in files. Copy the frame of [`globe_demo`](https://github.com/spacemandev-git/bones-games-engine/tree/v0.4.0/games/globe_demo) (v0.4.0): the world's origin moves with the camera (`Frame.rebase`). No plants or rivers of its own; near the ground use `terrain` or `city`.
```blood
fn planet() -> globe.Planet { globe.Planet.new(globe.PlanetDesc { seed: 1 }) }
```

### water: sea, shores, rivers, lakes, floating
```blood
fn bay(f: gfx.Frame, land: geo.Heights) -> water.Water needs { rhi.Host } {
    let w = water.Water.new(f, water.WaterDesc { weather: water.Weather.breeze() })
    w.set_ground(land, .None)
    w
}
fn wave_height(w: water.Water, x: f32, z: f32, t: f64) -> f32 { w.surface(x, z, t).height }
```

### scene: a level as text that agents edit
```blood
fn yard(text: str) -> scene.Doc { scene.parse(text, scene.Schemas.standard()) }  // .problems says what is wrong and how to fix it
```

## Things that move

### phys: rigid bodies, joints, casts, a walking character
```blood
fn physics() -> (phys.World, phys.Character) {
    let w = phys.World.new()
    let _ = w.add(phys.BodyDesc { shape: w.box(math.Vec3.new(50.0, 1.0, 50.0)), kind: .Static, pos: math.Vec3.new(0.0, -0.5, 0.0) })
    let _ = w.add(phys.BodyDesc { shape: w.box(math.Vec3.ONE), pos: math.Vec3.new(0.0, 4.0, 0.0), density: 400.0, events: true })
    let hero = w.character(phys.CharacterDesc { pos: math.Vec3.new(0.0, 0.0, 8.0) })
    (w, hero)
}
fn physics_tick(mut w: phys.World, mut hero: phys.Character, go: math.Vec3, jump: bool) needs { std.tasks.Tasks } {
    hero.step(mut w, phys.Walk { go, jump })  // characters first, then the world
    w.step()  // exactly 60 times a second
}
```

### vehicle: cars, karts, boats, aircraft, tanks
No physics engine needed; it returns a force and torque if you have one.
```blood
fn drive(mut car: vehicle.Car, mut body: vehicle.Body, i: app.Input, land: geo.Heights) {
    let d = vehicle.Drive { throttle: if i.held(app.KEY_W) { 1.0 } else { 0.0 }, brake: if i.held(app.KEY_S) { 1.0 } else { 0.0 }, steer: i.axis(app.KEY_A, app.KEY_D) }
    car.step(mut body, d, vehicle.TICK) { from, dir, max => land.ray(from, dir, max) }
}  // vehicle.Car.new(vehicle.rally_car()), car.desc.body(position, heading)
```

### voxel: worlds of blocks to dig, build and blow up
In a kit game `kit.Voxels` does everything (`games/start_blocks`); this is the bare package. Words for land: `voxel.known_words()`; forms for buildings: engine/voxel/README.md.
```blood
fn diggings(at: math.Vec3) -> voxel.Map needs { std.tasks.Tasks } fails { voxel.Bad } {
    let m = voxel.Map.new(voxel.MapDesc { recipe: .Some(voxel.describe("green hills with caves and a lake", 3).0), burden: 1.0, fires: 150, flow: 40 })  // weight counts, wood burns, water runs
    let _ = m.follow(at, 6, 1000)  // every tick with 1: a column at a time
    let _ = m.sketch("box brick at=0,0,0 size=8,4,6 hollow=1\nbox air at=3,1,-0.5 size=2,2,2", at)?
    let _ = m.dig(at, 3.0, 9.0)  // metres, hardest block it takes in the middle; stone is 4
    m.tick()  // every tick; m.news: what creaks, snaps, goes off
    let _ = m.chip(m.cell_at(at), 1.0)  // one blow of a pick: cracks first, then breaks
    for p in m.loose() { let _ = p.kilograms }  // what nothing holds now, out of the map
    m
}
```

### ruin: buildings that break, bear their weight and come down
```blood
fn cottage(mut w: phys.World, mut b: gfx.Batch) -> (ruin.Ruins, ruin.View, u32) needs { rhi.Host } fails { ruin.Bad } {
    let r = ruin.Ruins.new(mut w, ruin.Options {})
    let plan = ruin.build("room stone from 0 0 to 5 4 high 2.4 thick 0.4\ndoor south at 2 wide 1 high 2")?  // or ruin.COTTAGE; ruin.help() lists the words
    let id = r.add(mut w, plan, math.Vec3.ZERO, math.Quat.IDENTITY)?
    let view = ruin.View.new([plan], id, [])  // what draws it, with the chips of what breaks
    let model = b.add(view.model())
    (r, view, model)
}
fn cottage_tick(mut r: ruin.Ruins, mut w: phys.World, mut b: gfx.Batch, mut view: ruin.View, model: u32, shot: math.Vec3, dir: math.Vec3) needs { std.tasks.Tasks, rhi.Host } {
    let _ = r.hit(mut w, shot, dir, 60000.0)  // joules; heavy bodies break it by themselves
    r.step(mut w)  // instead of w.step(); then r.events for dust and sound, r.changed for nav
    for f in view.update(r) { b.remesh(model, f.mesh, view.rubble[f.look], f.from, f.from_idx) }
    b.push_skinned(model, math.Mat4.IDENTITY, view.joints(r, w, 1.0))
}
```

A kit game takes `kit.Wrecks`: materials, dust, noise, and `wrecks.house(mut k, mut w, town.House { kind: "inn" }, pos, yaw)?` for any generated house. A scene file says it in a word: `building kind=house style=brick breaks=yes`; then `level.blast(at, 4.0, 2000000.0)`, `level.hit(at, dir, 1000.0)`, `level.ignite(at, 0.5)`, `level.douse(at, 2.5)`.

### cloth: flags, ropes, soft bodies, things that shatter
```blood
fn flag(at: math.Vec3) -> cloth.World {
    let w = cloth.World { air: cloth.Air { wind: math.Vec3.new(7.0, 0.0, 1.0), gust: 0.4 } }
    let f = cloth.Body.grid(cloth.Sheet { w: 2.4, h: 1.5, at }, cloth.FLAG)
    f.pin_where { p => p.x < at.x + 0.01 }
    w.add(move f)
    w
}  // w.tick(colliders) each step; draw with cloth's `drape`
```

### fluid: liquid, sand, smoke, fire, fur
```blood
fn honey(f: gfx.Frame, solids: fluid.Solids) -> fluid.Liquid needs { rhi.Host } {
    let pool = fluid.Liquid.new(f, solids, fluid.LiquidDesc { matter: fluid.Matter.honey(), cell: 0.02 })
    pool.emitters = [fluid.Source { pos: math.Vec3.new(0.0, 1.0, 0.0), size: math.Vec3.splat(0.05), vel: math.Vec3.new(0.0, -1.0, 0.0), rate: 0.005 }]
    pool
}
```
