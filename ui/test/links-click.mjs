// A web address you can press: in your own message, one that waits, what a command said, what went wrong and a side question, by
// the rules of an answer. With SHOTS=<folder> it saves pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
const LONG = 'https://docs.example.com/' + 'a-very-long-part-of-an-address/'.repeat(6) + '?with=questions&and=more#here'
const MINE = 'Look at https://docs.example.com/guide, (https://github.com/tide/tidepool/pull/412) and http://localhost:5173/. Mail me@example.com **not bold**'
await withEdge(async (p) => {
  const there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const link = (within, t) => `[...document.querySelectorAll(${str(within + ' a[href]')})].find((a) => a.innerText.startsWith(${str(t)}))`
  const at = async (js) => { await until(p, js, js); return p.run(`(() => { const e = ${js}; e.scrollIntoView({ block: 'center' }); const r = e.getClientRects()[0]; return [r.x + r.width / 2, r.y + r.height / 2] })()`) }
  const mouse = (type, [x, y], o = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...o })
  const press = async (js, o = {}) => { const xy = await at(js); await mouse('mouseMoved', xy, { button: 'none' }); await mouse('mousePressed', xy, o); await mouse('mouseReleased', xy, o); await wait(150) }
  const button = (within, t) => `[...document.querySelectorAll(${str(within)})].find((b) => b.innerText.trim().startsWith(${str(t)}))`
  const opened = () => p.run(`(window.opened ??= []).splice(0)`), asks = '[role=dialog][aria-label="Open this website?"]'
  const look = (js) => p.run(`(() => { const s = getComputedStyle(${js}); return { color: s.color, line: s.textDecorationColor, kind: s.textDecorationLine } })()`)
  const open = async (title, { w = 1366, h = 820, theme = 'dark', q = '' } = {}) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': theme }); await p.open(`?full&still${q}`); await until(p, `document.querySelector('.nav.task, .show-side')`, 'the window'); await wait(300)
    // What a command said gets an address in it.
    await p.run(() => { const copy = window.structuredClone; window.structuredClone = (v, o) => { const r = copy(v, o), ok = r?.result?.ok; if (ok?.is === 'events') for (const e of ok.events) if (e.type === 'step.done' && e.data.step.kind === 'command') e.data.output = 'npm error network https://registry.example.org/react failed\n  Local: http://localhost:5173/\n' + (e.data.output ?? ''); return r } })
    if (!await p.run(`!!document.querySelector('.nav.task')`)) await p.run(() => document.querySelector('.show-side').click())
    await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith(${str(title)}))`, title); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), title)
    await until(p, `document.querySelector('.review .bar, .dock .box textarea')`, 'the task'); await wait(300)
    if (await p.run(`!!document.querySelector('.review .bar')`)) await press(button('.review .bar .b', 'Chat'))
    await there('.dock .box textarea')
  }
  const send = async (t) => { await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type(t); await p.key('Enter'); await wait(300) }
  const shot = async (n) => { if (shots) { await wait(300); writeFileSync(join(shots, `links-${n}.png`), await p.shot()) } }
  const fits = (s) => p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(-1), r = e.getBoundingClientRect(); return e.scrollWidth <= e.clientWidth + 1 && r.right <= innerWidth && r.left >= 0 })()`)
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }
  const clear = 'rgba(0, 0, 0, 0)'

  await part('your own message: what is a link, and how it looks', async () => {
    await open('Where do we round'); await send(MINE); await until(p, link('.bubble', 'https://docs'), 'the link')
    assert.deepEqual(await p.run(`[...document.querySelectorAll('.bubble a[href]')].map((a) => [a.innerText, a.getAttribute('href')])`), [['https://docs.example.com/guide', 'https://docs.example.com/guide'], ['https://github.com/tide/tidepool/pull/412', 'https://github.com/tide/tidepool/pull/412'], ['http://localhost:5173/', 'http://localhost:5173/'], ['me@example.com', 'mailto:me@example.com']])
    assert.equal(await p.run(`[...document.querySelectorAll('.bubble')].at(-1).innerText`), MINE, 'every sign as you wrote it'); assert.equal(await p.run(`document.querySelectorAll('.bubble strong').length`), 0)
    const mine = link('.bubble', 'https://docs'), rest = await look(mine); assert.equal(rest.color, await p.run(() => { const e = document.createElement('i'); e.style.color = 'var(--lnk)'; document.body.append(e); const c = getComputedStyle(e).color; e.remove(); return c }), 'the blue of addresses, also on glass'); assert.equal(rest.line, clear, 'no line at rest')
    await mouse('mouseMoved', await at(mine), { button: 'none' }); await wait(100); assert.equal((await look(mine)).line, rest.color, 'a line under the pointer')
    const answer = link('.md', 'the rule'); assert.equal((await look(answer)).color, rest.color, 'the same blue in an answer')
    assert.equal(await p.run(`(() => { const e = document.querySelector('.md .path, .md code'); return getComputedStyle(e).color === getComputedStyle(${answer}).color })()`), false, 'a file keeps its own look')
  })
  await part('it asks first for a site you never went to, and only once', async () => {
    await opened(); await press(link('.bubble', 'https://docs')); await there(asks); assert.match(await p.run(`document.querySelector(${str(asks)}).innerText`), /https:\/\/docs\.example\.com\/guide/); assert.deepEqual(await opened(), [])
    await p.key('Escape'); await until(p, `!document.querySelector(${str(asks)})`, 'Esc'); assert.deepEqual(await opened(), [])
    // With the keyboard.
    await p.run(`${link('.bubble', 'https://docs')}.previousSibling; (() => { const b = document.createElement('button'); b.id = 'before'; ${link('.bubble', 'https://docs')}.before(b); b.focus() })()`); await p.key('Tab'); await p.run(() => document.querySelector('#before').remove())
    const on = await p.run(() => [document.activeElement.tagName, document.activeElement.innerText]); assert.deepEqual(on, ['A', 'https://docs.example.com/guide']); assert.notEqual((await look('document.activeElement')).line, clear, 'a line for the keyboard')
    await p.key('Enter'); await there(asks); await press(button(asks + ' .b', 'Open')); assert.deepEqual(await opened(), ['https://docs.example.com/guide'])
    await press(link('.bubble', 'https://docs')); assert.deepEqual(await opened(), ['https://docs.example.com/guide'], 'not asked again')
    await press(link('.bubble', 'https://github')); assert.deepEqual(await opened(), ['https://github.com/tide/tidepool/pull/412'], 'a known site opens at once')
    await press(link('.bubble', 'me@')); await there(asks); await p.key('Escape'); await until(p, `!document.querySelector(${str(asks)})`, 'Esc'); assert.deepEqual(await opened(), [])
  })
  await part('right click, selecting and copying', async () => {
    await p.run(() => { window.copied = []; navigator.clipboard.writeText = async (t) => { window.copied.push(t) } })
    await press(link('.bubble', 'https://docs'), { button: 'right' }); await there('.menu'); assert.ok(await p.run(button('.menu .mi', 'Open docs.example.com in your browser') + '?.innerText')); await press(button('.menu .mi', 'Copy link')); assert.deepEqual(await p.run('window.copied'), ['https://docs.example.com/guide']); assert.deepEqual(await opened(), [])
    // A drag over the address selects it, and opens nothing.
    const r = await p.run(`(() => { const r = ${link('.bubble', 'https://docs')}.getClientRects()[0]; return [r.left + 4, r.right - 4, r.top + r.height / 2] })()`)
    await mouse('mouseMoved', [r[0], r[2]], { button: 'none' }); await mouse('mousePressed', [r[0], r[2]]); for (let k = 1; k <= 6; k++) await mouse('mouseMoved', [r[0] + ((r[1] - r[0]) * k) / 6, r[2]], { buttons: 1 }); await mouse('mouseReleased', [r[1], r[2]]); await wait(150)
    assert.ok('https://docs.example.com/guide'.includes(await p.run('getSelection().toString()')) && (await p.run('getSelection().toString().length')) > 15, 'words of the address'); assert.equal(await p.run(`!!document.querySelector(${str(asks)})`), false); assert.deepEqual(await opened(), [])
    await p.run(() => { const b = [...document.querySelectorAll('.bubble')].at(-1); getSelection().selectAllChildren(b) }); assert.equal(await p.run('getSelection().toString().trim()'), MINE, 'copied as you wrote it'); await p.run('getSelection().removeAllRanges()')
  })
  await part('a page of this computer opens in the browser tab', async () => { await press(link('.bubble', 'http://localhost')); await until(p, `document.querySelector('[data-tab=web][aria-selected=true]')`, 'the browser tab'); assert.deepEqual(await opened(), []) })
  await part('a message that waits, with a quote', async () => {
    await open('Upgrade to Vite'); await p.run(() => document.querySelector('.dock .box textarea').focus()); await p.type('First read https://docs.example.com/later.'); await p.key('Enter'); await until(p, link('.waits .bubble', 'https://docs.example.com/later'), 'the link in it')
    assert.equal(await p.run(`${link('.waits .bubble', 'https://docs.example.com/later')}.getAttribute('href')`), 'https://docs.example.com/later'); await press(link('.waits .bubble', 'https://docs')); await there(asks); await p.key('Escape'); await shot('waits')
  })
  await part('what a command said, what went wrong and a side question', async () => {
    await open('Fix double'); await p.run(() => { for (const b of document.querySelectorAll('.work-in > button, .work > button, .line[aria-expanded=false]')) if (b.getAttribute('aria-expanded') === 'false') b.click() }); await wait(300)
    await p.run(() => { for (const b of document.querySelectorAll('.step .line[aria-expanded=false]')) b.click() }); await until(p, link('.out', 'https://registry'), 'the address in the output'); await p.settled()
    await press(link('.out', 'https://registry')); await there(asks); await p.key('Escape'); await shot('output')
    await p.run(() => window.failed('Fix double', { kind: 'other', text: 'The service is down. See https://status.example.com/now', detail: 'HTTP 503 from https://api.example.com/v1/messages' }))
    await until(p, link('.halt-r', 'https://status'), 'the address in the error'); await press(button('.halt-a .b', 'Details')); await until(p, link('.halt-r pre', 'https://api'), 'the address in the details'); await shot('error')
    await press(`document.querySelector('.title [aria-label="More for this task"]')`); await press(button('.menu .mi', 'Ask on the side')); await there('.as-b textarea'); await p.run(() => document.querySelector('.as-b textarea').focus()); await p.type('Is https://docs.example.com/side right?'); await p.key('Enter'); await until(p, link('.as-q', 'https://docs.example.com/side'), 'the address in the question')
  })
  await part('comments on a pull request', async () => {
    // Overview can still stand there after the press, with a row of the same look. Only a pull request says who made it.
    const pull = '.ov-need.open:has(.gh-by) .ov-n'
    await p.size(1366, 820); await p.open('?full&still'); await until(p, `[...document.querySelectorAll('.nav.task')].length`, 'tasks')
    await p.run(() => { const copy = window.structuredClone; window.structuredClone = (v, o) => { const r = copy(v, o), ok = r?.result?.ok; if (ok?.is === 'pull') for (const c of ok.page?.comments ?? ok.pull?.comments ?? []) c.text += ' See https://docs.example.com/comment.'; return r } })
    await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.startsWith('Overview')).click()); await press(button('.title button, .title [role=tab]', 'Pull requests')); await there(pull); await p.run((s) => document.querySelector(s).click(), pull); await there('.gh-p')
    await until(p, `document.querySelector('.gh-said .md, .gh-p .md')`, 'what someone wrote'); const a = await p.run(`document.querySelectorAll('.gh-p .md a[href]').length`); console.log(`     ${a} addresses in it`)
  })
  for (const [w, big] of [[480, false], [480, true], [1366, false]]) await part(`a very long address, ${w} wide${big ? ', text 200%' : ''}`, async () => {
    await open('Where do we round', { w, h: 800 }); if (big) await p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) }); await wait(200)
    await send(LONG); await until(p, link('.bubble', 'https://docs'), 'the link'); assert.equal(await p.run(`${link('.bubble', 'https://docs')}.getAttribute('href')`), LONG); assert.ok(await fits('.bubble'), 'inside the bubble'); assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth)); await shot(`long-${w}${big ? '-200' : ''}`)
  })
  await part('high contrast keeps a line under it', async () => {
    await open('Where do we round'); await send(MINE); await until(p, link('.bubble', 'https://docs'), 'the link'); await p.run(() => { document.documentElement.dataset.contrast = 'high' }); assert.notEqual((await look(link('.bubble', 'https://docs'))).line, clear)
    await p.run(() => { delete document.documentElement.dataset.contrast }); await p.media({ 'forced-colors': 'active' }); assert.notEqual((await look(link('.bubble', 'https://docs'))).line, clear); assert.equal((await look(link('.bubble', 'https://docs'))).kind, 'underline'); await p.media({ 'forced-colors': 'none' })
  })
  if (shots) for (const theme of ['dark', 'light']) {
    await open('Where do we round', { theme }); await p.run(() => window.answered('Where do we round', 'It is in the [rounding guide](https://docs.example.com/rounding), and in `src/invoice.ts:41`. See https://github.com/tide/tidepool.\n\n> Prices are rounded once, as https://docs.example.com/rule says.')); await send('> Prices are rounded once, see https://docs.example.com/rule\n\n' + MINE); await until(p, link('.bubble', 'https://github'), 'the link'); await p.run(() => { document.activeElement?.blur() }); await mouse('mouseMoved', await at(link('.bubble', 'https://docs.example.com/guide')), { button: 'none' }); await shot(theme)
  }
})
