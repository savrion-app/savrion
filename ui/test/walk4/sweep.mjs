// Clicks every control that is in sight on a screen, one by one, each time on a fresh page.
import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme, part] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark', process.argv[4]], small = w < 800
const task = (t) => async (h) => { if (small) await h.q(`document.querySelector('.side') || document.querySelector('.show-side').click()`); await wait(120); await h.q(`[...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(${JSON.stringify(t)})).click()`) }
const nav = (t) => async (h) => { if (small) await h.q(`document.querySelector('.side') || document.querySelector('.show-side').click()`); await wait(120); await h.q(`[...document.querySelectorAll('.side .nav')].find((x) => x.innerText.trim().startsWith(${JSON.stringify(t)})).click()`) }
const screens = {
  first: ['empty&signedout', null], start: ['empty', null], question: ['full', task('Keys for')], permission: ['full', task('Try the mig')], plan: ['full', task('Pause a')],
  chat: ['full', task('Where do we')], working: ['full', task('Upgrade to')], review: ['full', task('Fix double')], overview: ['full', nav('Overview')], automations: ['full&autos', nav('Automations')], plugins: ['full', nav('Plugins')],
  settings: ['full', nav('Settings')], newtask: ['full', nav('New task')], folder: ['full&folder', task('Charge an')], merged: ['full', task('Faster')], failed: ['full', task('Fix broken')], update: ['full&newversion', async (h) => { if (small) await h.q(`document.querySelector('.show-side')?.click()`); await wait(150); await h.q(`document.querySelector('.nav.upd').click()`) }],
}
const parts = { 1: ['first', 'start', 'question', 'permission'], 2: ['plan', 'chat', 'working', 'review'], 3: ['overview', 'automations', 'plugins', 'settings'], 4: ['newtask', 'folder', 'merged', 'failed', 'update'] }
await withEdge(async (p) => {
  const h = hands(p, `s${w}${theme[0]}`); h.q = (s) => p.run(s)
  for (const name of parts[part]) {
    const [q, way] = screens[name]
    const open = async () => { await h.start(q, w, 760, theme); if (way) { await way(h); await wait(700) } await h.state() }
    await open()
    // The frame of the window and the tasks in the sidebar are the same everywhere: once is enough.
    const list = `[...document.querySelectorAll(window.w4.can)].filter(window.w4.vis).filter((e) => { const r = e.getBoundingClientRect(); return r.width && r.bottom > 0 && r.top < innerHeight && !e.closest('.win, .side') || e.closest('.side') && ${name === 'overview' || name === 'settings' || name === 'update'} })`
    const n = await p.run(list + '.length'); console.log(`\n# ${name} ${w} ${theme}: ${n} controls`)
    for (let i = 0; i < n; i++) {
      if (i) await open()
      const at = await p.run(`(() => { const e = ${list}[${i}]; if (!e) return null; const b = e.getBoundingClientRect(), x = b.left + Math.min(b.width / 2, 200), y = b.top + b.height / 2, t = document.elementFromPoint(x, y); return { x, y, t: window.w4.txt(e).slice(0, 44) || e.className, c: e.tagName + '.' + String(e.className).slice(0, 40), hit: !!t && (e.contains(t) || t.contains(e)), by: t ? t.className : '', off: e.getAttribute('aria-disabled') === 'true' || e.disabled, here: e.getAttribute('aria-current') || e.getAttribute('aria-selected') || e.getAttribute('aria-pressed') || '' } })()`)
      if (!at) { console.log(`  ? ${i} gone`); continue }
      // What moves by itself is left out: only what changes in the words, the attributes and the places counts.
      const snap = () => p.run(`(() => { const o = []; for (const e of document.querySelectorAll('body *')) { if (e.closest('.leaving, svg, .horizon')) continue; o.push(e.tagName, e.className, e.getAttribute('aria-expanded'), e.getAttribute('aria-checked'), e.getAttribute('aria-selected'), e.getAttribute('data-state'), e.value ?? '', e.scrollTop | 0); if (!e.children.length) o.push(e.textContent) } return JSON.stringify(o) + location.href + document.activeElement.tagName + (document.activeElement.innerText ?? '').slice(0, 30) })()`)
      await p.run(`window.asked4 = []; window.heard = (r) => window.asked4.push(r.cmd); window.shown = []; window.opened = 0; const c = navigator.clipboard; if (c) { const w = c.writeText.bind(c); c.writeText = (t) => { window.asked4.push('copy'); return w(t).catch(() => {}) } }`)
      await h.mouse(1, 1); await wait(60); const a = await snap(); await wait(120); const quiet = a === await snap()
      await h.mouse(at.x, at.y); await wait(500); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 1, y: 1 }); await wait(60)
      const b = await snap(), asks = await p.run('window.asked4.concat(window.shown.length ? ["shows"] : [])')
      const same = a === b && !asks.length
      if (!at.hit || same || p.errors.length) console.log(`  ${!at.hit ? 'COVERED by ' + at.by : same ? 'NOTHING' : ''} ${at.off ? '(off)' : ''} ${at.here ? '(current ' + at.here + ')' : ''} ${quiet ? '' : '(moves by itself)'} ${JSON.stringify(at.t)} ${at.c} @${at.x | 0},${at.y | 0} ${p.errors.splice(0).join('|').slice(0, 200)}`)
    }
  }
})
