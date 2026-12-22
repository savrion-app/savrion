// Pictures of the Plugins screen in every state, dark and light, at 1366 by 820 and 900 wide. Headless, from the demo.
// SAVRION_DEMO=<demo build> node test/plugins-looks.mjs <folder>
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.argv[2]
if (!out) throw new Error('Give a folder for the pictures')
mkdirSync(out, { recursive: true })
const only = process.env.ONLY ? new RegExp(process.env.ONLY) : null

await withEdge(async (p) => {
  const run = (f, ...a) => p.run(f, ...a)
  const open = async (q) => {
    await p.open(`?full&still&${q}`)
    await until(p, 'document.querySelector(".side-plugins")', 'the sidebar')
    await run(() => document.querySelector('.side-plugins').click())
    await until(p, 'document.querySelector(".pl-screen .pl-in > *:not(.pl-wait)")', 'the plugins')
    await wait(400)
  }
  const shot = async (name, scheme) => {
    await p.media({ 'prefers-color-scheme': scheme, 'prefers-reduced-motion': 'reduce' }); await wait(350)
    writeFileSync(join(out, `${name}.png`), await p.shot())
  }
  const states = {
    list: async () => {},
    'detail-server': async () => { await run(() => document.querySelector('[data-key="server:playwright"] .pl-open').click()); await until(p, 'document.querySelector(".pl-det")', 'the page') },
    'detail-plugin': async () => { await run(() => document.querySelector('[data-key="plugin:frontend-design"] .pl-open').click()); await until(p, 'document.querySelector(".pl-det")', 'the page') },
    'detail-signin': async () => { await run(() => document.querySelector('[data-key="server:sentry"] .pl-open').click()); await until(p, 'document.querySelector(".pl-det")', 'the page') },
    hover: async () => { const r = await run(() => { const b = document.querySelector('[data-key="skill:release-notes"] .pl-open').getBoundingClientRect(); return [b.x + 200, b.y + b.height / 2] }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r[0], y: r[1] }); await wait(200) },
    'right-click': async () => { const r = await run(() => { const b = document.querySelector('[data-key="server:playwright"] .pl-open').getBoundingClientRect(); return [b.x + 220, b.y + b.height / 2] }); await p.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x: r[0], y: r[1], button: 'right', clickCount: 1 }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x: r[0], y: r[1], button: 'right', clickCount: 1 }); await until(p, 'document.querySelector(".menu")', 'the menu') },
    focus: async () => { await run(() => document.querySelector('.pl-find input').focus()); await p.key('ArrowDown'); await p.key('ArrowDown'); await p.key('ArrowDown') },
    'tab-skills': async () => { await run(() => [...document.querySelectorAll('.pl-tabs [role=tab]')].at(-1).click()); await wait(300) },
    search: async () => { await run(() => document.querySelector('.pl-find input').focus()); await p.type('design'); await wait(300) },
    'search-none': async () => { await run(() => document.querySelector('.pl-find input').focus()); await p.type('zzqqx'); await wait(300) },
    'search-link': async () => { await run(() => document.querySelector('.pl-find input').focus()); await p.type('https://mcp.linear.app/mcp'); await wait(300) },
    add: async () => { await run(() => document.querySelector('.pl-addb').click()); await until(p, 'document.activeElement?.id === "pl-text"', 'the field'); await p.type('npx -y @upstash/context7-mcp@latest') },
    'add-plan': async () => { await run(() => document.querySelector('[data-offer="anthropic/docx"] .b').click()); await until(p, 'document.querySelector(".pl-plan")', 'the plan') },
    'switch-failed': async () => { await run(() => document.querySelector('[data-key="skill:db-migrate"] [role=switch]').click()); await until(p, 'document.querySelector(".pl-err")', 'the failure') },
  }
  const runs = [
    ...Object.keys(states).map((s) => [s, s === 'switch-failed' ? 'plugswitchfail' : '', states[s]]),
    ['empty', 'noplugs', states.list], ['many', 'manyplugs', states.list], ['many-servers', 'manyplugs', async () => { await run(() => document.querySelectorAll('.pl-tabs [role=tab]')[1].click()); await wait(300) }],
    ['long', 'long', states.list], ['long-detail', 'long', states['detail-server']], ['trouble', 'plugbad', states.list], ['cant-read', 'plugfail', async () => {}],
  ]
  for (const [w, h] of [[1366, 820], [900, 820]]) {
    await p.size(w, h)
    for (const [name, q, f] of runs) {
      if (only && !only.test(name)) continue
      for (const scheme of ['dark', 'light']) {
        await p.media({ 'prefers-color-scheme': scheme, 'prefers-reduced-motion': 'reduce' })
        await open(q); await f(); await shot(`${name}-${scheme}-${w}`, scheme)
      }
      console.log('ok', name, w)
    }
  }
  if (p.errors.length) console.log('errors', p.errors)
})
