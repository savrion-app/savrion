// Plays the recorded session from the first start to the merge, only with keys and clicks, and then clicks and types at random.
// Nothing may break: no error, no empty screen. The same number gives the same clicks: node test/click.mjs 7, and 4 times slower: ... 7 4
import assert from 'node:assert/strict'
import { mkdtempSync, readdirSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { build, createLogger } from 'vite'
import { until, wait, withEdge } from './edge.mjs'

// The first screen waits for this file. What isn't needed right away loads later, see `part` in main.tsx and `reader` in md.tsx.
// Measured in the real app's build, not the recording's.
// The number is the one `npm run build` prints for it ("gzip: … kB", 1000 bytes to a kB, compressed by Vite itself), so the test
// and the build never disagree. Node's own gzip in KiB said 145 where Vite said 150.
const built = mkdtempSync(join(tmpdir(), 'savrion-size-')), said = []
const logger = { ...createLogger('silent'), info: (m) => { said.push(String(m)) } }
await build({ root: join(import.meta.dirname, '..'), customLogger: logger, logLevel: 'info', build: { outDir: built, emptyOutDir: true } })
const main = readdirSync(join(built, 'assets')).find((f) => /^index-.*\.js$/.test(f))
const told = said.join('\n').split('\n').find((l) => l.includes(main))?.match(/gzip:\s*([\d.]+)\s*kB/)
rmSync(built, { recursive: true, force: true })
assert.ok(told, `Vite says how large ${main} is`)
const kb = +told[1]
assert.ok(kb < 150, `the script of the first screen is ${kb.toFixed(2)} kB compressed, more than 150`)

// A new number each time, and numbers that once broke something, on a computer four times slower, as they broke then.
// SLOW=4 plays the new number four times slower too. When anything fails, the last line says how to play it again.
const seeds = process.argv[2] ? [[+process.argv[2], +(process.argv[3] ?? 1)]] : [[Date.now() % 100_000, +(process.env.SLOW ?? 1)], [90783, 4]]
process.on('exit', (code) => { if (code) console.error(`Played with: ${seeds.map(([n, slow]) => `node test/click.mjs ${n} ${slow}`).join(', or ')}`) })
const has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`

await withEdge(async (p) => {
  const t0 = Date.now()
  await p.size(1440, 900); await p.open('?empty&copies&speed=4&holdfollowup')
  await until(p, has('What do you want to work on?'), 'the first start')
  await p.run(() => dropFolder('C:\\Projects\\tidepool')); await until(p, `document.querySelector('.box')?.innerText.includes('tidepool')`, 'the box') // A folder, and work in its own copy
  await until(p, `document.querySelector('textarea')`, 'the message box'); await wait(100)
  await p.type('A parent was charged twice. Find out why and fix it'); await p.key('Enter')
  await until(p, has('1 of 2'), 'the question'); await p.key('Enter'); await wait(200)
  assert.ok(await p.run(has('1 of 2')), 'a card that just came up takes no answer'); await wait(600)
  await p.key('Enter'); await until(p, has('2 of 2'), 'the second part'); await wait(700)
  await p.key('1', { alt: true }); await p.key('2', { alt: true }); await p.key('Enter')
  await until(p, has('Run this command?'), 'the permission'); await wait(700)
  await p.key('Enter'); await wait(300)
  assert.ok(await p.run(has('Run this command?')), 'Enter never allows a command')
  await p.key('1', { alt: true }); await until(p, has('are now charged once'), 'the answer', 40_000)
  await until(p, `document.querySelector('.nav.task svg[aria-label=Ready]')`, 'ready')
  await p.type('Why is that?'); await p.key('Enter'); await until(p, `document.querySelector('.send.run')`, 'work'); await p.key('Escape')
  await until(p, has('You stopped Claude'), 'stopped'); await wait(700); await p.key('1', { alt: true }); await until(p, `document.querySelector('.nav.task svg[aria-label=Ready]')`, 'ready again', 40_000)
  await p.run(() => document.querySelector('.sum').click()); await until(p, `document.querySelector('.work-in .line')`, 'the steps, opened')
  await p.run(() => document.querySelector('.panel .b.pri').click())
  await until(p, has('4 files not read yet'), 'the review'); await wait(300)
  await p.run(() => document.activeElement.blur())
  for (let i = 0; i < 4; i++) { await p.key('e'); await wait(80) }
  await until(p, `!${has('not read yet')}`, 'all read'); await p.key('M', { ctrl: true, shift: true }); await until(p, has('Nothing is merged yet'), 'the 10 seconds')
  await p.key('z'); await until(p, `!${has('Nothing is merged yet')}`, 'undone'); await wait(100)
  await p.key('M', { ctrl: true, shift: true }); await until(p, has('Merged into main'), 'merged', 15_000)
  assert.deepEqual(p.errors, [])
  console.log(`Played from the first start to the merge in ${Math.round((Date.now() - t0) / 1000)} s`)

  // A command that hides its real work under empty lines, behind a long line and with turned letters.
  for (const [w, h] of [[1440, 900], [480, 400]]) {
    await p.size(w, h); await p.open('?odd&still'); await until(p, `document.querySelector('.show-side, .nav.task')`, 'the window'); await wait(300); await p.run(() => document.querySelector('.show-side')?.click()); await wait(200)
    await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title === 'Try the migration')`, 'the task'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title === 'Try the migration').click())
    await until(p, `document.querySelector('.unseen')`, 'the lines out of sight'); await wait(700)
    const card = () => p.run(() => ({ text: document.querySelector('.cmd').innerText, more: document.querySelector('.unseen')?.innerText, off: document.querySelector('.card > .acts .b').innerText.startsWith('Read the rest first'), open: document.querySelector('.cmd').classList.contains('all') }))
    const a = await card()
    assert.match(a.more, /^\d+ more lines$/); assert.equal(a.off, true); assert.equal(a.open, false); assert.match(a.text, /; rm -rf \[U\+202E\]\/gpj\.daol ~\[U\+200B\]/)
    await p.run(() => document.querySelector('.card > .acts .b').click()); await wait(100); assert.ok(await p.run(has('Run this command?')), 'a click on Allow is no yes yet'); assert.equal((await card()).open, true, 'it opens the rest, as Alt 1 does')
    await p.key('1', { alt: true }); await wait(50); await p.key('1', { alt: true }); await wait(200)
    assert.ok(await p.run(has('Run this command?')), 'the key first opens the lines, and twice fast is not a yes')
    // A small window needs a few pages.
    for (let i = 0; i < 4 && (await card()).more; i++) {
      const before = await p.run(() => { const b = document.querySelector('.unseen'); const n = b?.innerText; b?.click(); return n })
      if (before) await until(p, `document.querySelector('.unseen')?.innerText !== ${JSON.stringify(before)}`, 'the next page of the command', 3000)
    }
    assert.equal((await card()).more, undefined); assert.equal((await card()).off, false)
    await wait(600); await p.key('1', { alt: true }); await until(p, `!document.querySelector('.cmd')`, 'allowed after all')
  }
  assert.deepEqual(p.errors, [])
  console.log('A command can not hide a part of itself')

  const keys = [['Enter'], ['Escape'], ['ArrowUp'], ['ArrowDown'], ['n', { ctrl: true }], ['j', { ctrl: true }], ['b', { ctrl: true }], ['b', { ctrl: true, alt: true }], ['o', { ctrl: true }], ['m', { alt: true }], ['1', { alt: true }], ['2', { alt: true }], ['ArrowLeft', { alt: true }], ['ArrowRight', { alt: true }], ['F2'], ['F6'], ['F7'], ['e'], ['c'], ['s'], ['z'], ['PageUp'], ['PageDown'], ['/', { ctrl: true }], ['Tab', { ctrl: true }], ['Enter', { ctrl: true }]]
  for (const [first, slow] of seeds) {
    let seed = first
    const rnd = (n) => { seed = (seed * 1103515245 + 12345) % 2 ** 31; return Math.floor((seed / 2 ** 31) * n) }
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: slow })
    const log = []
    try {
      for (let round = 0; round < 4; round++) {
        const [w, h] = [[1440, 900], [900, 640], [480, 400], [2560, 1440]][round]
        await p.size(w, h); await p.open('?full&speed=6'); await wait(300)
        // On a slow start the title bar and clock appear before the first task list arrives.
        await until(p, `document.querySelector('.box textarea') && document.querySelector('.nav.task, .show-side')`, `the message box and sidebar at ${w}×${h}`)
        for (let i = 0; i < 150; i++) {
          const what = rnd(10)
          if (what < 6) {
            const r = await p.run((n) => {
              const all = [...document.querySelectorAll('button,[role=slider],textarea')].filter((x) => x.checkVisibility() && !x.closest('.wins')), top = all.filter((x) => { const b = x.getBoundingClientRect(), y = document.elementFromPoint(b.x + b.width / 2, b.y + b.height / 2); return y && x.contains(y) })
              const el = top[n % top.length]; if (!el) return null
              const b = el.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2, el.getAttribute('aria-label') || el.textContent.slice(0, 30)]
            }, rnd(1e6))
            if (!r) continue
            log.push('click ' + r[2]); const at = { x: r[0], y: r[1], button: rnd(8) ? 'left' : 'right', clickCount: 1 }
            await p.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', ...at }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', ...at })
          } else if (what < 8) { const k = keys[rnd(keys.length)]; log.push('key ' + JSON.stringify(k)); await p.key(...k) }
          else if (what < 9) { log.push('type'); await p.type(['hello ', 'a`b` **c**\n', 'ü漢字🙂', 'x'.repeat(300)][rnd(4)]) }
          else { log.push('wheel'); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseWheel', x: rnd(w), y: rnd(h), deltaX: 0, deltaY: rnd(2000) - 1000 }) }
          if (i % 5 === 0) { await wait(30); assert.equal(await p.run(() => !document.querySelector('.app') ? 'no window' : document.body.innerText.length <= 20 ? 'an empty screen ' + JSON.stringify({ view: localStorage.view, text: document.body.innerText, sections: Array.from(document.querySelectorAll('.app > *, .body > *, .chat > *'), e => e.className), focus: document.activeElement?.tagName }) : document.body.innerText.includes('This screen broke') ? document.querySelector('.raw')?.textContent ?? 'broke' : ''), '', 'the screen is empty or broken') }
          assert.deepEqual(p.errors, [])
        }
      }
    } catch (e) { console.error(`Start number ${first}${slow > 1 ? `, ${slow} times slower` : ''}. The last steps were:\n${log.slice(-12).join('\n')}`); throw e }
  }
  await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 })
  console.log(`600 random clicks and keys in 4 sizes, ${seeds.length === 1 ? 'once' : `${seeds.length} times`}: nothing broke`)
})
