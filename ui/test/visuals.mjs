// Charts and small visuals in answers: the values with the mouse and the keys, the table, Copy, what is broken, and an answer that
// is still being written. With SHOTS=<folder> it also saves pictures, dark and light, wide and narrow.
import assert from 'node:assert/strict'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { late, until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
const csp = JSON.parse(readFileSync(join(import.meta.dirname, '../../apps/desktop/tauri.conf.json'), 'utf8')).app.security.csp
await withEdge(async (p) => {
  const box = (title) => `[...document.querySelectorAll('[data-chat] .drawn')].find((b) => b.querySelector('figcaption')?.innerText.startsWith(${str(title)}))`
  const show = async (title) => {
    // Only what can be seen is drawn. A chat that just opened may still settle at its end, so it looks from the top down, again and again.
    const t = Date.now(); for (let y = 0; !(await p.run(`!!(${box(title)})`)) && Date.now() - t < 25_000; y = y < 4900 ? y + 350 : 0) { await p.run((y) => { document.querySelector('[data-chat]').scrollTop = y }, y); await wait(y ? 60 : 250) }
    await until(p, box(title), title, 1000); late(t, title); await p.run(`${box(title)}.scrollIntoView({ block: 'center' })`); await wait(250)
  }
  const at = (s) => p.run(`(() => { const r = ${s}.getBoundingClientRect(); return [r.x, r.y, r.width, r.height] })()`)
  const mouse = (type, x, y) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  const click = async (s) => { const [x, y, w, h] = await at(s); await mouse('mouseMoved', x + w / 2, y + h / 2); await mouse('mousePressed', x + w / 2, y + h / 2); await mouse('mouseReleased', x + w / 2, y + h / 2); await wait(150) }
  const text = (s) => p.run(`${s}?.innerText.replace(/\\s+/g, ' ').trim() ?? ''`), shot = async (name) => { if (shots) { await wait(250); writeFileSync(join(shots, name + '.png'), await p.shot()) } }
  const open = async ({ w = 1366, h = 900, theme = 'dark', q = '' } = {}) => {
    const t = Date.now(); await p.size(w, h); await p.media({ 'prefers-color-scheme': theme }); await p.open(`?full&still&visuals${q}`)
    await until(p, `document.querySelector('.show-side, .nav.task')`, 'the window'); await p.run(() => { if (!document.querySelector('.nav.task')) document.querySelector('.show-side').click() })
    await until(p, `[...document.querySelectorAll('.nav.task')].some((b) => b.title.startsWith('Charts in answers'))`, 'the task'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Charts in answers')).click())
    await until(p, `document.querySelector('[data-chat] :is(.drawn, .vz-no)')`, 'the answers'); late(t, 'the load'); await wait(300)
  }
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('a line chart: every series at one place, with the mouse and the keys', async () => {
    await open(); await show('Lessons booked'); const b = box('Lessons booked')
    assert.match(await p.run(`${b}.querySelector('.vz-i').ariaLabel`), /^Line chart: Lessons booked a month\. From Jan to Dec\. 2025: highest 1.420 lessons at Jul, lowest 790 lessons at Feb\. 2026: highest/)
    const [x, y, w, h] = await at(`${b}.querySelector('.vz-hit')`); await mouse('mouseMoved', x + 6 + (w - 14) * 6 / 11 + 9, y + h / 2); await wait(100)
    assert.match(await text(`${b}.querySelector('.vz-tip')`), /^Jul 1.420 lessons 2025 1.790 lessons 2026$/); await shot('line-hover-dark')
    await p.run(`${b}.querySelector('.vz-i').focus()`); await p.key('End'); assert.match(await text(`${b}.querySelector('.vz-tip')`), /^Dec 840 lessons 2025 No value 2026$/)
    await p.key('ArrowLeft'); assert.match(await text(`${b}.querySelector('.vz-tip')`), /^Nov/); await p.key('Escape'); assert.equal(await p.run(`!!${b}.querySelector('.vz-tip')`), false)
  })
  await part('as a table and copied, in the same place', async () => {
    const b = box('Lessons booked'), was = await at(b)
    await click(`${b}.querySelector('[aria-label="Show as table"]')`); assert.deepEqual(await at(b), was, 'nothing moves')
    assert.match(await text(`${b}.querySelector('table')`), /^Name 2025 2026 Jan 812 850/); await shot('table-dark')
    await p.run(() => { window.copied = []; navigator.clipboard.write = async ([x]) => { copied.push([await (await x.getType('text/plain')).text(), await (await x.getType('text/html')).text()]) } })
    await click(`${b}.querySelector('[aria-label="Copy the numbers"]')`); await until(p, 'copied.length', 'copied')
    const [plain, html] = await p.run('copied[0]'); assert.match(plain, /^\| {2}\| 2025 \| 2026 \|\n\|---\|--:\|--:\|\n\| Jan \| 812 \| 850 \|/); assert.match(html, /<td>Jan<\/td><td>812<\/td>/)
    await click(`${b}.querySelector('[aria-label="Show as chart"]')`); assert.equal(await p.run(`!!${b}.querySelector('svg .vz-line')`), true)
  })
  await part('bars, areas and shares', async () => {
    await show('Visitors a day in each'); const b = box('Visitors a day in each'), bar = `${b}.querySelectorAll('.vz-bar')`
    assert.equal(await p.run(`${bar}.length`), 21); assert.ok(await p.run(`[...${bar}].every((x) => x.getBBox().width <= 24.01 && x.getBBox().height > 0)`))
    const [x, y, w, h] = await at(`${b}.querySelector('.vz-hit')`); await mouse('mouseMoved', x + w * 5.5 / 7, y + h / 2); await wait(100)
    assert.match(await text(`${b}.querySelector('.vz-tip')`), /^Sat 190 visitors Indoor pool 170 visitors Outdoor pool 42 visitors/); await shot('bars-hover-dark')
    const inside = await p.run(`(() => { const t = ${b}.querySelector('.vz-tip').getBoundingClientRect(), r = ${b}.getBoundingClientRect(); return t.left >= r.left - 1 && t.right <= r.right + 1 })()`); assert.ok(inside, 'the values stay inside the chart')
    await show('Space used'); await shot('area-dark'); await show('Income'); await shot('share-dark')
    assert.match(await text(`${box('Income')}.querySelector('ul')`), /^Subscriptions €48.200 49% .* Gift cards €420 <1%$/)
  })
  await part('drawings and pages, in a frame that can do nothing', async () => {
    await show('How a booking goes'); await shot('drawing-dark'); await show('Three prices')
    const f = await p.run(`(() => { const f = ${box('Three prices')}.querySelector('iframe'); return { box: f.getAttribute('sandbox'), h: f.offsetHeight, inside: f.contentDocument, title: f.title } })()`)
    assert.deepEqual(f, { box: '', h: 210, inside: null, title: 'Three prices' }); await shot('page-dark')
    await click(`${box('Three prices')}.querySelector('[aria-label="Show the code"]')`); assert.match(await text(`${box('Three prices')}.querySelector('.codebox')`), /^HTML/)
    await click(`${box('Three prices')}.querySelector('[aria-label="Show the visual"]')`); await click(`${box('Three prices')}.querySelector('[aria-label="Make it larger"]')`); assert.ok(await p.run(`${box('Three prices')}.querySelector('iframe').offsetHeight > 500`))
  })
  await part('what can’t be drawn says why, once, and is code', async () => {
    await p.run(() => document.querySelector('[data-chat]').scrollTo(0, 1e9)); await until(p, `document.querySelectorAll('.vz-no').length === 2`, 'both')
    assert.deepEqual(await p.run(`[...document.querySelectorAll('.vz-no > p')].map((x) => x.innerText)`), ['This chart can’t be drawn: it doesn’t have a number for each name, so here is its code.', 'This visual can’t be shown: it needs a script, and Savrion doesn’t run scripts from answers, so here is its code.']); await shot('broken-dark')
  })
  await part('one that breaks is its code, and the chat around it stays', async () => {
    // Something no test thought of: what reads a visual and what draws a chart break.
    await p.run(() => { const read = DOMParser.prototype.parseFromString, log = Math.log10; window.whole = () => { DOMParser.prototype.parseFromString = read; Math.log10 = log }; DOMParser.prototype.parseFromString = Math.log10 = () => { throw new RangeError('Broken on purpose') } })
    await p.run((t) => savrionDemo.stream('Charts in answers', t, 1e6, 1), 'Both break:\n\n```visual\n<p>One</p>\n```\n\n```chart\n{"type":"bar","labels":["a"],"values":[1]}\n```\n\nThe end of it.')
    const last = `[...document.querySelectorAll('[data-chat] .say')].at(-1)`; await until(p, `${last}?.innerText.startsWith('Both break') && ${last}.querySelectorAll('.vz-no .codebox').length === 2`, 'both as code')
    assert.deepEqual(await p.run(`[...${last}.querySelectorAll('.vz-no > p')].map((x) => x.innerText)`), ['This visual can’t be shown: something in it went wrong, so here is its code.', 'This chart can’t be drawn: something in it went wrong, so here is its code.'])
    assert.match(await text(last), /^Both break:.*The end of it\.$/); assert.ok(await p.run(`!!document.querySelector('.box textarea')`)); await p.run('whole()')
    const all = p.errors.splice(0); assert.ok(all.every((e) => /Broken on purpose/.test(e)), all.join('\n'))
  })
  await part('very many numbers: the first part as a table, and Copy has all of them', async () => {
    await p.run((q) => { const v = (j) => Array.from({ length: 1500 }, (_, i) => (i + j) % 10); savrionDemo.stream('Charts in answers', 'So many:\n\n```chart\n' + JSON.stringify({ type: 'line', title: 'Everything at once', labels: v(0).map((_, i) => 'r' + i), series: Array.from({ length: 45 }, (_, j) => ({ name: 's' + j, values: v(j) })) }) + '\n```\n\nThe end.', 1e6, 1) })
    const b = box('Everything at once'); await until(p, `${b}?.querySelector('.vz-t')`, 'the table'); await p.run(`${b}.scrollIntoView({ block: 'center' })`); await wait(250)
    assert.deepEqual(await p.run(`[...${b}.querySelectorAll('.vz-m')].map((x) => x.innerText)`), ['Too many series to tell apart in a chart, so here are the numbers.', 'This shows the first 200 of 1,500 rows and 20 of 45 series. Copy the numbers to get all of them.'])
    assert.equal(await p.run(`${b}.querySelectorAll('td').length`), 4000); await shot('table-large')
    await p.run(`copied.length = 0`); const t = Date.now(); await click(`${b}.querySelector('[aria-label="Copy the numbers"]')`); await until(p, 'copied.length', 'copied'); console.log(`    copied after ${Date.now() - t} ms`)
    const [lines, last] = await p.run(`(() => { const l = copied[0][0].trim().split('\\n'); return [l.length, l.at(-1).split('|').length] })()`); assert.deepEqual([lines, last], [1502, 48], 'every row and every series')
  })
  await part('while an answer is written nothing jumps', async () => {
    const chart = '```chart\n' + JSON.stringify({ type: 'bar', title: 'Live', labels: ['a', 'b', 'c'], values: [1, 2, 3] }, null, 2) + '\n```', draw = '```svg\n<svg width="400" height="200"><title>Live drawing</title><rect width="400" height="200" fill="#46a"/></svg>\n```'
    await p.run(() => { document.querySelector('[data-chat]').scrollTo(0, 1e9); window.seen = []; const go = () => { const s = [...document.querySelectorAll('[data-chat] .say')].at(-1); if (s?.innerText.startsWith('Now live')) window.seen.push({ h: s.querySelector('.md').offsetHeight, y: [...s.querySelectorAll('[data-drawn], .codebox')].map((x) => x.offsetHeight), code: !!s.querySelector('.codebox') }); window.raf = requestAnimationFrame(go) }; go() })
    await p.run((t) => savrionDemo.stream('Charts in answers', t, 4, 12), `Now live, a chart:\n\n${chart}\n\nAnd a drawing:\n\n${draw}\n\nThat is all.`); await wait(500)
    const all = await p.run(() => { cancelAnimationFrame(raf); return seen })
    assert.ok(all.length > 20); assert.ok(all.every((x) => !x.code), 'its code is never seen'); assert.ok(all.every((x, i) => !i || x.h >= all[i - 1].h), `the answer only grows: ${[...new Set(all.map((x) => x.h))]}`)
    for (const k of [0, 1]) { const hs = [...new Set(all.map((x) => x.y[k]).filter(Boolean))]; assert.ok(hs.length <= 3, `the place of ${k ? 'the drawing' : 'the chart'} is known early: ${hs}`) }
    assert.equal(all.at(-1).y[0], 300)
  })
  await part('a drawing with thousands of comments is refused before it holds the app up, also when its chat opens again', async () => {
    const still = async (go) => { await p.run(() => { const w = window.stood = { most: 0 }; let a = performance.now(); const t = () => { if (window.stood !== w) return; const n = performance.now(); w.most = Math.max(w.most, n - a); a = n; setTimeout(t, 5) }; t() }); await go(); return Math.round(await p.run(() => { const m = window.stood.most; window.stood = null; return m })) }
    const last = (n, what) => `(() => { const s = [...document.querySelectorAll('[data-chat] .say')].at(-1); return s?.innerText.startsWith(${str(n)}) && s.querySelector(${str(what)}) })()`, to = (t) => p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t)
    const other = await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => !b.title.startsWith('Charts in answers')).title), all = {}
    // The same text as plain code is what they are held against, on the same computer. Few comments stay a drawing.
    const c = (n) => '<!doctype html>' + '<!--a-->'.repeat(n) + '<p>x</p>'
    for (const [name, kind, text, what] of [['Code', 'text', c(30_000), '.codebox'], ['Many', 'visual 200', c(30_000), '.vz-no .codebox'], ['Few', 'visual 200', c(1900), '.drawn iframe']]) {
      const answer = `${name}\n\n\`\`\`${kind}\n${text}\n\`\`\``
      const first = await still(async () => { await p.run((t) => savrionDemo.stream('Charts in answers', t, 1e6, 1), answer); await until(p, last(name, what), name); await wait(300) })
      if (name === 'Many') assert.equal(await p.run(`${last(name, '.vz-no p')}.innerText`), 'This visual can’t be shown: it’s too large, so here is its code.')
      await to(other); await until(p, `!(${last(name, what)})`, 'another chat'); await wait(300)
      all[name] = [first, await still(async () => { await to('Charts in answers'); await until(p, last(name, what), name + ' again'); await wait(300) })]
    }
    console.log(`    stood still, first and when its chat opens again: ${Object.entries(all).map(([k, v]) => `${k} ${v.join(' and ')} ms`).join(', ')}`)
    for (const k of ['Many', 'Few']) all[k].forEach((ms, i) => assert.ok(ms < 3 * all.Code[i] + 300, `${k}: ${ms} ms, as code ${all.Code[i]} ms`))
  })
  await part('light, narrow, and long names', async () => {
    await open({ theme: 'light' }); for (const [t, n] of [['Lessons booked', 'line'], ['Visitors a day in each', 'bars'], ['Space used', 'area'], ['Income', 'share'], ['How a booking', 'drawing'], ['Three prices', 'page']]) { await show(t); await shot(n + '-light') }
    for (const theme of ['dark', 'light']) { await open({ theme, w: 420, h: 760 }); for (const [t, n] of [['Visitors a day', 'bars'], ['Visitors a day in each', 'groups'], ['Income', 'share'], ['How a booking', 'drawing']]) {
      await show(t); await shot(`${n}-narrow-${theme}`); const r = await p.run(`(() => { const b = ${box(t)}, r = b.getBoundingClientRect(); return { out: r.right > innerWidth + 1, wide: document.querySelector('[data-chat]').scrollWidth > document.querySelector('[data-chat]').clientWidth + 1 || b.scrollWidth > b.clientWidth + 9 } })()`); assert.deepEqual(r, { out: false, wide: false }, t)
    } }
  })
}, { csp, apart: true })
