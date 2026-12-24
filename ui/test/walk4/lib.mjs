import { mkdirSync, writeFileSync } from 'node:fs'
import { until, wait, withEdge } from '../edge.mjs'
export { until, wait, withEdge }
const out = (process.env.PIC ?? '../out/pic'); mkdirSync(out, { recursive: true })
export function hands(p, tag) {
  let n = 0; const log = []
  const say = (...x) => { log.push(x.join(' ')); console.log(x.join(' ')) }
  const J = JSON.stringify
  // Runs in the page: what can be pressed, by its words, its label or a selector.
  const lib = `(() => { if (window.w4) return; const vis = (e) => e.checkVisibility({ opacityProperty: true, visibilityProperty: true }) && !e.closest('.leaving'), txt = (e) => (e.innerText || e.getAttribute('aria-label') || e.placeholder || '').replace(/\\s+/g, ' ').trim()
    const can = 'button, a[href], input, textarea, select, [role=button], [role=option], [role=menuitem], [role=tab], [role=switch], [role=checkbox], [role=radio], summary, .mi, .hit, .tr, label'
    window.w4 = { vis, txt, can, find: (q, sel) => { const all = [...document.querySelectorAll(sel || can)].filter(vis); if (!q) return all[0]; const top = all.filter((e) => e.closest('[role=dialog], .menu, .pmt')), l = top.length && !sel ? [...top, ...all] : all; return l.find((e) => txt(e) === q) ?? l.find((e) => txt(e).startsWith(q)) ?? l.find((e) => (e.getAttribute('aria-label') || '').startsWith(q)) ?? l.find((e) => txt(e).includes(q)) },
      state: () => { const m = document.querySelector('.menu:not(.leaving), .pmt:not(.leaving)'), d = document.querySelector('[role=dialog]:not(.leaving)'), f = document.activeElement; return { screen: document.querySelector('.title h1, .title-l h1, .views [aria-current=page], .hello h1, .start h1')?.innerText?.trim() ?? '', main: document.querySelector('main')?.firstElementChild?.className ?? '', dialog: d?.getAttribute('aria-label') ?? (d ? 'yes' : ''), menu: m ? txt(m).slice(0, 70) : '', toast: [...document.querySelectorAll('.toast-a .toast:not(.leaving)')].map(txt).join(' / '), focus: f && f !== document.body ? f.tagName.toLowerCase() + ' ' + txt(f).slice(0, 40) : '', box: document.querySelector('.box textarea')?.value ?? '' } } } })()`
  const state = async () => { await p.run(lib); return p.run('window.w4.state()') }
  const diff = (a, b) => Object.keys(b).filter((k) => a[k] !== b[k]).map((k) => `${k}: ${J(a[k])} -> ${J(b[k])}`).join('; ')
  const pic = async (name) => { const f = `${tag}-${String(n).padStart(2, '0')}-${name.replace(/\W+/g, '-').slice(0, 50)}.png`; writeFileSync(`${out}/${f}`, await p.shot()); return f }
  const mouse = async (x, y, o = {}) => { for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : o.button ?? 'left', clickCount: type === "mouseMoved" ? 0 : o.n ?? 1 }) }
  const step = async (name, expect, f) => { n++; say(`\n## ${tag} ${n}. ${name}\nEXPECT ${expect}`); const a = await state(); try { await f() } catch (e) { say('PROBLEM', e.message.slice(0, 300)) } await wait(500); const b = await state(); say('HAPPENS', diff(a, b) || 'nothing I can name'); if (p.errors.length) say('ERRORS', p.errors.splice(0).join(' | ').slice(0, 400)); say('PIC', await pic(name)) }
  const click = async (q, sel, o = {}) => {
    await p.run(lib); const t0 = Date.now(); let r
    while (true) {
      r = await p.run(`(() => { const e = window.w4.find(${J(q)}, ${J(sel ?? '')}); if (!e) return null; let b = e.getBoundingClientRect(), note = ''; if (b.bottom > innerHeight || b.top < 0 || b.right > innerWidth || b.left < 0) { note = 'had to scroll to it'; e.scrollIntoView({ block: 'nearest' }); b = e.getBoundingClientRect() } const x = b.left + b.width / 2, y = b.top + b.height / 2, h = document.elementFromPoint(x, y); if (h && !e.contains(h) && !h.contains(e)) note += ' COVERED by ' + h.className + ' ' + window.w4.txt(h).slice(0, 40)
        window.seen = { muts: 0, asks: [] }; window.heard = (r) => window.seen.asks.push(r.cmd); window.w4o?.disconnect(); (window.w4o = new MutationObserver((l) => { for (const m of l) if (!(m.target.closest ?? (() => null)).call(m.target, '.horizon, time, .ov-time')) window.seen.muts++ })).observe(document.body, { childList: true, subtree: true, attributes: true, characterData: true }); return { x, y, note, what: window.w4.txt(e).slice(0, 60) || e.className, off: e.getAttribute('aria-disabled') === 'true' || e.disabled === true } })()`)
      if (r || Date.now() - t0 > (o.ms ?? 5000)) break; await wait(100)
    }
    if (!r) { say('CLICK', J(q ?? sel), 'NOT FOUND'); return false }
    const a = await state(); await mouse(r.x, r.y, o); await wait(o.after ?? 450); const b = await state().catch(() => ({})), s = await p.run('window.seen'), under = await p.run(`(() => { const h = document.elementFromPoint(${r.x}, ${r.y})?.closest(window.w4.can); return h ? window.w4.txt(h).slice(0, 50) : '' })()`)
    say('CLICK', J(r.what), r.off ? '(OFF)' : '', r.note, '=>', diff(a, b) || (s.muts ? `${s.muts} small changes` : 'NOTHING HAPPENED'), s.asks.length ? 'asks ' + s.asks.join(',') : '', under && under !== r.what ? `| under the mouse now: ${J(under)}` : '')
    return true
  }
  const type = async (t) => { await p.type(t) }, key = (k, o) => p.key(k, o)
  const read = async (sel = 'main', max = 1200) => say('READS', (await p.run(`(document.querySelector(${J(sel)})?.innerText ?? '-').replace(/\\n+/g, ' / ').slice(0, ${max})`)))
  const buttons = async (sel = 'body') => { await p.run(lib); say('BUTTONS', (await p.run(`[...document.querySelector(${J(sel)}).querySelectorAll(window.w4.can)].filter(window.w4.vis).map((e) => window.w4.txt(e).slice(0, 34) + (e.getAttribute('aria-disabled') === 'true' ? ' (off)' : '')).join(' | ')`)).slice(0, 2400)) }
  const start = async (q, w, h, theme) => { await p.locale('en-US'); await p.media({ 'prefers-color-scheme': theme }); await p.size(w, h); await p.open('?' + q); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen read'); await wait(600) }
  return { say, step, click, type, key, read, buttons, start, state, pic, mouse }
}
