# A game that plays well

## Before it counts as done
Seen in the running game:
1. **A goal** in one sentence on the picture, with the key, until it was done once.
2. **Ten seconds**: by then the player has done what the game is about, and something has happened by itself.
3. **Somebody against you**, seen and heard coming, who can be escaped and can win. A clock alone is no opponent; who stands still loses.
4. **A choice, again and again**: more for more risk. A load that counts by its square and draws the hunter, a chain that breaks. Is one answer always right? Change the numbers until both tempt.
5. **It rises**: every 20 to 30 seconds one number drives speed, count and gaps, and what is new is shown alone first.
6. **Every press answers in the same tick**, seen and heard; also when refused: `k.hear_at("jump", feet)`, `k.hit("light", kit.Hit { pos })`.
7. **An end that calls for another round**: one sentence says why it ended, a number and the best one so far (`logic.save`), Enter begins at once, and the next round is another (`logic.Rng.new(k.seed, "places")`).

A round takes one to three minutes; the first is mostly lost, the third or fourth won. Mend what `go` lists under "How it plays", or say why this game is better without: a puzzle needs no pursuer, a garden no clock.

## What is there for it
| You want | Call |
| --- | --- |
| somebody who comes after you | on foot and round walls `kit.Chaser.new(mut l, pos, 1.6, 0.3)`, each tick `c.step(mut l, feet, speed)`, before `l.step`; one that floats: the shade of the empty game |
| a warning | a sound when it comes near, `k.intensity(0.0)` to `1.0` for the music |
| a blow that is felt | `let still = k.hit("heavy", kit.Hit { pos, dir, of: "cloth" })`, then `hero.still = still`; the words: `kit.HITS` |
| lives, a number that jumps up, a bar over a foe | `k.hearts(now, 3)`, `k.number_at(at, 9.0, .Good)`, `k.bar_over(at, 0.4)` |
| a choice between rounds, luck that is fair, time that waits, rooms that remember, foes who see | `tools/bones guide mechanic` lists such rules, each with a tested example |

## What makes it dull
- **Tamed for the tester.** It walks straight on and cannot flee. Let it ask for a calm world, `app.env("CALM") is .Some(_)`, as the empty game does.
- **Danger out of nowhere, or a loss nobody feels.** What can catch you is seen or heard two seconds before; then a blow, and a moment to get away.
- **The same deed fifteen times**, or a long way before anything happens.

Try it three ways with `tools/bones play NAME`: careful, greedy, standing still. The last must lose.
