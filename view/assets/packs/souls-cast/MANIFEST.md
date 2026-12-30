# Souls-cast staging

Dark-fantasy combat cast for a cyberpunk urban wasteland. Download and stage only.
Nothing here was placed in a scene. `view/walk` was not edited.

All packs below are CC0. Mixamo was skipped: its license is not CC0.
No Souls or Elden Ring assets were used.

## Ready to use

| folder | role | rig | clips |
| --- | --- | --- | --- |
| `kaykit-adventurers/` | player or knight, mage, rogue, barbarian | skinned GLB and FBX | 76 each, including idle, walk, run, attacks, hit, death |
| `kaykit-skeletons/` | armored undead enemies | skinned GLB | 95 each. Character FBX still missing; see that folder's MISSING note |
| `quaternius-modular-men-women/` | player bodies: soldier, swat, worker, witch, medieval, king | skinned GLB | 24 each, including idle, walk, run, punch, hit, death |
| `quaternius-universal/` | peasants, rangers, base bodies, UAL clips, weapons | skinned GLB | UAL1 and UAL2, 43 clips each in this partial mirror |
| `quaternius-ual1-standard-gltf/` | extra UAL clips | animation GLB/glTF | 46 clips, older export |
| `kenney-animated-characters-protagonists/` | player humanoids | skinned GLB, 45 joints | separate files: idle, walk, run, attack, death. No hit clip |
| `kenney-animated-characters-retro/` | wasteland survivors | skinned GLB | same clip set as protagonists |
| `kenney-mini-characters/` | civilians and medic props | skinned GLB | 32 clips: idle, walk, sprint, die. No attack named |
| `kenney-blocky-characters/` | crowd stand-ins | GLB with 27 clips | idle, walk, sprint, die. Skin not verified |
| `kenney-animated-characters-1/` | older humanoid | rigged FBX | idle, run, jump only |
| `kaykit-character-animations/` | combat clip library | skinned GLB | 30 clips: Attack(1h), Block, Idle, Run, Defeat |
| `oga-lowpoly-medieval-weapons/` | club, axe, spear, swords | static OBJ | none |
| `oga-lowpoly-medieval-weapons-2018/` | sword, axe, spear, shield, bow | static FBX and OBJ | none |
| `oga-cethiel-weapons/` | swords and shields | static OBJ | none |

KayKit adventurers already include swords, axes, staff, dagger, and shields as glTF.
Quaternius universal already includes claymore, axes, hammer, scythe, and shields as GLB.

## Native adopt

`bones character adopt` was not run. On Windows that command uses the browser build.

`C:\World\bones-games-engine\build\character.exe` adopted one new file:

- `kenney-animated-characters-protagonists/Models/GLB format/character-medium.glb`
- result: `adopt/kenney-medium.map` and `adopt/kenney-medium.adopt.txt`
- mapped hips, spine, chest, neck, head, arms, hands, thumbs, index fingers, legs, feet, toes
- missing from the file, placed by proportion: `fingers_l`, `fingers_r`
- no jaw, lids, or eye joints
- reported height 3.79 m

Earlier native adopts of Knight and Swat remain in `../characters/adopt/`. They were not repeated.

## Failed or skipped hosts

| host | result |
| --- | --- |
| `quaternius.itch.io` | timed out. Official Quaternius zips were not downloaded |
| `kenney.nl` zip | page loads, but the zip is behind a scripted download link that returned an error page |
| Kenney Animated Characters Survivors | no OpenGameArt mirror found. Not downloaded |
| OpenGameArt | worked, slowly. Used for Kenney, KayKit animations, and weapon packs |
| GitHub raw | timed out for a KayKit GLB during this pass. Existing KayKit files were copied from `../characters/` |
| `.7z` packs | Male City Zombie and Medieval Weapon Pack were not extracted. No 7-Zip on this machine |
| `.blend`-only packs | Skeleton with rig, 19 fantasy weapons. Not converted. No Blender on this machine |
| Mixamo | skipped, not CC0 |
| CC-BY OpenGameArt zombies and swords | skipped. This pass kept CC0 only |

Quaternius packs copied here are the earlier partial third-party GLB mirrors, not official archives.
Their SOURCE.txt files were copied with them.

## Suggested stand-ins

- Player: KayKit Knight or Rogue, or Kenney protagonist medium / feminine.
- Wasteland guard: Quaternius Swat or Soldier.
- Medic: Kenney mini character plus defibrillator prop.
- Ruined knight or cultist: KayKit Mage, Quaternius Witch, Quaternius Ranger.
- Armored undead: KayKit skeletons.
- Melee: KayKit swords and axes, 2018 spear and axe FBX, Cethiel swords and shields.
