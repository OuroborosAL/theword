# Light, water, mist, glow, and shaders of your own

What the engine draws by itself, and the line that asks for it. All of it also works in browsers without WebGPU, through WebGL2 on the graphics card.

**In the scene file** (`assets/world.scene`; save it while the game runs):

```
entity air
  sky look=moonlit                                            // hour and weather in one word; this one is a night that one can play in
entity sea at=0,0.7,-70
  water size=600,130 waves=0.12                               // from about 100 m on both sides a sea with swell and surf; it mirrors sky, sun, moon and lamps
entity lamp at=2,0,2
  mesh sphere size=0.5,0.5,0.5 offset=0,1.6,0 color=#ffb050 glow=12     // glows, and the picture blooms round it
  light offset=0,1.6,0 power=60 color=#ffb050                 // lights what is near, with shadows; with fog a halo hangs in the air
entity ground
  cover meadow                                                // grass and flowers that bend in the wind and round whoever walks there
```

**In code**, where `kit.Kit.open` is called; the air may also change while one plays, with `k.air_now`:

```blood
/// Mist that lies over the land and catches the light of lamps and of a low sun.
fn misty() -> kit.KitDesc { kit.KitDesc { title: "Mist", weather: sky.Weather { fog: 0.02, ..sky.Weather.MIST } } }
```

Looks in one name: `fair spring golden_hour dawn blue_hour moonlit night misty_night dark_night overcast rain rainy_dusk storm snowfall winter mist autumn tropical desert dust noir`; in code `KitDesc.look`, or `k.wear(…)` while it runs. An hour of your own: `sun azimuth=180 height=-15`, below 0 with stars and a full moon. Unlit places stay readable by night unless `sky black=1` says otherwise. [engine/sky](../../../engine/sky/README.md). Rain, fire, sparks and smoke are particles: `k.effect("hit", "small burst of golden sparks")`. A sea that carries boats: `engine/water`, as in `start_boat`.

## The whole game in an art style
`style art=cel line=3` in the entity `air`, or `k.draw_as("watercolour")` in code: 24 looks and 7 cameras, listed by `tools/bones style list --what looks` and `--what cameras`. Try one without changing the game: `tools/bones screenshot my_game --env BONES_STYLE=pencil`. [engine/style](../../../engine/style/README.md) says what each loses.

## Edges that crawl or flicker
`KitDesc.taa: true` calms them in motion. `one_sample: true` beside it makes that cheaper on a weak card; thin bright lines then flicker more while the camera turns.

## A shader over the whole picture

```blood
/// The world loses its colour towards the edges. `params` comes from `set_effect`; `depth_at(uv)` is the distance in metres, `src_at(uv)` the picture.
const FADE: str = """
    fn effect(uv: vec2f, color: vec3f) -> vec3f {
      let grey = vec3f(dot(color, vec3f(0.3, 0.6, 0.1)));
      return mix(color, grey, params.x * smoothstep(0.1, 0.5, distance(uv, vec2f(0.5))));
    }
    """
/// Once, after `ready`. `false`: on the finished colours; `true`: on linear light, before bloom.
fn fade(mut k: kit.Kit) -> u32 needs { rhi.Host } { k.frame.add_effect(FADE, false) }
/// In each picture, before `k.show()`: how strong.
fn faded(mut k: kit.Kit, id: u32, much: f32) needs { rhi.Host } { k.frame.set_effect(id, much > 0.0, math.Vec4.new(much, 0.0, 0.0, 0.0)) }
```

## A surface of your own

It is lit, shadowed and fogged like everything else. What it may read and call: [engine/mat](../../../engine/mat/README.md#writing-a-surface-shader); `fn displace` moves the corners, for flags and jelly.

```blood
const PULSE: str = """
    fn surface(in: SurfaceIn) -> Look {
      var s = look(vec3f(0.05, 0.07, 0.10), in.normal, 0.3, 0.0);
      let ring = fract(in.local.y * 3.0 - in.time * 0.5);
      s.emissive = vec3f(0.2, 0.9, 1.0) * 6.0 * smoothstep(0.8, 1.0, ring);
      return s;
    }
    """
struct Orb { paint: mat.Painter, ball: u32, skin: u32 }
fn Orb.new(k: kit.Kit) -> Orb needs { rhi.Host, plat.Plat } {
    let paint = mat.Painter.new(k.frame)
    let s = paint.shader("pulse", PULSE)
    if !paint.problem(s).is_empty() { app.log(paint.problem(s)) }       // what is wrong, with its line
    Orb { ball: paint.mesh(geo.sphere(0.5, 48)), skin: paint.custom(s, .None), paint }
}
/// In the place of `k.show()`: the same picture with things of your own in it.
fn Orb.show(mut o: Orb, mut k: kit.Kit, at: math.Vec3) needs { rhi.Host, plat.Plat } {
    o.paint.clear()
    o.paint.push(o.ball, o.skin, math.Mat4.from_translation(at))
    let c = k.open_scene()
    o.paint.upload()
    for v in k.frame.shadows() {
        k.frame.begin_shadow(mut c, v)
        k.cast(mut c)
        o.paint.cast(mut c)
        c.end()
    }
    k.solids(mut c)
    o.paint.draw(mut c)
    k.clear_things(mut c)                                               // sky and clouds; what you draw after it may read the finished scene
    k.close_scene(mut c)
}
```

Never make a shader from text that came from a player. Compute shaders of your own are possible too (`rhi.compute`), but browsers without WebGPU have none: ask `rhi.caps().compute` first.
