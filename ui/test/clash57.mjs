// Scratch: why did "Let Claude solve it" on the Pulls page once open nothing? Presses it many times as clash.mjs does, on a slowed processor, and with the list changing under the press.
import { until, wait, withEdge } from './edge.mjs'
const str = JSON.stringify, rounds = +(process.argv[2] ?? 12), list = [], label = process.env.LABEL ?? ''
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, there = (s, ms) => until(p, `document.querySelector(${str(s)})`, s, ms)
  const mouse = (type, x, y) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1 })
  const solve = `[...document.querySelectorAll('main button')].find((b) => b.offsetParent && b.innerText.trim().startsWith('Let Claude solve it'))`
  const place = () => p.run(`(() => { const b = ${solve}, r = b?.getBoundingClientRect(); return b ? [Math.round(r.x + r.width / 2), Math.round((r.y + r.height / 2) * 10) / 10, b.closest('[data-row]').getAnimations({ subtree: true }).filter((a) => a.playState === 'running').length] : null })()`)
  const begin = async (rate) => {
    await p.cdp('Emulation.setCPUThrottlingRate', { rate: 1 }); await p.size(1440, 900); await p.open('?full&still&ghfits'); await there('.app > main'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens')
    await p.run(`(() => {
      window.seen = []; const say = (e) => { const t = e.target, b = t.closest?.('button'); seen.push(e.type + ' ' + (b ? 'button “' + b.innerText.trim().replace(/\\s+/g, ' ').slice(0, 30) + '”' : t.tagName + '.' + String(t.className).slice(0, 30)) + ' ' + Math.round(performance.now())) }
      for (const k of ['pointerdown', 'pointerup', 'click']) addEventListener(k, say, true)
      // The recording sends its lists through this, so a change on GitHub can come in at any moment.
      const own = structuredClone; window.more = 0; window.structuredClone = (x) => { const c = own(x); if (c?.pulls?.length && window.more && c.pulls.some((q) => q.number === 409)) for (let i = 0; i < window.more; i++) c.pulls.push({ ...own(c.pulls.find((q) => q.number === 409)), number: 900 + i, title: 'Just came in ' + i, updated: '2020-01-01T00:00:00Z' }); return c }
      // Coming back to the window reads again, when the last time is a while ago.
      window.fresh = (n) => { window.more = n; const now = Date.now; Date.now = () => now() + 60000 * (window.far = (window.far ?? 0) + 1); dispatchEvent(new Event('focus')); Date.now = now }
    })()`)
    if (!(await p.run(`!!document.querySelector('.side')`))) { await p.run(`document.querySelector('.show-side').click()`); await there('.side') }
    if (rate) await p.cdp('Emulation.setCPUThrottlingRate', { rate })
    await p.run(`document.querySelectorAll('.side > .nav')[2].click()`); await there('.views button'); await p.run(`document.querySelectorAll('.views button')[1].click()`); await until(p, has('Clashes with main'), 'the list')
  }
  const pick = () => p.run(`[...document.querySelectorAll('.ov-line')].find((b) => b.innerText.includes('Clashes with main'))?.click()`)
  const opened = async () => { try { await until(p, `document.querySelector('.gh-s')`, 'the window', 4000); return true } catch { return false } }
  const one = async (name, rate, f) => {
    try { await begin(rate); const more = await f(), ok = await opened(), seen = await p.run('seen'), after = await place(); list.push([name, ok]); if (!ok) console.log(`LOST ${name}: ${more ?? ''} | ${seen.slice(-4).join(' ; ')} | now at ${after} | ${await p.run(`document.querySelector('.ov-need.open')?.getAttribute('aria-label') ?? location.hash + document.querySelector('main').innerText.slice(0, 90)`)} | errors ${p.errors.length}`) } catch (e) { list.push([name, false]); console.log(`LOST ${name}: ${e.message.slice(0, 200)}`) }
    p.errors.length = 0
  }
  const press = async (gap = 0, between) => { const a = await place(); await mouse('mouseMoved', a[0], a[1]); await mouse('mousePressed', a[0], a[1]); if (between) await between(); if (gap) await wait(gap); const b = await place(); await mouse('mouseReleased', a[0], a[1]); return `aimed ${a}, at release ${b}` }
  // What the test does, with less and less patience.
  for (const rate of [1, 6, 15]) for (const rest of [500, 200, 60, 0]) for (let n = 0; n < rounds; n++) await one(`as the test, ${rate}x slower, ${rest} ms after the row`, rate, async () => { await pick(); await wait(rest); await until(p, `!!(${solve})`, 'the button'); await wait(60); return press() })
  for (let n = 0; n < rounds; n++) {
    await one('press of 120 ms, nothing happens', 1, async () => { await pick(); await wait(700); return press(120) })
    await one('the same list comes in during the press', 1, async () => { await pick(); await wait(700); return press(400, () => p.run('fresh(0)')) })
    await one('a new row comes in during the press', 1, async () => { await pick(); await wait(700); return press(400, () => p.run('fresh(1)')) })
    await one('a new row comes in just before the press', 1, async () => { await pick(); await wait(700); const a = await place(); await mouse('mouseMoved', a[0], a[1]); await p.run('fresh(1)'); await wait(150); await mouse('mousePressed', a[0], a[1]); await wait(60); await mouse('mouseReleased', a[0], a[1]); return `aimed ${a}, then ${await place()}` })
  }
})
const names = [...new Set(list.map((x) => x[0]))]; for (const n of names) { const l = list.filter((x) => x[0] === n); console.log(`SUM ${label} ${n}: opened ${l.filter((x) => x[1]).length} of ${l.length}`) }
