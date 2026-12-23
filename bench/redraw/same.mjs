// Whether nothing on the page is another than before. node bench/redraw/same.mjs <old page> <new page> [answers] [steps]
// 1. Made-up answers arrive in pieces in the new page. After every piece the answer is exactly what drawing it from nothing gives.
// 2. The same made-up work of five agents in the old and the new page: words, steps, states, a chat you open, a project you fold,
//    Review with files. After every step the whole page has the same content, and stands at the same place.
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { answer, pieces, random } from '../../ui/test/redraw-stream.mjs'

const [old, now, answers = '150', steps = '1200'] = process.argv.slice(2)
if (!process.env.PART) {
  const at = mkdtempSync(join(tmpdir(), 'savrion-same-')), go = (page, part, file) => { const x = spawnSync(process.execPath, [import.meta.filename, old, now, answers, steps], { env: { ...process.env, SAVRION_DEMO: resolve(page), PART: part, FILE: file }, stdio: 'inherit', windowsHide: true, timeout: 1500_000 }); if (x.status) process.exitCode = 1; return !x.status }
  try {
    const code = process.exitCode; console.log('The old page against a full redraw:'); go(old, 'fresh old', ''); process.exitCode = code
    console.log('The new page against a full redraw:'); go(now, 'fresh', '')
    // The old page twice: what isn't the same between those two says nothing about the new one.
    const read = (page, name) => (go(page, 'work', join(at, name)) ? JSON.parse(readFileSync(join(at, name), 'utf8')) : null), x = read(old, 'a'), y = x && read(now, 'b'), z = y && read(old, 'c')
    if (z) {
      // Every kind of difference once, with in how many steps it was and the first example. Numbers don't make another kind.
      const show = (what, l, m) => {
        const kinds = new Map(), bad = []
        l.forEach((s, at) => {
          if (s.html === m[at]?.html) return
          bad.push(at)
          const p = s.html.split(/(?=<)|\n/), q = (m[at]?.html ?? '').split(/(?=<)|\n/), here = new Set(); let i = 0, j = 0
          while (i < p.length || j < q.length) {
            if (p[i] === q[j]) { i++; j++; continue }
            // On from the nearest place where three pieces are the same again.
            let x = 1, y = 1
            find: for (let d = 1; d < 400; d++) for (let k = 0; k <= d; k++) if ([0, 1, 2].every((n) => p[i + k + n] === q[j + d - k + n])) { x = k; y = d - k; break find }
            const one = p.slice(i, i + x).join(''), two = q.slice(j, j + y).join(''), kind = `${one} => ${two}`.replace(/\d+/g, '#').slice(0, 300)
            if (!here.has(kind)) { here.add(kind); const k = kinds.get(kind) ?? { n: 0, at, did: s.did, one, two, around: p.slice(Math.max(0, i - 4), i).join('') }; k.n++; kinds.set(kind, k) }
            i += x; j += y
          }
        })
        if (!bad.length) return console.log(`${what}: the whole page is the same after each of ${l.length} steps (${new Set(l.map((s) => s.html)).size} different pages)`), true
        console.error(`${what}: not the same after ${bad.length} of ${l.length} steps, ${kinds.size} kinds of difference: ${bad.slice(0, 60)}`)
        for (const k of [...kinds.values()].sort((a, b) => b.n - a.n).slice(0, 60)) console.error(`- ${k.n} steps, first ${k.at} ${k.did.slice(0, 90)}\n  behind ${k.around.slice(-300)}\n  1 ${k.one.slice(0, 400)}\n  2 ${k.two.slice(0, 400)}`)
      }
      for (const [who, l] of [['Old', x], ['New', y]]) { const n = l.filter((s) => s.peeks).length; console.log(`${who}: a header in Review hides or shows wrongly after ${n} steps`); if (n && who === 'New') process.exitCode = 1 }
      show('Old and old', x, z); if (!show('Old and new', x, y)) process.exitCode = 1
    }
  } finally { rmSync(at, { recursive: true, force: true }) }
} else {
  const { until, wait, withEdge } = await import('../../ui/test/edge.mjs')
  await withEdge(async (p) => {
    // The clock only goes on when a step says so, and then what looks at it every second or minute does so, and chance is the same in both pages.
    await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `(() => { const D = Date; let t = D.UTC(2026, 11, 23, 12), s = 7; const ticks = new Map(); let n = 1e6; const set = setInterval, end = clearInterval; window.setInterval = (f, ms, ...a) => { if (!(ms >= 900)) return set(f, ms, ...a); ticks.set(++n, () => f(...a)); return n }; window.clearInterval = (i) => { if (!ticks.delete(i)) end(i) }; window.later = (ms) => { t += ms; for (const f of [...ticks.values()]) f() }; window.Date = class extends D { constructor(...a) { a.length ? super(...a) : super(t) } static now() { return t } }; Math.random = () => (s = (s * 16807) % 2147483647) / 2147483647; crypto.randomUUID = () => 'u' + s++ })()` })
    await p.size(1440, 900); await p.open('?full&still&bench=24&messages=20&files=30')
    await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts', 60000)
    const spot = `[...document.querySelectorAll('.nav.task')].find((e) => e.innerText.trim().startsWith('Agent 0'))`
    await until(p, spot, 'the chat'); await p.run(`${spot}.click()`); await until(p, `document.querySelector('[data-chat] .rows .row')`, 'the rows'); await wait(1500)
    await p.run(() => {
      const frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
      // The order in which an element got its attributes, and an empty style, are nothing you can see.
      window.html = () => { const c = document.body.cloneNode(true); for (const e of c.querySelectorAll('script,[data-new]')) e.tagName === 'SCRIPT' ? e.remove() : e.removeAttribute('data-new'); for (const e of c.querySelectorAll('[data-peek]')) e.removeAttribute('data-peek'); for (const e of c.querySelectorAll('*')) { const l = [...e.attributes].map((a) => [a.name, a.value]).sort((x, y) => (x[0] < y[0] ? -1 : 1)); for (const [k] of l) e.removeAttribute(k); for (const [k, v] of l) if (k !== 'style' || v) try { e.setAttribute(k, v) } catch { /* not a name */ } } return c.innerHTML + [...document.querySelectorAll('.scroll,.side-l')].map((e) => `\n${e.className} ${Math.round(e.scrollTop)} ${e.scrollHeight}`).join('') }
      // The header of a file in Review that hides because only a part of it is in view: asked of its real place, in how many it's wrong.
      window.peeks = () => { const b = document.querySelector('.review-d'), end = b?.getBoundingClientRect().bottom; return b ? [...b.querySelectorAll('.sect > header')].filter((h) => { const r = h.getBoundingClientRect(); return (r.top < end && r.bottom > end) !== h.hasAttribute('data-peek') }).length : 0 }
      // Some parts come with a file of their own the first time: until nothing changes anymore.
      window.settled = async (look, n = 3) => { let was = look(), same = 0; for (let i = 0; i < 120 && same < n; i++) { await frame(); const x = look(); same = x === was ? same + 1 : 0; was = x } return was }
    })
    // Formulas, the button of a table and drawings come with files of their own. They are read before it counts.
    await p.run(async () => {
      const b = window.bench, t = b.world.tasks.find((x) => x.title === 'Agent 0'), text = '| a | b |\n|---|---|\n| 1 | $x^2$ |\n\n$$\nx\n$$\n\n```ts\nlet a = 1\n```\n\n![a](a.png)\n\nend'
      b.me(t, 'First'); b.post({ is: 'delta', task: t.id, chat: t.chat, id: 'warm', kind: 'text', add: text })
    })
    await until(p, `document.querySelector('[data-chat] .table-c') && document.querySelector('[data-chat] math') && document.querySelector('[data-chat] .codebox:not(.cb-wait)')`, 'what an answer needs', 20000); await wait(500)
    if (process.env.PART.startsWith('fresh')) {
      let n = 0, wrong = 0
      for (let seed = 1; seed <= +answers; seed++) {
        const bad = await p.run(async (all, seed) => {
          const b = window.bench, t = b.world.tasks.find((x) => x.title === 'Agent 0'), id = 'fresh' + seed, open = seed % 2 === 0, got = []
          b.me(t, 'Next'); let text = ''
          // Which long code stands open depends on how it came in, so the full redraw gets the same ones open.
          const folds = () => [...([...document.querySelectorAll('[data-chat] .say .md')].at(-1)?.querySelectorAll('.cb-more') ?? [])].map((x) => x.ariaExpanded === 'true')
          const look = () => [...document.querySelectorAll('[data-chat] .say .md')].at(-1)?.outerHTML ?? ''
          for (const add of all) {
            text += add; b.post({ is: 'delta', task: t.id, chat: t.chat, id, kind: 'text', add }); await window.settled(look, 1)
            if (open) { for (const x of [...document.querySelectorAll('[data-chat] .row:last-child .say .cb-more[aria-expanded=false]')]) x.click(); await window.settled(look, 1) }
            got.push([text, look(), folds()])
          }
          await window.settled(look, 5)
          const fresh = await b.fresh(), wrong = got.map(([t, h, f]) => [t, h, fresh(t, id, f)]).find(([, h, f]) => h !== f)
          b.ev(t, { type: 'message.agent', data: { id, text } }); b.ev(t, { type: 'turn.done', data: { ms: 1, lines: { files: 0, added: 0, removed: 0 } } }); await window.settled(look, 1)
          return wrong ?? null
        }, pieces(answer(seed), seed), seed)
        n += pieces(answer(seed), seed).length
        if (bad) { let i = 0; while (bad[1][i] === bad[2][i]) i++; console.error(`Answer ${seed} is another after ${JSON.stringify(bad[0].slice(-120))}:\npage ${bad[1].slice(Math.max(0, i - 150), i + 250)}\n\nfull ${bad[2].slice(Math.max(0, i - 150), i + 250)}`); process.exitCode = 1; if (++wrong > 9) break }
      }
      if (!process.exitCode) console.log(`${answers} answers in ${n} pieces: after each piece exactly a full redraw`)
    } else {
      const r = random(11), k = (n) => Math.floor(r() * n), out = [], open = Array.from({ length: 5 }, () => ({ left: [], id: '', text: '' })); let seed = 5000, review = false
      await p.run(() => window.settled(window.html, 10))
      for (let i = 0; i < +steps; i++) {
        const a = k(5), o = open[a], d = r(); let did
        if (d < .72) { if (!o.left.length) { if (o.id) did = ['said', a, o.id, o.text]; const s = seed++; Object.assign(o, { left: /* Line ends of Windows were read wrong before. */ pieces(answer(s).replaceAll('\r', ''), 3 * s), id: 'w' + s, text: '' }) } if (!did) { const add = o.left.shift(); o.text += add; did = ['delta', a, o.id, add] } }
        else did = d < .8 ? ['step', a, 's' + i] : d < .86 ? ['state', k(24), ['working', 'answered', 'ready', 'failed', 'answered', 'working'][k(6)]] : d < .89 ? ['fold', k(6)] : d < .92 ? ['open', k(5)] : d < .95 ? [(review = !review) ? 'review' : 'open', 0] : d < .98 ? ['files', k(30)] : ['later', 60_000 * (1 + k(200))]
        out.push({ did: JSON.stringify(did).slice(0, 200), html: await p.run(async ([what, a, x, y]) => {
          const b = window.bench, ts = b.world.tasks, t = ts.find((t) => t.title === 'Agent ' + a), one = t ?? ts[a]; window.later(700)
          if (what === 'delta') b.post({ is: 'delta', task: t.id, chat: t.chat, id: x, kind: 'text', add: y })
          else if (what === 'said') { b.ev(t, { type: 'message.agent', data: { id: x, text: y } }); b.set(t, {}) }
          else if (what === 'step') { const s = { id: x, kind: 'command', title: 'pnpm test ' + x, why: null, more: [], file: null, diff: null }; b.ev(t, { type: 'step.started', data: { step: s } }); b.ev(t, { type: 'step.done', data: { step: s, ok: true, ms: 900, output: 'ok', full: null } }); b.set(t, {}) }
          else if (what === 'state') b.set(ts[a], { state: x, seq: ts[a].seq + 1 })
          else if (what === 'fold') [...document.querySelectorAll('.side-p[data-key]')][a]?.click()
          else if (what === 'open') [...document.querySelectorAll('.nav.task')].find((e) => e.innerText.trim().startsWith('Agent ' + a))?.click()
          else if (what === 'review') b.review()
          else if (what === 'files') { const t = ts.find((t) => t.title === 'Agent 0'); b.set(t, { lines: { ...t.lines, added: t.lines.added + a } }) }
          else window.later(a)
          void one
          // Review asks for its list and its files a moment later.
          if (['open', 'review', 'files', 'state'].includes(what)) { await window.settled(window.html, 4); await new Promise((r) => setTimeout(r, 600)) }
          return window.settled(window.html, what === 'delta' ? 2 : 8)
        }, did), peeks: await p.run('peeks()') })
      }
      writeFileSync(process.env.FILE, JSON.stringify(out))
    }
    if (p.errors.length) { console.error(p.errors.slice(0, 3).join('\n')); process.exitCode = 1 }
  })
}
