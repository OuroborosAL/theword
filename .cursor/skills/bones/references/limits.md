# What the engine cannot do

Say this to the user early instead of working around it in silence:
- Games run on macOS on Apple silicon, on Linux with NVIDIA cards and one small AMD chip (Vulkan) and in Chromium and Safari's engine. Windows: games built on Linux run there, tried on two PCs so far (NVIDIA, AMD); no ready download (`docs/WINDOWS.md`). No consoles. Apps for iPhone and Android are made by `tools/bones phone`, tried in simulator and emulator and on one real phone each.
- Phones, in a browser or as an app: flat games run at 60 pictures a second on an iPhone 15 Pro Max and at 55 to 60 on an Android phone of the middle class. In the browser the 3D starter with its village reaches 60 on the first and an even 30 on the second, with the short light and fewer pixels; a phone that grows warm gives less. The first visit to a 3D game takes 5 to 7 s (`tools/bones guide phones`). Other phones are untried.
- Browsers without WebGPU: experimental, through WebGL2. Every starter runs, with its particle effects (at most 12,288 particles at once, which meet the ground but no walls), without fluids, bounced light and the grass of `foliage`; `cover` in a scene grows there. Without a graphics card 3D games run too, but slowly. Try yours with `?gpu=webgl2` and `?gpu=software` in the address; what it costs is in [web.md](web.md#browsers-without-webgpu).
- Never make shaders from text that came from a player, a graft or a room.
- Gamepads were tried as devices made of software only, never with a real one (`docs/CONTROLLERS.md`).
- The engine makes no clear speech: actors of `theatre` babble a text with its melody. Your recordings play with moving lips (`k.say`), guessed from the sound: of the closed lips of m, b and p about half. No visual editor, but things of a scene can be dragged in the running game (F2).
- Screen readers read menus and dialogs in browsers only; native games are silent for them. What only the picture shows you have to say: `k.announce`.
- Films from files (`k.roll`, `k.screen`, `k.clip`) play in browsers, in Linux games (which bring a small player) and on Windows; `tools/bones video add film.mov my_game` makes the two files that together play everywhere. Tried on one Mac, and on iPhone and Android in the simulator and the emulator only: no real phone has played one. See-through parts show in browsers other than Safari only. A film that cannot play is left out, and the log says why (`engine/video/README.md`).
- Hardware ray tracing is experimental and native only, and needs the optional graphics library built locally or installed from a trusted matching archive (`docs/RAY_TRACING.md`). No browser has it.
- A room of `net` is for people who trust each other: never publish its code. Across the internet it needs an invitation that friends send each other, or a relay you run yourself. For strangers take `realm`.
- `realm` was measured on one machine only, never over the internet, and nobody independent has checked the cryptography below it and `net`: send no secrets. A large flood can still make a server unreachable. No payment, no matchmaking, no mail.
  Never promise a number of players that was not measured with your rules.
- Zones, several processes for one world, are experimental: their link ports must never be reachable from the internet, and whoever crosses a border waits until the save is on the disk, on a busy one for seconds, so give the server a disk of its own (`engine/realm/ZONES.md`).
- A player runs on your machine with your rights; the Bench measures honest players, it does not catch every cheat. No learned model has been measured.
- Residents are experimental. Players must be told that they talk to a machine (`docs/RESIDENTS.md`).
- Recorded pictures may differ in their last bits on another graphics card; the play does not.
- A graft can do only what the game's author offers. **Grafts run in a closed box that nobody independent has checked yet. Switch on only grafts from authors you trust.**
- `sculpt` makes finely detailed figures, ships, buildings and rocks with painted maps, in seconds a try. Its heads talk and show feelings, and are good from a step away, no nearer. For everyday things `model` is the tool.
- Generated people can be low-poly, painted or realistic. Realistic faces are good at the distance of a conversation, not in a close-up. `describe` functions follow fixed rules and skip words they do not know: read what they say they understood.
- `letters` shapes a run of one script, one direction and one font; it does not split mixed text, break lines or draw. Give it a font that has the letters: a missing one becomes glyph 0. A font of megabytes shrinks with `tools/bones font cut`; cut it again when the texts grow.
- Text of `ui` in Arabic, Hindi, Thai, Japanese … needs one call, `k.speak()` before `k.show()` (without kit `u.canvas.speak()` after `u.finish()`); without it only Latin, Greek and Cyrillic are drawn. `k.texts(TABLE)` takes the texts in all languages. The menus are translated by the game's table only (`tools/bones words GAME --lang ar` lists what is missing); call your own translations drafts. A sign in the world is `k.says_at(place, words)`; walls hide it only when you ask `level.sees(k, place)` first, and a wheel (`k.wheel`) is for one player, not for a split screen. There is no vertical text, no hyphenation, and breaking Lao, Khmer or Burmese lines can part a word.
- **Replays, snapshots and rooms do not go on from one version of Bones to another**. Raise `RoomDesc.version` and `RealmDesc.version`, and record again.
- Only browsers of the Chromium family, with WebGPU and a graphics card, leave out of the light shader what a scene does not use. Safari and Firefox draw with all of it, and Firefox compiles shaders anew at every visit.
- An art style (`style art=…`) loses something: small red flowers become dark blobs where a look draws lines, people in the dark stay dark, and `one-bit` flickers more in motion. What each look loses is in the README of `style`.
- `one_sample` makes thin bright lines flicker: not for wires and blades of grass.
- `plat.Ask`, a game that asks a site over HTTPS, was tried on Linux, Windows, in Chromium and on one Android phone, not as an app on an iPhone; on Linux it needs the player's libcurl.
- `worlds.Endless` has one height for each place: no caves, no overhangs, one level of water. It is exact up to about 100 km from the middle. A dungeon's hole through the ground is cut by your game (`games/isle_demo` shows how).
- `phys`: 5,000 awake bodies are a sensible most, fewer in browsers on one thread. `steady` costs its group twice the time.
- Beside three.js: ahead in some scenes, behind in others, and a small page starts later and is twice as large. Never promise a factor (`docs/PERFORMANCE.md#beside-threejs`).
- Package limits are at the end of each README. Check them before promising a feature.
- A split screen has up to four views. `vgeo` and recordings know one view only; the table in `engine/kit/MORE.md` says what follows the first player.

## An engine bug or a gap

1. Reduce it to a few lines, and check it is not your code: does the package's own demo show it?
2. Search the existing issues: https://github.com/spacemandev-git/bones-games-engine/issues
3. Draft an issue: what you did, what you expected, what happened, engine commit, system and GPU. Leave out private code, names, file paths and keys.
4. Show the draft to your user. **Open it only if they agree**, at https://github.com/spacemandev-git/bones-games-engine/issues/new/choose.

The project takes issues, not pull requests: **never open a pull request**. Work around the problem in your game, and tell the user that you did.
