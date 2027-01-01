# Viewer asset attribution

Files below were downloaded for the Windows native viewer. Each pack keeps its license text beside the files.

## Font

| File | Source URL | Author | License |
|---|---|---|---|
| `fonts/zh.ttf` | https://fonts.gstatic.com/s/notosanssc/v41/k3kCo84MPvpLmixcA63oeAL7Iqp5IZJF9bmaG9_FnYw.ttf (Noto Sans SC Regular, from Google Fonts CSS `https://fonts.googleapis.com/css2?family=Noto+Sans+SC:wght@400`) | Adobe / Google Noto Project | SIL Open Font License 1.1 |
| `fonts/OFL.txt` | https://cdn.jsdelivr.net/gh/google/fonts@main/ofl/notosanssc/OFL.txt | Adobe | SIL Open Font License 1.1 |
| `licenses/OFL-NotoSansSC.txt` | same OFL text as `fonts/OFL.txt` | Adobe | SIL Open Font License 1.1 |

This replaces the previous `fonts/zh.ttf`, which was a copy of Windows SimHei / 黑体.

The full Regular TTF is 10,540,644 bytes. A GB2312 subset was made in a temp folder, but it was not installed: the OFL file names Reserved Font Name `Source`, and a modified font must not keep that name.

## Models

Kenney packs are CC0 1.0. Credit is not required; Kenney asks that `Kenney` or `www.kenney.nl` be named when convenient.

GLB files originally pointed at sidecar PNGs (`Textures/colormap.png` or `Textures/texture-*.png`). Those pictures were copied into each GLB so the model is one file. The original PNG files remain beside the packs.

| File | Source URL | Author | License |
|---|---|---|---|
| `models/kenney-fantasy-town-kit/stall.glb` | pack: https://opengameart.org/sites/default/files/kenney_fantasy-town-kit_2.0.zip (Kenney page https://kenney.nl/assets/fantasy-town-kit) | Kenney | CC0 1.0 |
| `models/kenney-fantasy-town-kit/stall-red.glb` | same Fantasy Town Kit 2.0 zip | Kenney | CC0 1.0 |
| `models/kenney-fantasy-town-kit/cart.glb` | same Fantasy Town Kit 2.0 zip | Kenney | CC0 1.0 |
| `models/kenney-fantasy-town-kit/Textures/colormap.png` | same Fantasy Town Kit 2.0 zip | Kenney | CC0 1.0 |
| `models/kenney-fantasy-town-kit/License.txt` | same Fantasy Town Kit 2.0 zip | Kenney | CC0 1.0 |
| `models/kenney-fantasy-town-kit/CC0-1.0.txt` | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt | Creative Commons | CC0 1.0 legal code |
| `models/kenney-pirate-kit/structure.glb` | pack: https://opengameart.org/sites/default/files/kenney_pirate-kit_2.1.zip (Kenney page https://kenney.nl/assets/pirate-kit) | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/structure-platform-dock.glb` | same Pirate Kit 2.1 zip | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/boat-row-small.glb` | same Pirate Kit 2.1 zip | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/ship-small.glb` | same Pirate Kit 2.1 zip | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/Textures/colormap.png` | same Pirate Kit 2.1 zip | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/License.txt` | same Pirate Kit 2.1 zip | Kenney | CC0 1.0 |
| `models/kenney-pirate-kit/CC0-1.0.txt` | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt | Creative Commons | CC0 1.0 legal code |
| `models/kenney-watercraft-kit/boat-fishing-small.glb` | Kenney download API for https://kenney.nl/assets/watercraft-kit | Kenney | CC0 1.0 |
| `models/kenney-watercraft-kit/boat-row-small.glb` | same Watercraft Kit download | Kenney | CC0 1.0 |
| `models/kenney-watercraft-kit/Textures/colormap.png` | same Watercraft Kit download | Kenney | CC0 1.0 |
| `models/kenney-watercraft-kit/License.txt` | same Watercraft Kit download | Kenney | CC0 1.0 |
| `models/kenney-watercraft-kit/CC0-1.0.txt` | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt | Creative Commons | CC0 1.0 legal code |
| `models/kenney-blocky-characters/character-a.glb` | Kenney download API for https://kenney.nl/assets/blocky-characters | Kenney | CC0 1.0 |
| `models/kenney-blocky-characters/character-b.glb` | same Blocky Characters download | Kenney | CC0 1.0 |
| `models/kenney-blocky-characters/Textures/texture-a.png` | same Blocky Characters download | Kenney | CC0 1.0 |
| `models/kenney-blocky-characters/Textures/texture-b.png` | same Blocky Characters download | Kenney | CC0 1.0 |
| `models/kenney-blocky-characters/License.txt` | same Blocky Characters download | Kenney | CC0 1.0 |
| `models/kenney-blocky-characters/CC0-1.0.txt` | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt | Creative Commons | CC0 1.0 legal code |
| `licenses/CC0-1.0.txt` | https://creativecommons.org/publicdomain/zero/1.0/legalcode.txt | Creative Commons | CC0 1.0 legal code |

## Network notes

Worked:

- Google Fonts CSS and `fonts.gstatic.com` for the Noto Sans SC TTF
- jsDelivr GitHub mirror for `google/fonts` OFL.txt
- OpenGameArt zip files for Pirate Kit 2.1 and Fantasy Town Kit 2.0
- Kenney `https://kenney.nl/download-link/<id>` with a browser User-Agent, then the returned zip URL, for Blocky Characters and Watercraft Kit
- Creative Commons CC0 legal code

Failed or unused:

- `https://github.com/google/fonts/raw/main/ofl/notosanssc/NotoSansSC[wght].ttf` timed out
- `https://github.com/notofonts/noto-cjk/raw/main/Sans/OTF/SimplifiedChinese/NotoSansCJKsc-Regular.otf` timed out
- `https://github.com/adobe-fonts/source-han-sans/raw/release/OTF/SimplifiedChinese/SourceHanSansSC-Regular.otf` timed out
- `https://fonts.google.com/download?family=Noto%20Sans%20SC` timed out
- `https://mirror.ghproxy.com/...` could not connect
- `https://gitclone.com/github.com/google/fonts/...` returned HTTP 500
- Kenney `download-link` without a browser User-Agent returned HTTP 403
- Kenney Fantasy Town Kit signed zip returned HTTP 403 after a slow first try; OpenGameArt copy succeeded
- Kenney Mini Characters zip timed out twice (`curl` exit 28 / incomplete file); Blocky Characters were used for the human figures instead
