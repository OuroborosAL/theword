# Playing together

Two different things. Choose before you write a rule, because the rules are built differently.

| | Room: `net` | Shared world: `realm` |
| --- | --- | --- |
| Players | 2 to 8 who trust each other, 16 at most | strangers; 1,000 at once have been measured |
| Who decides | every machine plays the same game, only keys travel (rollback) | the server; players send inputs and wishes |
| Your rules | `impl net.Game`: `tick`, `save`, `load` | `impl realm.World` on the server, `impl net.Mover` on both sides |
| To run | nothing on one network or by invitation; else a relay across the internet | a server program |
| Accounts, saving | no | yes |
| Begin with | `tools/bones new NAME --kind coop` | `tools/bones new NAME --kind world` |

**For strangers always the server.** A room believes its players: whoever changes their own game can cheat. No public codes, no matchmaking on top of rooms. `room.kick` and `room.locked = true` hold when the host changes, but not against a changed program that has the code: it can take over as host and open the lock. To be rid of somebody, open a room with a new code. Say so when your user wants a public game with them.
A game that exists and was made for one player: rooms are the shorter way when its whole state fits into `save` and `load` and `tick` has no clock and no chance of its own.

## A room
```sh
tools/net-two.sh my_coop "120 20 5" headless BONES_AUTO=1 BONES_TICKS=600    # two copies, 120 ms there and back, 20 ms uneven, 5 % lost
```
Both must print the same `hash`. `BONES_AUTO` and `BONES_TICKS` are settings of that starter; give your game something like them. When the hashes differ, a field is missing in `save` and `load`, or `tick` uses something that only one
machine knows: a clock, the camera, the size of the window, the order of a `Map`.
Settings: `BONES_NET=lan-host`, then `BONES_NET=lan-join BONES_ROOM=CODE` on the other machine; `BONES_RELAY=wss://…` across the internet. Code: `docs/RECIPES.md`, "Two players over the net".

## A shared world
```sh
tools/bones new my_world --kind world                  # with --walk click: walked by clicks and taps, and whoever comes back is known without a password
tools/bones run my_world --crowd 100                   # a server on this machine, and a hundred simulated players
tools/bones run my_world                               # you, without a window, paused until told; --window for a person, --web in a browser
tools/bones play my_world "hold W 2s, wait 6s"         # prints how many people you see
tools/bones look my_world --out build/world.png
tools/bones stop my_world                              # everybody out, the world is saved
tools/bones test my_world                              # the rules, in seconds
```
`screenshot` and `playtest` see the same world without a server, with six who walk by themselves, the same every time. Read the `README.md` that comes with it, then `rules.blood`.
The smallest server there is, dots that walk: `games/realm_demo`, with `games/realm_visitor`.

Order of work: 1. `step`, the one rule of moving that both sides share. 2. What is true, in `rules.blood`, with a test for each rule. 3. Two players see each other. 4. The look. 5. Wishes from players, each checked. 6. What is kept. 7. A crowd.
Raise `VERSION` when the rules change. The world is kept from run to run in `build/agent`, with what the old rules made of it.

What goes wrong at first:
- **A jump gets lost** when the line stutters: name the bits that are presses in `net.ServerDesc.presses`.
- **Something is seen once or never**: a number that changes twice between two snapshots. What must not be missed goes by `s.tell(…, true)`, to those near, never to all.
- **A trade is half done after a crash**: change all of its records in one tick, with `store.set_all`, and say "sold" with `store.tell_safe`: it goes out when all of it is on the disk. `realm.trial` tries your world with people who come, go, send twice and too late, and servers that die: nothing owned may be made or lost.
- **Work before `serve`** on several threads (`par`, `nav`): put `realm.prepare() { … }` round all of it, or the signal to stop ends the program unsaved.
- **Anything a client sent is a wish**: distance, price, target and speed are checked on the server.
- `World` cannot open files, clocks or sockets; the time of day is `store.now`. Work of that kind belongs to the program around it.
- After an update of the engine a new library may be missing: `tools/blood pkg fetch`.

### A recording, to find a fault later
"Yesterday everybody's gold was gone" cannot be found by trying. The server program writes down what goes into the world, and plays it again without sockets, hundreds of times as fast:
```sh
build/my_world serve --lan --record film              # as always, and it records
build/my_world serve --replay film                    # held against the recording tick by tick; the first difference is named
build/my_world serve --replay film --replay-thing 17  # one thing, whenever it changed
```
Off by default. It is data about people: say that you record, and for how long. Addresses, passwords and keys are never in it; names and messages only with `--record-words`. Take inputs in `tick` alone. A test out of one: `realm.Replay.open`. The rest: `engine/realm/README.md`, "A recording, to find a fault".

### Shots that count where they were aimed
Others are shown 0.2 s late and more. Say once what can be hit, and every shot is judged by what the shooter's screen showed:
```blood
s.hull(PERSON, net.Hull { radius: 0.4, height: 1.8 })                         // before anybody comes
if q & FIRE != 0 { if s.shot(uid, [me.x, 1.6, me.z], end) is .Some(h) { world.hurt(h.id) } }   // after the shooter's own step; `end`: where a wall stops it
```
What flies: keep `s.late(uid)` with it when it is fired, then ask `s.fly(uid, late, was, now)` in every tick, and let the shooter's game draw it at once. A blow or a blast: `s.ball`. `games/start_world` throws apples so.
Somebody can be hit who has just stepped behind a wall: `ServerDesc.recall` says how many ticks back that may be.

### What only some may know
In `Shape`, `net.Field { to: .Owner }` is told to the thing's owner alone; `.Group` to their group, `.Key(3)` to whoever has it by `s.keys(uid, 1 << 3)`. Everybody else reads 0, and nothing in the packets tells that there is more.
A whole thing: `net.Place { key: 3, .. }` for traps and spies, `s.hide(uid, id, true)` for one player who cannot see it. Give hidden things ids that tell nothing. What you `tell` you hide yourself. **In a room with rollback every machine knows everything: no hidden cards there.**

**For others**: `tools/bones pack my_world --server` makes one file for any Linux container, with a Dockerfile and a README; or `tools/blood build my_world.main -o build/my_world`, then `build/my_world serve --lan --data FOLDER`. `FOLDER/server.key` is what makes it your server: one copy apart, guarded like a password, not in ordinary backups.
32 players from one address are let in, the next ones are told why not; `--per-address` raises it. `build/my_world crowd 120` sends a crowd there.
Limits of your own by address: `who.place` in `admit`, one number for all who call from the same address. Guests come back as somebody new, so count them by `place`, not by `uid`.

**Numbers.** `--crowd` shows how it feels. `tools/swarm` measures and finds errors (`tools/test/realm.sh short`; `foes`, hostile clients, needs Linux: it uses addresses that a Mac does not have).
Name a number of players to your user only with its conditions: everything so far was measured on one machine over loopback, never over the internet, and your own `tick` comes on top.
A large flood can still make a server or relay unreachable. Nobody independent has checked the cryptography: no secrets over it. Zones, several processes for one world, are experimental and do not go together with accounts.

`engine/realm/README.md`: accounts, saving, running a server for others, what strangers can cost, limits. `engine/net/README.md`: rooms, relay, viewers.
