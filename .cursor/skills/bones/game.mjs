// node skills/bones/game.mjs third my_game
// Play the printed edits on a fresh starter. Only writes a new folder.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { ROOT } from '../../tools/agent/core.mjs'
import { empty } from '../../tools/agent/empty.mjs'
import { games } from '../../tools/agent/guide.mjs'

export function files(kind, name) {
  if (!games.includes(kind) || !/^[a-z][a-z_0-9]{1,30}$/.test(name ?? '')) throw Error('Choose ' + games.join(', ') + ' and a new game name in small letters.')
  const page = readFileSync(join(ROOT, 'skills/bones/references', kind + '.md'), 'utf8')
  const main = name + '.blood', scene = 'assets/world.scene'
  const game = Object.fromEntries(empty(name, kind))
  // A page that prints its files whole: each stands under its name. The name the page prints becomes the one asked for.
  const printed = page.match(/node skills\/bones\/game.mjs \w+ (\w+)/)?.[1], whole = [...page.matchAll(/^`([\w/.]+)`\n```(?:blood|text)\n([\s\S]*?)^```/gm)]
  if (whole.length) {
    delete game[name + '_tests.blood']
    for (const [, f, text] of whole) game[f.replaceAll(printed, name)] = text.replaceAll(printed, name)
    return game
  }
  // Each instruction names the exact text to replace, or a line to insert
  // after. Only the displayed lines are interpreted, never arbitrary code.
  for (const line of page.split('\n').filter(l => l.startsWith('- **') || l.startsWith('  In Blood '))) {
    const file = line.includes('** Scene ') ? scene : main
    const edits = [...line.matchAll(/`([^`]+)` (→|↓) `([^`]+)`/g)]
    if (!edits.length) throw Error('Missing edit: ' + line)
    for (const [, from, how, to] of edits) {
      if (file === scene && from === 'end of scene') {
        game[file] += '\n' + to.replaceAll('\\n', '\n') + '\n'
        continue
      }
      const parts = game[file].split(from)
      if (parts.length !== 2) throw Error(file + ' needs one match for ' + from)
      const indent = parts[0].split('\n').pop().match(/^ */)[0]
      game[file] = parts[0] + (how === '↓' ? from + '\n' + indent : '') + to.replaceAll('\\n', '\n' + indent) + parts[1]
    }
  }
  return game
}
export function make(kind, name) {
  const game = files(kind, name), dir = join(ROOT, 'games', name)
  if (['engine', 'organs'].some(d => existsSync(join(ROOT, d, name))) || ['main', 'std', 'math', 'kv', 'image', 'tls', 'toml'].includes(name)) throw Error('That package name is taken.')
  mkdirSync(dir)
  for (const [f, text] of Object.entries(game)) {
    mkdirSync(dirname(join(dir, f)), { recursive: true })
    writeFileSync(join(dir, f), text, { flag: 'wx' })
  }
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [, , kind, name] = process.argv
  try { make(kind, name); console.log(`Made games/${name}. Try tools/bones check ${name}, then tools/bones run ${name}.`) }
  catch (e) { console.error(e.code === 'EEXIST' ? 'That name is taken. Choose a new name.' : e.message); process.exitCode = 1 }
}
