// What the page does in the WebKit of a Mac and of Linux: boxes that grow, what can be selected, its words and keys, and its menus.
import { spawnSync } from 'node:child_process'
import { assert, fact, sleep, str, windows } from './lib.mjs'
import { still } from './things.mjs'

const mac = process.platform === 'darwin', BOX = '.box textarea'
const middle = (t, s) => t.run((s) => { const r = [...document.querySelectorAll(s)].find((e) => e.checkVisibility()).getBoundingClientRect(); return [r.x + Math.min(40, r.width / 2), r.y + Math.min(12, r.height / 2)] }, s)
/// Every visible word, title and label that names a key or a program of another system.
const strange = (t) => t.run((mac) => {
  const wrong = mac ? /\b(Ctrl(?! (`|Tab))|Alt|Explorer|Windows|file manager)\b/ : /\b(Cmd|Explorer|Finder|Windows|macOS)\b/, all = []
  // Settings gives each key its own cap. Ctrl ` and Ctrl Tab stay Ctrl on a Mac too, as in the pattern above.
  const its = (e) => mac && e.tagName === 'KBD' && e.textContent === 'Ctrl' && ['`', 'Tab'].includes(e.nextElementSibling?.textContent)
  for (const e of document.querySelectorAll('button, kbd, .kbd, .menu *, [title], [aria-label], .set-page *')) if (e.checkVisibility() && !its(e)) for (const x of [e.children.length ? '' : e.textContent, e.title, e.ariaLabel, e.placeholder]) if (x && wrong.test(x)) all.push(x.trim().slice(0, 120))
  return [...new Set(all)]
}, mac)
const answered = async (t) => { await t.say('hello there'); await t.wait(() => t.events().some((e) => e.type === 'turn.done'), 'the answer', 40_000); await t.until(`!!document.querySelector('.title h1') && !!document.querySelector('.md')`, 'the chat is open'); await still(t) }

export default windows ? [] : [
  ['the page in WebKit', async (t) => {
    fact(`${await t.run('navigator.userAgent')}; field-sizing: ${await t.run(`CSS.supports('field-sizing', 'content')`)}`)
    await answered(t)

    // A box as high as its text.
    const high = () => t.run((s) => document.querySelector(s).getBoundingClientRect().height, BOX), small = await high(), line = await t.run((s) => Number.parseFloat(getComputedStyle(document.querySelector(s)).lineHeight), BOX)
    await t.run((s) => document.querySelector(s).focus(), BOX); await t.main.type(Array.from({ length: 10 }, (_, i) => `Line ${i + 1}`).join('\n'))
    // A page that draws in software needs a moment.
    const steady = async () => { for (let last = -1, n = 0; n < 40; n++, await sleep(150)) { const now = await high(); if (now === last) return now; last = now } throw new Error('the box keeps moving') }
    await sleep(300); const from = Date.now(); while (await high() < 5 * line && Date.now() - from < 8000) await sleep(100)
    const big = await steady(); fact(`the box had its height after ${Date.now() - from + 300} ms`); assert.ok(big >= 10 * line && big < 13 * line, `ten lines of ${line} make it ${big} high`)
    assert.ok(await t.run((s) => { const e = document.querySelector(s); return e.scrollHeight <= e.clientHeight + 1 }, BOX), 'all ten lines are in sight')
    await t.shot('the page in WebKit, ten lines')
    await t.run((s) => { document.querySelector(s).select(); document.execCommand('delete') }, BOX); await sleep(300); assert.equal(await steady(), small, 'small again')

    // Dragging over the page selects the answer, not the buttons.
    const select = (s) => t.run((s) => { const c = getComputedStyle([...document.querySelectorAll(s)].find((e) => e.checkVisibility())); return c.userSelect || c.webkitUserSelect }, s)
    assert.equal(await select('.side .nav'), 'none', 'a button in the sidebar'); assert.equal(await select('.md'), 'text', 'an answer')

    // Our own menu, once.
    const [x, y] = await middle(t, '.md')
    await t.run(() => { const r = document.createRange(); r.selectNodeContents(document.querySelector('.md')); getSelection().removeAllRanges(); getSelection().addRange(r) })
    await t.main.right(x, y); await t.until(`document.querySelectorAll('.menu').length === 1`, 'one menu'); await sleep(700)
    assert.equal(await t.run(`document.querySelectorAll('.menu').length`), 1)
    const keys = await t.run(`[...document.querySelectorAll('.menu .mi-r')].map((e) => e.textContent)`); assert.ok(keys.includes(mac ? 'Cmd C' : 'Ctrl C'), str(keys))
    assert.deepEqual(await strange(t), [], 'words of another system'); await t.shot('the page in WebKit, a right click'); try { t.w.screen(`${process.env.E2E_OUT ?? '.'}/the page in WebKit, a right click.screen.png`) } catch (e) { fact(e.message) }
    await t.key('Escape'); await t.until(`!document.querySelector('.menu')`, 'the menu is gone')

    // The settings, page by page.
    await t.click('.side-b .nav', 'Settings'); await t.until(`!!document.querySelector('.set-page')`, 'the settings')
    const wrong = []
    for (const name of await t.run(`[...document.querySelectorAll('.side-l .nav')].map((e) => (e.ariaLabel || e.title || e.innerText).trim()).filter(Boolean)`)) {
      await t.click('.side-l .nav', name); await sleep(500)
      for (const w of await strange(t)) wrong.push(`${name}: ${w}`)
      await t.shot(`settings, ${name}`)
      // The pages inside this one, each opened from its own line.
      for (const at of await t.run(`[...document.querySelectorAll('[data-into]')].map((e) => e.dataset.into)`)) {
        await t.click('.side-l .nav', name); await t.click(`[data-into=${str(at)}]`); await t.until(`!document.querySelector(${str(`[data-into=${str(at)}]`)})`, `${at} is open`); await sleep(500)
        for (const w of await strange(t)) wrong.push(`${name}, ${at}: ${w}`)
        await t.shot(`settings, ${name}, ${at}`)
      }
    }
    assert.deepEqual(wrong, [], 'words of another system in the settings')
  }],

  ['the menu of a text box', async (t) => {
    await answered(t)
    await t.run((s) => document.querySelector(s).focus(), BOX); await t.main.type('Some words'); const [x, y] = await middle(t, BOX)
    const free = await t.main.right(x, y); await sleep(1200)
    // The picture is taken before anything else is asked, because on Linux the menu can hold the mouse and the keys.
    try { t.w.screen(`${process.env.E2E_OUT ?? '.'}/the menu of a text box, open.screen.png`) } catch (e) { fact(e.message) }
    if (!mac) spawnSync('xdotool', ['key', 'Escape'], { timeout: 5000 })
    if (mac) assert.equal(free, true, 'the page leaves this right click to WebKit')
    assert.equal(await t.run(`document.querySelectorAll('.menu').length`), 0, 'no menu of the page')
  }],
]
