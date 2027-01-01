# Make it from text, then judge it

Models, land, towns, surfaces, effects, sounds and shots all start as words or a short recipe: **describe → look → refine → look**. Commands for each: [recipes.md](recipes.md).

**A picture that merely renders is not finished.** Open every picture you make and answer these before going on:
- Could someone say in one second what this is and where to look? If not, change the camera or the light before adding things.
- Light: is there one clear key light with visible shadows? Is anything black or burnt out that should not be?
  With `sky`, judge clouds on `tools/shot.sh NAME build/a.png 60`: `tools/bones screenshot` films the first drawn frame, and clouds sharpen over the next ones.
- Scale: is something of known size in view, a person, a door, a crate? Do the sizes agree?
- Contact: does everything stand on the ground, with a shadow under it? Look for floating, sinking and flickering.
- Repetition: does the eye find a tile, a grid, or the same tree five times? In a scene `vary` makes copies differ.
- Edges: a horizon with nothing on it, the end of the ground, a default grey material, ground that is bare though its hills are green (`cover`, `plants`, `path … of=stones` in a scene), a title that could belong to any game (`KitDesc.theme`).
- Motion: one picture cannot show it. Use `tools/bones sheet NAME --times 0.5,1,2`.

Name the worst fault, fix that one, look again. Several rounds are normal. `tools/bones compare A B` says whether a change did anything.
You cannot hear sounds or feel controls: say so, and ask the user to try them.
