# hires-cast staging

Higher-precision character and weapon staging for the cyberpunk wasteland Soulslike.
Download and stage only. `view/walk` and `view/assets/souls-cast` were not edited.
The live cast remains Quaternius Adventurer, Punk, Witch, Soldier, Claymore, and Axe.

Direct-connect rule for the 2026-12-31 afternoon pass: proxy variables were cleared, and every probe and download used `curl.exe --noproxy "*"`.

## Direct speed probe

Measured 2026-12-31 with `curl.exe --noproxy "*"`. Prefer hosts above 200 KB/s.

| host | sample | result | speed |
| --- | --- | --- | --- |
| `cdn.jsdelivr.net` Rocketbox TGA | 12.0 MB | HTTP 200 | 750 KB/s |
| `cdn.jsdelivr.net` KayKit Knight.glb | 3.5 MB | HTTP 200 | 642 KB/s |
| `cdn.jsdelivr.net` humanoid animation GLB | 1.6 MB | HTTP 200 | 1476 KB/s |
| `quaternius.com` home | 83 KB | HTTP 200 | 146 KB/s |
| `opengameart.org` small zip | 0.4 MB in 12 s | HTTP 200 | 32 KB/s |
| `static.poly.pizza` GLB | 47 KB | HTTP 200 | 50 KB/s |
| `api.github.com` | 7 KB | HTTP 200 | 15 KB/s |
| `raw.githubusercontent.com` | 1 KB | HTTP 200 | 2 KB/s |
| `nasa3d.arc.nasa.gov` | 393 KB | HTTP 200 | 121 KB/s |
| `kenney.nl` | 12 KB | HTTP 200 | 11 KB/s |
| `3d.si.edu` | error page | HTTP 403 | not used |
| `quaternius.itch.io` | none | timeout | not used |
| `drive.google.com` Quaternius men folder | none | timeout | not used |
| `3dmodelscc0.itch.io` melee pack | none | timeout | not used |

OpenGameArt stayed below 200 KB/s, so this pass did not download more large OpenGameArt zips.
Poly Pizza stayed below 200 KB/s, and the earlier CC0 sword GLB was only 47 KB, so no new Poly Pizza files were kept.
KayKit on jsDelivr was fast, but those packs are already staged and are not higher precision than Rocketbox.

## Packs

| folder | what | license | rig | game-ready notes |
| --- | --- | --- | --- | --- |
| `microsoft-rocketbox/` | Male/Female Adult 01 and 02; Military Male/Female 01 and 02 | MIT | rigged FBX, Bip01 | 2048 TGA. Male_Adult_01 and Male_Adult_02 textures now bind |
| `adopt/` | maps, adopt logs, exported GLB | MIT, from Rocketbox | adopted Bones joints | `rocketbox-male-adult-01.glb`, `rocketbox-male-adult-02.glb` |
| `cc0-humanoid-animations/` | 40 humanoid clips | CC0 | skinned GLB, 19 joints | walk, run, idle, guard. No fingers. Not a body replacement |
| `oga-heavy-greatsword/` | Heavy Sword | CC0 | static | `Heavy Sword.glb` holds the mesh and 2048 colour, normal, ORM maps |
| `oga-uplon-scifi-sword/` | Uplon sci-fi sword | CC0 | static FBX and OBJ | original maps 4096; use `textures-2048/` |
| `oga-skull-claymore/` | Skull Claymore | CC-BY, rehket | static FBX | 2048 maps, but mesh is `claymore_low.fbx` |
| `oga-short-sword/` | Short Sword | CC0 | static FBX | 1024 maps, small FBX |
| `oga-battle-axe/` | Battle Axe | CC-BY, wind-astella | blend only | 2048 maps. No FBX, OBJ, or GLB on disk |
| `oga-female-character/` | Female character | CC0 | OBJ, no rig found | 3077 verts, 2048 body map |
| `oga-greatsword-tbbk/` | Greatsword | CC0 | static OBJ | 261 faces, still low-poly |
| `oga-knights-trust-longsword/` | Knight's Trust longsword | CC0 | blend only | needs conversion |
| `oga-armored-knight/` | armored knight | CC-BY 3.0, piacenti | blend only | 71 MB blend. Needs conversion |

## Rocketbox texture bind

Bones `depends_any` keeps an FBX sidecar only when the name has at most two `..` folders.
The original Rocketbox files name `..\..\..\..\..\temp\Humans\with_opacity_version\m00N\textures\...`.
That path has five `..` folders, so `character.exe` never opened the TGA files.

This pass kept the original FBX as `Male_Adult_01.fbx.orig` and `Male_Adult_02.fbx.orig`.
The live FBX RelativeFilename strings now start with `/`, same length, so Bones keeps only the file name.
The seven TGA maps sit beside each FBX and also in `Export/Textures/`.

`C:\World\bones-games-engine\build\character.exe` then bound five 2048 pictures on each body:
three colour maps and two relief maps. Specular TGA files are present; adopt did not list them as pictures.

## Native adopt

`bones character adopt` was not run.

`C:\World\bones-games-engine\build\character.exe` adopted:

- `Male_Adult_01.fbx`: 1.825 m, 85 joints, 7440 tris. Textures bound. Log `adopt/rocketbox-male-adult-01.adopt.txt`
- `Male_Adult_02.fbx`: 1.824 m, 85 joints, 7312 tris. Textures bound. Log `adopt/rocketbox-male-adult-02.adopt.txt`
- maps: `adopt/rocketbox-male-adult-01.map`, `adopt/rocketbox-male-adult-02.map`
- both mapped pelvis, spine, chest, neck, head, jaw, fingers, toes, eyes
- exported GLB: `adopt/rocketbox-male-adult-01.glb` 22.4 MB, `adopt/rocketbox-male-adult-02.glb` 22.7 MB
- re-adopt of `rocketbox-male-adult-02.glb`: same 1.824 m, 85 joints, 7312 tris, five 2048 pictures

## Heavy Sword

`Heavy Sword.fbx` has UVs and one material, and names no texture files.
Native `assets_tool.exe convert` wrote the mesh GLB. `pack-glb.mjs` then embedded:

- `Textures/Heavy Sword.png` as colour
- `Textures/Heavy Sword_NRM.png` as relief
- `Textures/Heavy Sword_ORM.png` as occlusion, roughness, metal

`Heavy Sword_ORM.png` is 2048: AO in red, roughness 176 in green, metal from `Heavy Sword_MET.png` in blue.
There is no roughness map in the pack, so green is the constant from the FBX roughness factor.

`assets_tool info` on `Heavy Sword.glb`: 2338 tris, 1 mesh, 3 textures at 2048, size 4.09 x 24.09 x 1.06 m.
Native `character.exe` loaded the same GLB and listed colour, relief, and ORM pictures. Adopt then stopped because a sword has no skeleton.

The mesh is still in the FBX unit: 24.09 m tall, lowest point 3.67 m below y=0.
Walk already scales Claymore by `CLAYMORE_WANT / CLAYMORE_TALL`. A later swap must set `CLAYMORE_TALL` to the Heavy Sword height.

Axe stays blend-only. `oga-battle-axe` still has `Ax.blend` and maps, and no ready mesh.

## Failed or skipped

| host | result |
| --- | --- |
| OpenGameArt large zips | skipped this pass. Direct speed 32 KB/s |
| Poly Pizza | skipped this pass. Direct speed 50 KB/s, and sampled sword was low-poly |
| Quaternius itch and Google Drive | itch timeout, Drive timeout. Pack pages themselves loaded |
| Sketchfab download API | earlier HTTP 401. Not retried |
| Smithsonian | site HTTP 403. Search API answered, but `sword` returned Andrew Jackson, not a weapon |
| NASA 3D | home page loaded at 121 KB/s. No character or weapon pack relevant to this cast |
| Kenney | home page 11 KB/s. Existing Kenney characters are not higher precision |
| `BoQsc/cc0-melee-weapons-pack-glb` | CC0 repo has no weapon meshes. Source pack is on itch, which timed out |
| Mixamo | skipped, not CC0 |
| blend-only files | kept, not converted. No Blender install |
| `.7z` packs | still not extracted. No 7-Zip |

## Later replacements

Walk still loads `souls-cast/Adventurer.glb` with `souls-cast/quaternius.map`, and `souls-cast/Claymore.glb`.
This pass did not copy anything into `souls-cast` or edit `view/walk`.

Adventurer swap, later:

- Prefer `adopt/rocketbox-male-adult-02.glb`. Joints are already Bones names. Height 1.824 m. Five 2048 maps are inside the GLB.
- Or load the patched `Male_Adult_02.fbx` with the TGA files beside it, and `adopt/rocketbox-male-adult-02.map`.
- Mark `m003_body` and `m003_head` as skin in that map if the walk look should keep living skin.
- Copy the chosen file into the walk asset folder, change the `wear_souls` path, then run a native walk test.
- `Male_Adult_01` is the other adult male. Female_Adult_02 is still unbound. Military_Male_02 and Military_Female_02 can stand in for Soldier after the same path fix.

Claymore swap, later:

- Load `oga-heavy-greatsword/Heavy Sword.glb` with `load_blade`. The 2048 maps are inside the file.
- Set `CLAYMORE_TALL` to 24.09, keep `CLAYMORE_WANT` at the held length the slice wants, and remeasure grip because the origin is not at the handle.
- The live Claymore file is 6.59 m tall and uses `CLAYMORE_TALL = 6.27`.

Axe: `oga-battle-axe` after the blend is converted. No ready axe mesh is on disk.

Motion: `cc0-humanoid-animations/humanoid_all_motions.glb` can supply walk, run, and idle if retargeted. It does not replace the body mesh.
