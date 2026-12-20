// Accessibility check with axe-core on the main screens, in dark and in light, and with text at 150%.
// Every rule of WCAG 2.2 A and AA that axe can test. `node test/a11y.mjs --report` lists what it found instead of failing.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { until, wait, withEdge } from './edge.mjs'

const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8')
const report = process.argv.includes('--report')
const tags = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']

const click = (p, q, text) => p.run(`(() => { const b = [...document.querySelectorAll(${JSON.stringify(q)})].find((x) => ${JSON.stringify(text ?? '')} === '' || x.innerText.trim().startsWith(${JSON.stringify(text ?? '')}) || x.title?.startsWith(${JSON.stringify(text ?? '')})); b?.click(); return !!b })()`)
const screens = [
  ['New task', async () => {}],
  ['Chat', async (p) => { await click(p, '.nav.task', 'Fix double'); await until(p, () => document.querySelector('[role=log], .review'), 'chat') }],
  ['Chat menu', async (p) => { await click(p, '.nav.task', 'Fix double'); await wait(500); if (await click(p, '.side-more, .title .b[aria-haspopup=menu]')) await until(p, () => document.querySelector('[role=menu]'), 'menu') }],
  ['Review', async (p) => { await click(p, '.nav.task', 'Ten thousand'); await wait(400); await p.run(() => [...document.querySelectorAll('[role=tab], .seg button, .b')].find((x) => /^(Review|Changes)/.test(x.innerText.trim()))?.click()); await wait(600) }],
  ['Overview', async (p) => { await click(p, '.side > .nav', 'Overview'); await until(p, () => document.querySelector('.ov'), 'overview') }],
  ['Settings', async (p) => { await click(p, '.side-b .nav', 'Settings'); await until(p, () => document.querySelector('.set-page .set-in'), 'settings') }],
  ['Settings general', async (p) => { await click(p, '.side-b .nav', 'Settings'); await until(p, () => document.querySelector('.set-page'), 'settings'); await click(p, '.side-l .nav', 'General'); await until(p, () => document.querySelector('.set-general [aria-label="Notification sounds"]'), 'general') }],
  ['Settings agents', async (p) => { await click(p, '.side-b .nav', 'Settings'); await until(p, () => document.querySelector('.set-page'), 'settings'); await click(p, '.side-l .nav', 'Agents'); await until(p, () => document.querySelector('.set-page [aria-label="Ready to work"]'), 'agents') }],
  ['Command palette', async (p) => { await p.key('k', { ctrl: true }); await until(p, () => document.querySelector('[role=dialog], [role=combobox]'), 'palette') }],
]

const found = {}
await withEdge(async (p) => {
  for (const [theme, zoom] of [['dark', 1], ['light', 1], ['dark', 1.5], ['light', 1.5]]) {
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
    for (const [name, to] of screens) {
      await p.open('?full&still')
      await until(p, () => document.querySelector('.side-b .nav'), 'sidebar')
      if (zoom !== 1) await p.run(`document.documentElement.style.fontSize = ${6.25 * zoom} + '%'`)
      await to(p)
      await wait(300)
      if (!(await p.run('!!window.axe'))) await p.run(axe)
      const r = await p.run(`axe.run(document, { runOnly: { type: 'tag', values: ${JSON.stringify(tags)} }, resultTypes: ['violations'] }).then((r) => r.violations.map((v) => ({ id: v.id, impact: v.impact, help: v.help, nodes: v.nodes.map((n) => ({ t: n.target.join(' '), why: n.failureSummary.split('\\n').slice(1, 2).join(' ').slice(0, 160), html: n.html.slice(0, 160) })) })))`)
      // At 150% nothing may go sideways out of the window.
      const wide = zoom === 1 ? [] : await p.run(() => [document.documentElement, document.body, ...document.querySelectorAll('main, .side, .side-l, .body, .set-page, .start, .ov, .scroll')].filter((x) => x.scrollWidth > x.clientWidth + 1 && (x === document.documentElement || x === document.body ? getComputedStyle(x).overflow !== 'hidden' : /auto|scroll/.test(getComputedStyle(x).overflowX))).map((x) => `${x.className.slice(0, 40)} ${x.scrollWidth}>${x.clientWidth}`))
      for (const v of r) for (const n of v.nodes) (found[`${v.id}: ${v.help}`] ??= new Map()).set(n.t, `${theme}${zoom === 1 ? '' : ' 150%'} ${name}: ${n.why} ${report ? n.html : ''}`)
      for (const w of wide) (found['zoom: scrolls sideways at 150%'] ??= new Map()).set(w, `${name}`)
      if (p.errors.length) throw new Error(p.errors.join('\n'))
    }
  }
})
const total = Object.values(found).reduce((n, m) => n + m.size, 0)
for (const [k, m] of Object.entries(found)) { console.log(`${k} (${m.size})`); for (const [t, w] of m) console.log(`  ${t}\n    ${w}`) }
console.log(`${total} problems`)
if (!report) assert.equal(total, 0, 'axe found problems; run node test/a11y.mjs --report')
