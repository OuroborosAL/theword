// node skills/bones/answers.test.mjs or tools/test.sh docs
// Read the same pages as a game maker, then compile every printed example
// in one compiler invocation. Only the games we create here are removed.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { ROOT } from '../../tools/agent/core.mjs'
import { all, apiOp, sample, readField } from '../../tools/agent/api.mjs'
import { guide, games, topics, wholes } from '../../tools/agent/guide.mjs'
import { scratch } from '../../tools/agent/test/scratch.mjs'
import { empty } from '../../tools/agent/empty.mjs'
import { libs } from '../../tools/libs.mjs'
import { files } from './game.mjs'
import { PARTS, core, part, source, wanted } from '../../tools/agent/parts.mjs'

const start = performance.now(), read = file => readFileSync(join(ROOT, file), 'utf8')
const letters = text => [...text].length
const ask = async (topic, page, whole) => (await guide.run({}, { topic, page, whole })).text + '\n'
const api = (names, options) => apiOp.run({}, { names, ...options }).text + '\n'
const first = read('AGENTS.md'), skill = read('skills/bones/SKILL.md')
assert.ok(letters(first) < 6000 && letters(skill) < 6000, 'keep the first page short')
const demo = first.match(/^### Try it[^]*?(?=\n\n)/m)[0]
assert.ok(demo.split('\n').length <= 15 && skill.includes(demo))
for (const command of ['--quick --keys', 'playtest --folder', 'playtest my_game --web']) assert.ok(demo.includes(command))
for (const paper of [first, skill]) assert.ok(paper.includes('tools/bones look at my_game'))
const kit = api('kit')
assert.ok(kit.length < 4000 && kit.length < api('kit', { more: true }).length)
assert.match(api('kit.KitDesc.camera'), /camera: str = "orbit"/)
assert.match(api('kit.KitDesc', { more: true }), /mouse_look: bool/)
assert.match(api('kit.Hero.step'), /Example: h.step\(mut w,.*\nNear: .*Hero/)
assert.throws(() => api('kit.Kit.opne'), e => e.refusal && e.message.split('\n  ').length === 4 && /Kit.open/.test(e.message))
assert.throws(() => api('kit.KitDesc.camra'), e => e.refusal && /kit.KitDesc.camera/.test(e.message))
assert.match(api('kit.KitDesc.camera'), /Example: let _ = value.camera/)
assert.match(api('ui.Tone.Accent'), /Example: ui.Tone.Accent/)
for (const [wish, want] of [['shake the camera', 'seq.Shake.add'], ['enemy follows player', 'kit.Chaser.step'], ['change time of day', 'kit.KitDesc'], ['aim with mouse', 'kit.Kit.pointer'], ['print to browser console', 'app.App.log']]) {
  assert.ok(api('', { find: wish }).includes(want), wish)
}
for (const topic of [undefined, ...Object.keys(topics()), 'nav', 'package blocks']) {
  let page = 1
  for (;;) {
    const answer = await ask(topic, page)
    assert.ok(letters(answer) <= 4000, topic + ' page ' + page)
    if (!answer.includes('\nNext (')) break
    assert.ok(++page < 100 && answer.endsWith('--page ' + page + '\n'))
  }
}

// Parts of a game page. The part `person` is not swallowed by the two-word name of the kind: `third person` gave the short page a second time, and
// `third person animal` the animal alone. Who asks call by call is told at the third call how to have the rest at once: the parts not yet asked for
// with their letters, and the whole game with its letters. Measured for `third`: the whole game 23,950, all 17 parts in one call 29,210, the usual three 8,032.
{
  assert.match(await ask('third person animal'), /^## person: [^]*\n## animal: /m); assert.match(await ask('side person'), /^## person: /m)
  assert.match(await ask('third person'), /^## person: [^]*\n\nThe page of the kind itself: `tools\/bones guide third`\.\n$/m); assert.match(await ask('third'), /All you need in one call: `tools\/bones guide third animal door light`[^\n]*all 17 in one call are \d+\./)
  const dir = mkdtempSync(join(tmpdir(), 'bones-parts-')), session = { path: (...p) => join(dir, ...p) }, part = async topic => (await guide.run({ session }, { topic })).text
  assert.doesNotMatch(await part('third door'), /\nCall \d/); assert.doesNotMatch(await part('third light'), /\nCall \d/); assert.doesNotMatch(await part('first keys'), /\nCall \d/)
  assert.match(await part('third keys'), /\n\nCall 3 for parts of this page\. All 14 parts you have not asked for, in one call \(\d+ letters\): `tools\/bones guide third person animal [a-z ]+`\. The whole game, which holds every part \(\d+ letters\): `tools\/bones guide third --whole`\.$/)
  rmSync(dir, { recursive: true })
}

// Count the entire Blood reference, all of the player's own files and the
// common lookups, even if the maker takes only the first screen or one call.
const drive = read('skills/bones/references/drive.md')
const common = [
  letters(first) > letters(skill) ? first : skill,
  drive, read('skills/bones/references/blood.md'),
  await ask(), kit, api('kit.Hero.step'), api('', { find: 'shake the camera' }), await ask('web')
]
// Use the measured command replies, so this check works without a GPU.
// The docs suite runs in a copy without assets. Reread all the game files.
const replies = new Map([...read('skills/bones/reading.md').matchAll(/^\| (\w+) \| \d+ \| \d+ \| (\d+) \| \d+ \|$/gm)].map(m => [m[1], Number(m[2])]))
const made = [], paths = [], totals = [], checked = new Set()
/// Most letters before the first own line of a game whose page is a running game and parts by name: what is reached with three parts, and a twentieth.
const WHOLE = 46000
/// What a page with a whole game shows in use: moving, keys pressed and held, taking, carrying, a door, lamps, sounds, people and their moves, words, the end, saving, a decal, the hour, an animal that sits, wags and gives voice, ready smoke, dust and recorded sounds.
const NEEDED = ['kit.Kit.open(kit.KitDesc {', 'k.bind(', 'k.ready()', 'k.sound(', 'k.effect(', 'k.add_decal(', 'kit.Level.open(k, ', 'kit.Hero.new(mut k, mut level.world, ', 'kit.Hero.cast(mut k, mut level.world, ', '.learn_whole(', '.learn(', '.act(', 'logic.load(', 'logic.save(',
  'g.level.reset()', '.spawn(mut g.level, ', '.place(mut g.level.world, ', 'g.level.find(', '.step(mut g.level.world, ', 'g.k.actions.pressed(', 'g.k.actions.held(', '.steps()', 'g.k.hear_at(', 'g.k.hear(', 'g.level.take(', 'g.level.slide(', 'g.level.step(mut g.k, ',
  'g.k.agent.marker(', 'g.k.agent.goal(', 'g.k.burst(', 'g.k.mark(', 'g.k.ended(', 'ui.Score {', 'ui.clock(', 'g.k.ui.open(', 'ui.Area {', 'g.k.ui.scene_text(', 'g.k.ui.prompt(', 'g.k.keys(', 'g.k.ui.panel(', 'g.k.ui.text(', 'g.k.ui.close()',
  'g.k.begin()', 'g.level.follow(mut g.k)', 'g.k.tick()', '.film(mut g.k, g.level.world)', 'g.k.wear(', 'sky.Look.named(', 'g.k.drawing()', 'g.level.draw(mut g.k)', '.draw(mut g.k)', 'g.k.batch.push(', 'g.k.light(gfx.Light {', 'g.k.playing()', 'g.k.show()',
  'sky look=', 'terrain size=', 'spawn who=', 'pickup what=', 'script slide to=', 'light power=', 'sound say=', 'mesh box size=', 'g.level.talker(', 'g.level.tagged(', 'g.k.hearts(', 'g.k.caption(', 'g.k.play(', 'cast.Being.new(mut k.batch, cast.creature(', '.tick(cast.Act {', '.draw(mut g.k.batch, g.k.view.eye)', 'cast.build(', 'kit.Actor.dress(mut g.k.batch, ', '.play("sit")', '.play("roar")', '.knob[i] = 1.0', '.marks[i] == "roar"', 'assets use chimney_smoke', 'k.burst("landing_dust", pos)', 'assets use cat_meow']

function put(name, game) {
  const path = 'games/' + name
  mkdirSync(join(ROOT, path))
  made.push(path)
  for (const [f, t] of Object.entries(game)) {
    if (f.startsWith('assets/')) mkdirSync(join(ROOT, path, 'assets'), { recursive: true })
    writeFileSync(join(ROOT, path, f), t)
  }
}
try {
  for (const kind of games) {
    const whole = wholes.includes(kind), text = await ask(kind, undefined, whole), name = scratch(kind), game = files(kind, name)
    // A page that is one whole game comes in one answer and names what nearly every small game calls; the others are a screen
    // of commands and changes, with the game those make printed between: its own file and its scene, read there and not again.
    assert.ok(letters(text) <= (whole ? 24000 : 13000) && !text.includes('--page '), kind)
    if (whole) for (const call of NEEDED) assert.ok(text.includes(call), kind + ' no longer shows ' + call)
    // Asked for by its name alone such a kind answers with its short page: the empty game that `new` writes, and the parts of the
    // whole game by name. Nothing is lost by that: every line of the whole game is in the empty game or in a part, every line of
    // a part is a line of the whole game, which is compiled below, and every call that the whole page must show is still shown.
    const short = whole ? await ask(kind) : ''
    if (whole) {
      const s = source(kind), all = PARTS.map(p => part(kind, p, s.name).text), mine = [core(kind, s.name), ...empty(s.name, kind).map(f => f[1])].join('\n'), lines = t => t.split('\n').map(l => l.trim()).filter(Boolean)
      assert.ok(letters(short) <= 11500 && short.includes('--whole') && !short.includes('--page '), kind + ': the short page has ' + letters(short) + ' letters')
      // It shows the head, the rules and `Game.step` line for line as `new --empty` writes them, and names every other function by the line it stands in.
      const wrote = Object.fromEntries(empty(name, kind)), main = wrote[name + '.blood'].split('\n'), shows = /```blood\n([^]*?)\n```/.exec(core(kind, name))[1].split('\n'), named = shows.map(l => /^\/\/ line (\d+): (?:fn|struct) ([\w.]+)\. \S/.exec(l)).filter(Boolean)
      for (const l of shows) assert.ok(main.includes(l) || l.startsWith('// line '), `${kind}: the short page shows a line that new --empty does not write: ${l}`)
      for (const [, n, f] of named) assert.ok(new RegExp(`(fn|struct) ${f}\\b`).test(main[n - 1]), `${kind}: ${f} is not in line ${n}`)
      for (const l of main.filter(l => /^(pub )?fn /.test(l))) assert.ok(shows.includes(l) || named.some(m => l.includes(`fn ${m[2]}(`)), `${kind}: the short page neither shows nor names ${l}`)
      for (const f of ['assets/world.scene', name + '_tests.blood']) assert.ok(core(kind, name).includes('`' + f + '`'), kind + ': the short page names ' + f)
      for (const f of [name + '.blood', 'assets/world.scene']) assert.ok(core(kind, name, true).includes(wrote[f].trimEnd()), kind + ': the answer of new --empty prints ' + f)
      for (const [i, t] of all.entries()) assert.ok(letters(t) <= 3600, `${kind} ${PARTS[i].name} has ${letters(t)} letters`)
      for (const call of NEEDED) assert.ok(mine.includes(call) || all.some(t => t.includes(call)), kind + ': no part shows ' + call)
      const page = new Set(lines(text)), known = l => page.has(l) || /^Game \{ k, level, hero, /.test(l)
      for (const [i, t] of all.entries()) for (const [, code] of t.matchAll(/^```(?:blood|text)\n([\s\S]*?)^```/gm)) for (const l of lines(code)) assert.ok(known(l), `${kind} ${PARTS[i].name} shows a line that the whole game has not: ${l}`)
      const told = new Set([...lines(mine), ...all.flatMap(lines)]), head = lines(s.main).slice(0, 3), free = l => l === '}' || head.includes(l) || /^(Game \{ k, |fn Game\.also\(|entity start |\/\/ The world of )/.test(l)
      for (const l of [s.main, s.scene, s.tests, s.also].flatMap(lines)) assert.ok(told.has(l) || free(l), `${kind}: this line of the whole game is in no part: ${l}`)
      for (const r of s.rows.keys()) assert.ok(all.some(t => t.includes(`**${r}**`)), `${kind}: the row "${r}" is in no part`)
      assert.match(await ask(kind + ' animal door'), /^## animal: [^]*\n## door: /m)
      await assert.rejects(ask(kind + ' anmal'), e => e.refusal && /near it: animal/.test(e.message))
      for (const n of ['animal', 'door', 'light']) assert.ok(wanted('a fox gathers berries behind a locked gate before night falls').some(p => p.name === n), 'the idea names the part ' + n)
    }
    // The moves, whole poses and verbs that such a page names are those of the engine, each verb with a part that has it.
    if (whole) {
      const anim = f => read('engine/anim/' + f), moves = [...anim('moves.blood').matchAll(/^ {4}\("(\w+)", /gm)].map(m => m[1]), poses = [...anim('recipe.blood').matchAll(/^ {4}\("(\w+)", "/gm)].map(m => m[1])
      const verbs = new Map(); for (const [, part, verb] of anim('recipe.blood').matchAll(/Verb \{ part: "(\w+)", verb: "(\w+)"/g)) verbs.set(part, [...(verbs.get(part) ?? []), verb])
      const row = name => text.match(new RegExp('^\\| ' + name + ' \\| (.*) \\|$', 'm'))[1]
      const named = row('a move').match(/`act\(name\)`: ([\w ]+)/)[1].split(' '); assert.ok(named.length > 30); for (const m of named) assert.ok(moves.includes(m), kind + ' names the move ' + m)
      for (const p of row('a pose of your own').match(/a whole pose \(([\w ]+)\)/)[1].split(' ')) assert.ok(poses.includes(p), kind + ' names the pose ' + p)
      const by = row('a pose of your own').match(/Verbs: (.*)$/)[1].split(' · '); assert.ok(by.length >= 8)
      for (const l of by) { const [parts, list] = l.split(': '); for (const part of parts.split(', ')) for (const v of list.split(' ')) assert.ok(verbs.get(part)?.includes(v), `${kind}: ${part} has no verb ${v}`) }
    }
    else for (const k of ['Hero', 'Place', 'Light', 'Camera', 'Goal', 'Foes', 'Words', 'End', 'Sound', 'Keys']) assert.ok(text.includes('**' + k + '**'), kind + ' ' + k)
    assert.match(text, new RegExp('node skills/bones/game.mjs ' + kind + ' '))
    const printed = text.match(/node skills\/bones\/game.mjs \w+ (\w+)/)[1]
    const own = Object.values(files(kind, printed))
    // The files of a whole game are its page: read once. That page stands where the small game of drive.md stood,
    // which the first page now names for later: it counts with the second reading, not before the first line.
    if (!whole) assert.ok((own.some(f => text.includes(f.trimEnd())) || text.includes('what one changes first; the rest by its line')) && text.indexOf('```blood') < text.indexOf('**Hero**'), kind + ' begins with its game')
    // The road of a kind with a short page: that page and three of its parts. Of a file that a page shows in part only the lines it leaves out are read there.
    const seen = new Set(text.split('\n')), rest = f => f.split('\n').filter(l => !l.trim() || !seen.has(l)).join('\n')
    const path = whole ? [...common.filter(t => t !== drive), short] : [...common, text, ...own.filter(f => !text.includes(f.trimEnd())).map(rest)]
    for (const [, name] of (whole ? short : text).matchAll(/tools\/bones api ([\w.]+)`/g)) path.push(api(name))
    for (const [, topic] of (whole ? short : text).matchAll(/tools\/bones guide ([a-z ]+)`/g)) path.push(await ask(topic))
    const n = path.reduce((sum, s) => sum + letters(s), 0)
    const limit = whole ? WHOLE : 60000
    assert.ok(n < limit, kind + ' needs ' + n + ' letters (limit ' + limit + ')')
    paths.push(kind + ' ' + n)
    const total = n + (whole ? letters(drive) : 0) + own.reduce((sum, s) => sum + letters(s), 0) + replies.get(kind)
    assert.ok(total < 150000, kind + ' needs ' + total + ' letters with the reread and replies')
    totals.push(kind + ' ' + total)
    // Compile the line from the first page in its real scope as well.
    if (kind === 'third') {
      const line = demo.match(/```blood\n(if g\.k\.actions\.pressed[^\n]+)/)[1]
      const camera = demo.match(/camera: "orbit [^"]+"/)[0]
      game[name + '.blood'] = game[name + '.blood']
        .replace('let feet = g.hero.body.pos', line + '\n    let feet = g.hero.body.pos')
        .replace(/camera: "orbit [^"]+"/, camera)
    }
    // What the page tells beside its game is compiled inside it.
    if (whole) game[name + '.blood'] += '\n' + text.match(/```blood\n(fn Game\.also[^]*?)```/)[1].replaceAll(printed, name)
    put(name, game)
  }
  console.log('ok   letters including the new game, no engine source: ' + paths.join(', '))

  console.log('ok   with a second reading and measured command replies: ' + totals.join(', '))

  // The parameters on the signature supply the variables in the call. Test
  // in a game, so private fields and missing package qualifiers fail here.
  const name = scratch('answers'), packages = Object.values(all().by), code = {}, deps = new Map(), testDeps = []
  let count = 0, fields = 0, entries = 0, choices = 0
  for (const p of packages) {
    assert.ok(letters(api(p.name)) <= 4000, 'map of ' + p.name)
    // A program is nobody's dependency (Blood refuses its main there since 0.0.26): it is checked as it stands.
    if (p.name === 'hotload') { checked.add('engine/hotload'); entries++; continue }
    for (const folder of p.folders) {
      const n = folder.split(/[ /]/).at(-1)
      const text = p.lib ? readFileSync(join(libs(ROOT).find(l => l.name === n).dir, 'package.blood'), 'utf8') : read(folder + '/package.blood')
      const caps = /^\s*caps: (\[.*?\])/m.exec(text)?.[1]
      const dep = `Dep { name: "${n}", allow_ffi: true${p.lib ? ', source: .Blood' : ''}${caps ? ', caps: ' + caps : ''} }`
      if (n === 'tls') testDeps.push(dep)
      else deps.set(n, dep)
    }
    const types = new Set(p.items.filter(x => x.kind !== 'fn').map(x => x.name)), lines = ['namespace ' + name]
    for (const x of p.items) {
      const { code: example, scope, caller, entry } = sample(x)
      if (entry) { checked.add(entry); entries++; continue }
      const id = 'example_' + ++count
      if (caller) {
        assert.ok(read(caller).includes(example), caller + ' no longer uses ' + example)
        checked.add(caller)
        continue
      }
      const qualify = text => text.replace(/(?<![\w.])([A-Z]\w*)/g, word => {
        const type = (x.sub ?? '') + word
        return types.has(type) ? p.name + '.' + type : word
      })
      const wrapper = scope ? 'fn ' + id + qualify(scope.replace(/ requires .*/, '')) + ' { ' + example + ' }' : example.replace('use_it', id).replace('Services', 'Services' + count)
      lines.push(wrapper + ' // ' + p.name + '.' + x.name)
      if (x.kind === 'enum') {
        for (const f of x.fields.filter(f => f.text === f.name)) {
          const choice = sample(x, f)
          if (choice.code !== example) lines.push('fn choice_' + ++choices + choice.scope + ' { ' + choice.code + ' }')
        }
      }
      if (x.kind === 'struct') {
        const reads = x.fields.filter(f => f.pub).map(readField)
        if (!reads.length) continue
        const head = example.startsWith('fn use_it<') ? example.slice(0, -2) : 'fn use_it(value: ' + p.name + '.' + x.name + ') '
        lines.push(head.replace('use_it', 'fields_' + count) + '{\n' + reads.join('\n') + '\n}')
        fields += reads.length
      }
    }
    code[p.name + '_tests.blood'] = lines.join('\n') + '\n'
  }
  code['package.blood'] = `Package { name: "${name}", caps: [.Net, .Clock, .Env, .Stdio, .Random, .Fs, .Process, .Scheduler], ffi: Ffi { symbols: [] },
    deps: [${[...deps.values()].join(',\n')}], test_deps: [${testDeps.join(', ')}] }\n`
  put(name, code)
  const result = spawnSync('tools/blood', ['check', ...made, ...checked], { cwd: ROOT, encoding: 'utf8' })
  assert.equal(result.status, 0, result.error?.message || result.stdout + result.stderr)
  console.log(`ok   ${count} API examples, ${fields} fields, ${choices} further enum choices, ${entries} program entry points, ${games.length} games (${((performance.now() - start) / 1000).toFixed(1)} s)`)
} finally {
  for (const path of made) rmSync(join(ROOT, path), { recursive: true, force: true })
}
