// What a Mac makes of quotes, dashes and dots. With the keys of the system, as a hand presses them: only then WebKit changes them.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, fact, hosted, sleep, str } from './lib.mjs'
import { chat, open, sees } from './things.mjs'

const BOX = '.box textarea', SHIFT = 0x20000, CMD = 0x100000
const run = (f, ...a) => execFileSync(f, a, { encoding: 'utf8', timeout: 60_000, stdio: ['ignore', 'pipe', 'inherit'] })
const CODES = { a: 0, s: 1, d: 2, f: 3, h: 4, g: 5, z: 6, x: 7, c: 8, v: 9, b: 11, q: 12, w: 13, e: 14, r: 15, y: 16, t: 17, o: 31, u: 32, i: 34, p: 35, '\n': 36, l: 37, j: 38, "'": 39, k: 40, n: 45, m: 46, '.': 47, ' ': 49, '-': 27, 1: 18 }
const HELD = { '"': 39, '{': 33, '}': 30, ':': 41 }
/// Each is the number of a key and what is held with it.
const press = (keys) => run('osascript', '-l', 'JavaScript', '-e', `ObjC.import('CoreGraphics'); for (const [code, held] of ${str(keys)}) for (const down of [true, false]) { const e = $.CGEventCreateKeyboardEvent($(), code, down); $.CGEventSetFlags(e, held); $.CGEventPost(0, e); delay(0.03) }`)
const keysOf = (text) => [...text].map((c) => { assert.ok(c in HELD || c in CODES, `no key for ${c}`); return c in HELD ? [HELD[c], SHIFT] : [CODES[c], 0] })
const typed = (text) => press(keysOf(text)), pasted = (text) => { execFileSync('pbcopy', { input: text }); press([[CODES.v, CMD]]) }
const LINES = ['git commit -m "one two" ', "echo 'one two' ", "it's done ", 'npm test -- --force ', 'wait... ', '{"prompt":"a fox"}'], SHORT = 'qqz', LONG = 'my own words'

export default process.platform !== 'darwin' ? [] : [
  ['what you type on a Mac stays as you type it', async (t) => {
    const wrong = [], same = (where, now, line) => { const good = now.trimEnd() === line.trimEnd(); fact(`${where}: ${str(line)} ${good ? 'stays the same' : `became ${str(now)}`}`); if (!good) wrong.push(`${where}: ${str(line)} became ${str(now)}`) }
    const empty = async () => { await t.run((s) => { const e = document.querySelector(s); e.focus(); e.select(); document.execCommand('delete') }, BOX); await sleep(300) }, box = () => t.run((s) => document.querySelector(s).value, BOX)
    const dir = await chat(t, { 'notes.txt': 'First line\n', 'README.md': 'First line\n' })
    // The Mac looks at a word a moment after it ends.
    for (const [how, put] of [['typed', typed], ['pasted', pasted]]) for (const line of LINES) { await empty(); put(line); await sleep(1700); same(`the message box, ${how}`, await box(), line) }
    // What you taught the Mac yourself goes on.
    await empty(); typed(`${SHORT} `); await sleep(1700); same('a text replacement of your own', await box(), LONG); await empty()
    // Only for this run: does the Mac correct words by itself?
    for (const line of ['git psuh origin teh branch ', 'npm isntall recieve ', '- one ', '1. one ']) { typed(line); await sleep(2500); fact(`words with a mistake: ${str(line)} ${(await box()).trimEnd() === line.trimEnd() ? 'stay' : `BECAME ${str(await box())}`}`); await empty() }

    for (const name of ['notes.txt', 'README.md']) {
      const disk = () => readFileSync(join(dir, name), 'utf8')
      await open(t, name); await t.click('.fp .b', 'Change this file'); await t.until(`!!document.querySelector('.ed .cm-content')`, 'the editor', 20_000); await sleep(500)
      await t.run(`document.querySelector('.ed .cm-content').focus()`); press([[CODES.a, CMD], [51, 0]]); await sleep(300)
      for (const line of LINES) { typed(line); await sleep(1700); typed('\n') }
      pasted(LINES[0]); await sleep(1700); press([[CODES.s, CMD]]); await sees(t, 'Saved', '.fp header'); await t.wait(() => !disk().startsWith('First'), `${name} on the disk`)
      const now = disk().split('\n'); LINES.forEach((line, i) => same(`${name} on the disk, typed`, now[i] ?? '', line)); same(`${name} on the disk, pasted`, now[LINES.length] ?? '', LINES[0])
      // Only for this run: a line that begins as a list.
      if (name === 'README.md') for (const line of ['\n- one ', '\n1. one ']) { typed(line); await sleep(2500); const now = await t.run(() => document.querySelector('.ed .cm-content').cmTile?.view?.state.doc.toString() ?? [...document.querySelectorAll('.ed .cm-line')].map((e) => e.textContent).join('\n')); fact(`${name}, a list: ${str(line)} ${now.endsWith(line) ? 'stays' : `BECAME ${str(now.slice(-60))}`}`);  }
    }
    assert.deepEqual(wrong, [])
  }, { limit: 300, seed: () => { assert.ok(hosted, 'this writes a setting of the Mac, so only on a machine of GitHub'); run('defaults', 'write', '-g', 'NSUserDictionaryReplacementItems', '-array', `{on=1;replace=${SHORT};with="${LONG}";}`) } }],
]
