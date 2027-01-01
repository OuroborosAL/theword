# Characters

People and other figures come from text recipes: no files to load, one skeleton, and every move of `anim` works on all of them. Look at what is ready before you make one.

| Ready | ranger, explorer, knight, witch, robot, fox, giant, keeper; `baker-7` and other trades with a number are townspeople |
| --- | --- |

**In a scene file**, one line for a person who stands or wanders and says something:
```
entity nina at=2,0,11
  npc who=ranger color=#6a2f4a seed=5 does=stand say="Mind the well."
```
`tools/bones scene blocks` lists every field. Without `who` the seed chooses, so a crowd is a few lines with other seeds.

**The player**, in a `kit` game:
```
let hero = kit.Hero.cast(mut k, mut level.world, "knight", cast.Options { height: 1.75, without: ["sword"] }, math.Vec3.ZERO, 0.0)
```
`cast.Options` also has `colours` (`cast.colours(name)` lists the words), `seed`, and `extra` for more lines of recipe.

**Your own figure.** A picture takes seconds, and nothing is built after an edit:
```sh
tools/bones character new hero --look facet     # games/hero: a figure to walk and turn; its recipe is the text in hero.blood
tools/bones character describe "old smith with a grey beard and a limp|fat ginger cat" --look facet   # recipes from sentences, with a picture
tools/bones character sheet hero                # all sides in one picture
tools/bones character sheet hero --view portrait,nape,hands
tools/bones character check hero                # what comes through clothes, budgets, flicker, weights
tools/bones character film hero --move wave     # a move from start to end
```
A recipe is a line a thing: `look facet`, `hair crop`, `wear tunic color=teal sleeves=1`. Looks: `facet` (flat planes), `painted` (smooth, brushed), `real` (weave, strands of hair); one look for all people of a game.
In sentences also beings: "frog man in a cloak", "stone golem with moss on its shoulders", "small and round". In recipes `headwear kind=turban` (nineteen hats and helmets), `animal_head kind=`, `golem`, `wear hooded_cloak`.
Low-poly people (`look facet`) have new heads and hair since 0.9, and a `seed` deals other people than before. Hair also `bald`, `balding`, `choppy`; `hair crop grey=0.4 thin=0.6` greys and recedes.
`tools/bones character list haircuts --look facet` shows what there is, also `wardrobe`, `gear`, `poses`, `moods`, `faces`, `moves`; `character words face` looks a word up; `character text ranger` prints a ready one to go on from.
**What they wear and hold, changed while the game runs**: `tools/bones ui add my_game wardrobe` puts a window with slots and a bag beside the hero, with a list of things in `assets/gear.txt` and saving; `tools/bones guide equipment` has the calls. In a scene `npc wears="head=steel helmet; main hand=iron sword"`, and `gear name="steel helmet"` with `pickup` for a thing that lies about. Armour of your own, finely made: `tools/bones sculpt guide`.
Build a recipe in your game with `cast.from_text(name, text, options)`. Step by step, with creatures and rigged figures from elsewhere: the checkout's `docs/CHARACTERS.md`; every word: `docs/CHARACTER_WORDS.md`.

Ask of each picture: does the outline say who this is? Do the eyes look somewhere? Is something of the body outside its clothes? Do the feet stand on the ground? Judge walking with `film` or `tools/bones sheet`, never on one picture.

**Joints.** Standing shows none of them: `tools/bones character sheet hero --view front:0:cheer:0.4,back:0:cheer:0.4,front:0:crouch:1,back:0:crouch:1,hands:0:punch:0.3`.
- Look at raised arms, a deep crouch and a fist, from the front and from behind.
- Judge first as far away as the game shows them. A fault that nobody sees there is none.
- Is it the move or the skin? If a joint is in the wrong place, change the move, not the figure.
- Compare the same moment from the same side, with one thing changed, and keep one pose that you did not mend for.
- Look at the other side of the body too, and tell your user what stays wrong.

Limits: realistic faces are good at the distance of a conversation, not in a close-up. No figure looks like a certain living person. An animal that walks on four legs is in `anim`. The rest: "What it cannot do" in `docs/CHARACTERS.md`.
