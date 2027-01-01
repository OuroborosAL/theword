# Making things from text

Models, land, towns, surfaces, effects, sounds and shots are text. The loop is always: **describe → look → refine → look**, and with a reference picture **compare** as well.
`describe` turns words into a first version by fixed rules, not by a language model: it says which words it understood. You then improve the text it wrote.

Build a program once, then use it as a tool: `tools/blood build model_demo.main -o build/model_demo`. The names are `model_demo terrain_demo town_demo vfx_demo`. Sounds, shots and moves are commands of `tools/bones`.

| Thing | From words | Text you edit | Look | Compare with a reference |
| --- | --- | --- | --- | --- |
| Model | write the recipe yourself | recipe | `model_demo look` | `model_demo compare` |
| Finely detailed figure, ship, building | write the text yourself | parts and plates | `sculpt look` | |
| Land | `terrain.Recipe.describe` | `r.print()` | `MAP=out.png` | |
| Planets, rings, nebulae | write the lines yourself | blocks of a scene, or `k.space("…")` | a screenshot | |
| Town | `town.Town.describe` | `r.text()` | a screenshot | |
| Surface | `mat.Material.describe`, `.refine` | `m.recipe()` | a screenshot | |
| Effect | `VFX_DO=describe`, `refine` | `.vfx` file | contact sheet | `VFX_DO=compare`, `fit` |
| Sound | `mixer.Sfx.describe` | code | spectrogram and words | |
| Shot | `seq.RigDesc.parse` | film words | film sheet | |

**Look in the library first.** `library/` holds 97 models (ten of them, `lowpoly_*`, are a set with few flat faces), 70 materials, 46 effects and 124 sounds, all small text that you may change after copying:

```sh
tools/bones assets search "rain sound"        # plain words; a kind in them keeps to that kind
tools/bones assets show crate                 # size, triangles, a picture, and how to use it
tools/bones assets use crate my_game          # copies it into games/my_game/assets and prints the lines for the scene file and the code
tools/bones assets sheet models               # all of a kind in one picture
```

`tools/bones model`, `mat`, `sound`, `vfx`, `terrain`, `town`, `scene` and `seq` make things without a game: words in, a picture and a report out. `tools/bones guide TOPIC` shows each loop.

## Models

```sh
build/model_demo guide                        # the language on one page; topics, one or several with commas: recipes shapes changes place materials prints blobs rig drawing quality example variants ink promises
build/model_demo look stool.txt               # checks it and writes build/look.png: four or more sides
build/model_demo look stool.txt out.png size=2   # with a parameter changed
build/model_demo compare stool.txt photo.png  # says where the picture differs, in words
build/model_demo print stool.txt              # the recipe as the parser understood it
```
```
model stool
seat: cylinder 0.2 0.04 at=(0,0.5,0) round=0.012 mat=oak
ring i 3 r=0.13
  leg: cylinder 0.018 from=(0,0,0) to=(-0.03,0.49,0) mat=walnut
```
Several recipes with one body: put it as a `shape` with its params into a file of its own, and write `use parts/crest.txt`, `param value=3 field=red`, `it: crest` (`bones model guide use`; never copy the text). `use barrel` brings a library model as a shape. `bones model params FILE` lists what `--with` can set: numbers, words, colours, texts in quotes. Drawings `use` each other the same way: `use parts/frame.draw`, `back: frame title="Lion"` (`bones sprite guide use`).

What you were asked for you can write into the recipe: `must model.height < 2`, `must leg on ground`, `must gap(lid,box) > 0.002`, `must open clear`. `look` and `check` tell what is broken and by how much (`guide promises`).
See inside with `look --cut x` (or `y=0.4`), see a clip with `look --clip open`, one moment of it with `--clip "open 0.8"`.

For an icon, a sprite or a page: `tools/bones model view stool.txt --transparent --out build/stool.png` writes the model alone as RGBA, without ground, backdrop and shadow.
For a drawn look: `tools/bones model view stool.txt --ink "steps=3 line=3 inner=1.5"`, or `--ink paper` for layers of paper; widths are in pixels of the picture, so give its `--size`. `guide ink` has the rest.

With few faces: `style art=low-poly` builds a recipe in few flat faces and one material; `tools/bones model lods FILE` and `export --lods` build its far levels anew from the recipe, whole and coarser, instead of thinning them out (`far` in a recipe is 0 near by, 1 and 2 far off: `if far<2`). `color=[brown,green]` runs a colour up a part, `paint=(top,white)` colours the faces that look up; neither costs a material. `look` shows the model at 40 pixels, the size of play. The rule of such a set on one page: `tools/bones model guide lowpoly`.

Cards, boards, signs and labels carry your own pictures: `card: box (0.063,0.001,0.088) mat=ivory print=cards.json#king face=top print=back.png face=bottom`. Read `guide prints`: it tells which way is up on each side. Look with `--view above`, where north is up. The picture is stretched to the side; `uv=whole` or `uv=fill` keeps its shape.

`look` also checks: `sound: closed, facing out, nothing floating, no flicker`, or each fault with its line and what to add to `at=`, and names the parts with the most triangles; `--lods 0.4,0.15` lists every part in every level of detail and the bytes of its textures. While you try things out, `--draft` gives a rougher picture in half the time; `--large` gives 1680 instead of 1120 pixels, for small detail. When small round parts are the heaviest, `look` names a line such as `style curve=0.002`: every round shape then gets the sides that its size needs. Rims, rings and inlays that break in a coarse level get the mark `keep` on their line. Metres and degrees, +Y up, front is -Z. Read `guide example` before the first model. Work in this order:
big shapes and proportions, silhouette from every side, second shapes, edges and materials, small detail. Look after each. 31 finished recipes are in `games/model_demo/assets`.

The entries of a `loft` are `(place along axis, width, height, lift, square)`, not points in space; `pipe` follows points. A mistake is answered with its line and a way out. Look at the picture after every new part.

## Fine detail: sculpts
`tools/bones sculpt guide` is the one page: a text of parts and plates becomes a light mesh with one set of painted maps (colour, relief, roughness, metal, glow) and, for a figure, a skeleton with stances. Good for what is looked at closely: armour on a body, a ship, a gate, a rock, bones. Not for everyday things, which `model` builds in a moment where this takes seconds, and not for faces: it dresses the body that `character` makes.
```sh
tools/bones sculpt list                                 # twelve examples in library/sculpts
tools/bones sculpt look FILE                            # eight pictures, and what a player would see that is wrong, with its line and the cure
tools/bones sculpt export FILE --save build/x.glb       # three levels of detail; --piece helmet: one piece of armour, for others to wear
```
A game takes the finished `.glb` (`model file=x.glb` in a scene) and does not name the package.

## Land

```sh
BONES_HEADLESS=1 LAND="alpine valley with a lake and snowy peaks" MAP=build/map.png PRINT=1 build/terrain_demo
```
Prints the recipe and draws a relief map. Edit the printed text, then `RECIPE=file`. `SAMPLES=512` builds faster while you try things.

## Planets
In a scene, under `sky look=space`: `planet earthlike seed=4 radius=300 clouds=0.5 air #6fa8ff night_lights`, `planet gas bands=9 storm`, `rings`, `moon craters orbit=700`, `asteroids belt n=400`, `nebula #a8506a #5a98b8 dense=0.6`, `stars milky_way`; nine worlds by name (`mars`, `saturn`). From code the same lines in `k.space("…")`. All from a seed, in browsers too. `tools/bones guide space` tells the way.

## Surfaces

The 66 ready names are listed in `engine/mat/README.md`; `describe` reads the same words. That file also has the inputs, outputs and helpers of a surface shader. Never make shaders from text that came from a player, a graft or a room.

## Towns

```sh
BONES_HEADLESS=1 RECIPE="river village with a chapel" BONES_ASSETS=games/town_demo/assets BONES_FRAMES=30 BONES_SHOT=build/town.png build/town_demo
```

## Effects

```sh
export BONES_HEADLESS=1 BONES_SIZE=480x270
VFX_DO=describe VFX_SAY="blue ice explosion with lingering mist" build/vfx_demo      # writes a .vfx file and a contact sheet
VFX_DO=refine VFX=explosion VFX_SAY="slower, more sparks, warmer" build/vfx_demo
VFX_DO=review VFX=fire build/vfx_demo                                                # sheet, timing, colours, coverage in numbers
VFX_DO=compare VFX=fire VFX_REF=reference.png build/vfx_demo                         # differences in words, and a sentence to refine with
```
For a reference, `VFX_DO=fit VFX_REF=…` searches for settings first (2 to 2.5 minutes), then `refine` what is left.

## Sounds

```sh
tools/bones sound render "heavy wooden door slams" --save build/door.wav      # a report and a spectrogram; --save door.sfx keeps the recipe
tools/bones sound analyse some.wav                              # describes a file in words and numbers
```
You cannot hear it: read the description (length, loudness, brightness, attack) and look at the spectrogram. Ask the user to listen before you call a sound finished.

## Shots

```sh
tools/bones seq sheet games/my_game/assets/intro.film --times 0.5,2,4 --out build/film.png
tools/bones seq critic games/my_game/assets/intro.film          # what is wrong with the shots and how to mend it
```
One picture with many moments. `engine/seq/README.md` lists the film words (`orbit`, `dolly`, `push in`, `cut`, lens lengths, focus).

## Animation

```sh
tools/bones character film ranger --move walk --out build/walk.png
```
Judge a walk by the sheet, not by one frame: feet planted, weight over the standing leg, no knee bending backwards.

## Two at one screen, with gamepads

```sh
tools/bones new my_party --kind split
tools/bones screenshot my_party --play "pad2 A 0.2s, wait 1s" --out build/party.png
tools/bones playtest my_party --pad
```
Open the picture: two halves. The tool has pressed Play already and is the first player, with the keys and the first gamepad; `pad2 A` is a friend who joins with another one. The playtest says `PASS`, `played on a gamepad`, `gamepad 7/7 work`; the crown is won only with `CALM=1`, which it tries by itself.
- **Two and no more**: `players: 2` in `kit.KitDesc`, in `my_party.blood`. The game may keep its lists for four; seats that nobody holds stay empty.
- **Who has which hands**: whoever chooses Play is the first player, and keeps what they chose it with. So one gamepad is enough for two: one starts with the keyboard, the other presses A. A or Start on a further gamepad joins too. Enter shares the keyboard: W A S D for one, the arrows for the other. Holding Back for 0.8 s leaves; at the keyboard Tab on the left half, Backspace on the right half or with all of it. A pad that goes away pauses the game for all.
- **In code**: `for p in g.k.players() { g.k.turn_to(p) … }`; from there on `move_world`, `actions`, `follow` and `rumble` are those of player `p`. What each sees lies between `g.k.hud(p)` and `g.k.hud_end()`.
  The rules, without window or graphics, are in `rules.blood`, the world in `assets/hill.scene`.
- **Words for a button** come from `k.keys("jump")`, never "A": pads have other signs. `k.shake("hit", 1.0)` shakes the hand of the player turned to.
- **Script**: `pad A`, `stick left 0,1 2s` are the first gamepad, `pad2` to `pad4` and `stick2` to `stick4` the others.
- The smallest whole game is "Two to four players at one screen" in `docs/RECIPES.md`; views, monitors, mirrors and maps are in `engine/kit/MORE.md`; pads in `docs/CONTROLLERS.md`. No real pad has been tried yet: ask your user to.

## A 2D game from your user's own files

Read: `.png .webp .jpg .gif .bmp .qoi`, `.aseprite`, packed sheets as `.json` or `.atlas`, Tiled maps as `.tmx` or `.tmj`. Not oblique maps. One picture is at most 2046 x 2046.

**1. Copy the game that is made of files**, and look that it plays:
```sh
cp -r games/show_sprites games/my_post
mv games/my_post/show_sprites.blood games/my_post/my_post.blood
perl -pi -e 's/show_sprites(?!_art)/my_post/g' games/my_post/*.blood
tools/bones check
tools/bones screenshot my_post --play "press Enter, wait 0.5s, hold D 0.8s" --out build/post.png
```
**2. Look at the user's file before writing code.** A plain sheet says the size of its pictures in its name, such as `knight_32x48.png`, and needs a transparent background: a filled one shows as a box round the figure.
```sh
cp FOLDER/knight_32x48.png games/my_post/assets/      # wherever the user keeps it
tools/bones sprite show games/my_post/assets/knight_32x48.png --out build/knight.png
```
**3. Name its moves.** In `.aseprite` files the tags are the moves. For a plain sheet write `games/my_post/assets/knight.clips`; this game asks for `idle`, `run`, `jump`, `fall` and `strike`, and listens for the events `step` and `hit`. Pictures count from 0, events from 0 within their move:
```
picture knight_32x48.png
grid 32x48
pivot 0.5 1
idle 0-1 2 fps
run 2-7 12 fps step@1 step@4
jump 3 1 fps
fall 5 1 fps
strike 0-3 12 fps once next=idle hit@2
```
**4. Take it**: in `my_post.blood` replace `hero.aseprite` in `Files.ask` by `knight.clips`. The body that meets walls is `sprite.Walker { … w: 12.0, h: 34.0 }`, in pixels; make it fit the new figure.
```sh
tools/bones sprite check my_post
tools/bones playtest my_post
```
The level is `village.tmx`: `solid` and `plank` are custom properties of its tiles, `start`, `letter`, `goal`, `fox` and `toad` are classes of objects. More: `docs/uses/games-in-2d.md`, "Your own pictures and maps", and `engine/art/README.md`.
Boxes in a file, called slices: `blow` is where the strike reaches, `lantern` where the light hangs. Without them the strike hits nobody and no light is carried.
