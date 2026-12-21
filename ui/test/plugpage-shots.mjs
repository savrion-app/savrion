// Pictures of the page of one plugin, MCP server or skill, dark and light, 1366 and 900 wide. Headless Edge with the demo.
// SAVRION_DEMO=<demo build> OUT=<folder> TAG=<before|after|r1..> [ONLY=<regex>] [WIDTHS=1366,900] node ui/test/plugpage-shots.mjs
// Saves <TAG>-<theme>-<width>-<state>.png, and <...>-scrolled.png when the page is longer than the window.
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.plugpage-shots'), tag = process.env.TAG ?? 'after'
const only = process.env.ONLY ? new RegExp(process.env.ONLY) : null
mkdirSync(out, { recursive: true })
const states = [
  ['plugin', '', 'plugin:frontend-design'],
  ['server', '', 'server:playwright'],
  ['signin', '', 'server:sentry'],
  ['failed', '', 'server:postgres'],
  ['skill', '', 'skill:release-notes'],
  ['skill-in-plugin', '', 'skill:frontend-design:design'],
  ['account', '', 'server:claude.ai gmail'],
  ['plugin-off', '', 'plugin:commit-commands'],
]

await withEdge(async (p) => {
  for (const [w, h] of [[1366, 820], [900, 700]].filter(([w]) => !process.env.WIDTHS || process.env.WIDTHS.split(',').includes(String(w)))) for (const theme of ['dark', 'light']) for (const [name, q, key] of states) {
    if (only && !only.test(name)) continue
    await p.size(w, h); await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
    await p.open(`?full&still&${q}`)
    await until(p, () => document.querySelector('.side-plugins'), 'the sidebar')
    await p.run(() => document.querySelector('.side-plugins').click())
    await until(p, `document.querySelector('[data-key="${key}"] .pl-open')`, key)
    await p.run(`document.querySelector('[data-key="${key}"] .pl-open').click()`)
    await until(p, `document.querySelector('.pl-det[data-key="${key}"]')`, 'its page')
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 }); await wait(500)
    const file = `${tag}-${theme}-${w}-${name}`
    writeFileSync(join(out, file + '.png'), await p.shot())
    if (await p.run(() => { const s = document.querySelector('.pl-screen'); if (s.scrollHeight <= s.clientHeight + 20) return false; s.scrollTop = s.scrollHeight; return true })) { await wait(300); writeFileSync(join(out, file + '-scrolled.png'), await p.shot()) }
    console.log('ok', file)
  }
  if (p.errors.length) console.log('errors', p.errors)
})
