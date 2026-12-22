// What only a Mac and Linux need: Savrion that starts with the short PATH of the Dock or a menu, and still finds what the
// user's shell adds; and a computer that stays awake while an agent works. Windows has none of this, so nothing runs there.
import { execFileSync } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, fact, shop, windows } from './lib.mjs'
import { answered } from './things.mjs'

const mac = process.platform === 'darwin'
const read = (f) => { try { return readFileSync(f, 'utf8') } catch { return '' } }

/// A home folder of its own, whose shell settings add a folder with programs. The test agent runs its commands with a
/// `powershell`, so one that stands only in there is found by those settings or not at all.
function home({ top }, { slow = '' } = {}) {
  const home = join(top, 'home'), tools = join(home, 'my tools/bin'); mkdirSync(tools, { recursive: true })
  const put = (name, text) => { writeFileSync(join(tools, name), text); chmodSync(join(tools, name), 0o755) }
  put('powershell', '#!/bin/sh\nexec /bin/sh -c "$4"\n')
  put('only-in-my-shell', '#!/bin/sh\necho "found by $PATH, in $LANG$LC_ALL$LC_CTYPE"\n')
  // As logind would, for the test of staying awake: it says when it begins and when it ends.
  if (!mac) put('systemd-inhibit', `#!/bin/sh\necho "held $*" >> "${home}/awake"\nwhile [ "\${1#--}" != "$1" ]; do shift; done\n"$@"\necho released >> "${home}/awake"\n`)
  const add = `echo Welcome back\n${slow}export PATH="$HOME/my tools/bin:$PATH"\n`
  writeFileSync(join(home, mac ? '.zprofile' : '.bashrc'), add)
  return { HOME: home, ZDOTDIR: home, SHELL: mac ? '/bin/zsh' : '/bin/bash', PATH: '/usr/bin:/bin:/usr/sbin:/sbin', LANG: undefined, LC_ALL: undefined, LC_CTYPE: undefined, TERM: undefined }
}
/// A chat in a folder of this test.
async function begin(t) { const dir = shop(join(t.top, 'shop')); await t.folder(dir, 'shop'); return dir }

export default windows ? [] : [
  ['programs of the user\'s own shell are found', async (t) => {
    const dir = await begin(t)
    await t.say('serve: only-in-my-shell > said.txt || It ran.'); await answered(t, /It ran/, 1)
    const said = read(join(dir, 'said.txt'))
    assert.match(said, /^found by .*my tools\/bin/, `the command wasn't found: ${said || 'nothing'}`)
    assert.match(said, /UTF-?8/i, 'letters with accents need a language')
    fact(`from a short PATH: ${said.trim()}`)
  }, { seed: (at) => home(at) }],

  ['a shell that never ends doesn\'t hold up the window', async (t) => {
    // `withWindow` waits 40 seconds for the start screen, and a flow that needs those is one that waited for the shell.
    const began = Date.now(); await begin(t); await t.say('hello there')
    await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'an answer', 15_000)
    fact(`an answer ${((Date.now() - began) / 1000).toFixed(1)} s after the window was there, with a shell that hangs`)
  }, { seed: (at) => home(at, { slow: 'sleep 600\n' }) }],

  ['awake while an agent works', async (t) => {
    const log = join(t.top, 'home/awake')
    const held = () => mac ? /PreventUserIdleSystemSleep.*Savrion: an agent works/.test(execFileSync('pmset', ['-g', 'assertions'], { encoding: 'utf8' })) : /^held/.test(read(log).trim().split('\n').at(-1))
    if (!mac && !existsSync('/run/systemd/seats')) { fact('not tried: no logind on this machine'); return }
    await begin(t); await t.engine('awake.set', { on: true, battery: true })
    assert.ok(!held(), 'nothing works yet')
    await t.say('serve: sleep 6 || Done sleeping.')
    await t.wait(held, 'it stays awake while the agent works', 15_000)
    await answered(t, /Done sleeping/, 1)
    await t.wait(() => !held(), 'it lets go after that', 15_000)
    if (!mac) assert.match(read(log), /--what=sleep:idle.*--who=Savrion/)
    fact('kept awake during the turn, and not after it')
  }, { seed: (at) => home(at) }],
]
