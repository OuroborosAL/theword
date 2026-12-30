# probe

Native Windows probe: can a Bones kit game load external place models for the two viewer settings **dark-fantasy** and **wasteland**.

Local copies sit in `view/assets/packs/found/models/`. This probe copies:

- `knight.fbx` and `knight.png` for dark-fantasy (Bones MIT FBX)
- `alien.glb` for wasteland (Kenney CC0). No better local wasteland mesh was found.

## How external models load

1. Put the file in the game `assets` folder. An FBX that names a picture needs that picture beside it.
2. Name it in the scene: `model file=knight.fbx` or `model file=alien.glb`.
3. `kit.Level.open` / `level.follow` reads the bytes, `gltf.read_any`, turns the model (`gltf.turn`), and draws it.
4. `level.model("knight.fbx")` is the batch id after the level stands.

Runtime code can also use `asset.Store.load` then `k.batch.add(model)`. Scene files stay inside assets.

A game may live outside the engine folder. `tools/bones` of the engine builds it through a cache workspace.

## Build (Windows native)

```powershell
$env:Path = "C:\Users\12257\.blood\toolchains\v0.0.26\bin;C:\msys64\ucrt64\bin;$env:Path"
$env:BLOOD_CC = "C:\msys64\ucrt64\bin\clang.exe"
$env:BLOOD_STD_STORE = "C:\Users\12257\.blood\toolchains\v0.0.26\share\blood\std-store"
cd C:\World\theword-git\view\probe
node C:\World\bones-games-engine\tools\bones check probe
node C:\World\bones-games-engine\tools\bones build probe
```

Copy `SDL3.dll` beside the exe. Shot:

```powershell
$env:BONES_HEADLESS = "1"
$env:BONES_FRAMES = "90"
$env:BONES_SHOT = "C:\World\theword-git\view\probe\build\probe.png"
$env:BONES_ASSETS = "C:\World\theword-git\view\probe\assets"
.\build\probe.exe
```

Last native run: `probe: knight.fbx loaded` and `probe: both place models loaded`. Shot: `build/probe.png`.

