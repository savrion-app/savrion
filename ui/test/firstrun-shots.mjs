// Pictures of every state of the first start, dark and light, wide and narrow. Headless, with the demo.
// SAVRION_DEMO=<demo build> OUT=<folder> node test/firstrun-shots.mjs [name]
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.firstrun-shots'), only = process.argv[2], tag = process.env.TAG ? process.env.TAG + '-' : ''
mkdirSync(out, { recursive: true })
const press = (s, t) => async (p) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].some((x) => x.innerText.trim().startsWith(${JSON.stringify(t)}))`, `${s} ${t}`); await p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.trim().startsWith(t)); b.click() }, s, t) }
const box = (p) => p.run(() => document.querySelector('.start .box textarea').focus())
const states = [
  ['01-both-ready', 'empty'],
  ['02-one-ready-one-signed-out', 'empty&codexout'],
  ['03-signed-out', 'empty&signedout'],
  ['04-signing-in', 'empty&signcode', async (p) => { await press('.fr-a button', 'Sign in to Claude')(p); await until(p, () => document.querySelector('.sign-m input'), 'the code field') }],
  ['05-now-ready', 'empty&signedout', async (p) => { await press('.fr-a button', 'Sign in to Claude')(p); await until(p, () => document.querySelector('.fr-a.now'), 'ready') }],
  ['06-nothing-installed', 'empty&noagent'],
  ['07-sent-while-not-ready', 'empty&noagent', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await wait(500) }],
  ['07a-sent-while-signed-out', 'empty&signedout', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await wait(500) }],
  ['07b-sent-then-signed-in', 'empty&signedout', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await press('.dock .fr-a button', 'Sign in to Claude')(p); await until(p, () => document.querySelector('.dock .busy'), 'it starts'); await wait(300) }],
  ['07c-edit-while-waiting', 'empty&signedout', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await press('.fr-e button', 'Edit message')(p); await wait(300) }],
  ['07d-it-didnt-go', 'empty&signedout&refuse', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await press('.dock .fr-a button', 'Sign in to Claude')(p); await until(p, `document.body.innerText.includes('didn’t go')`, 'why'); await wait(300) }],
  ['07e-elsewhere-while-it-waits', 'empty&signedout', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .fr-a'), 'New task'); await wait(400) }],
  ['12a-other-agents-while-waiting', 'empty&signedout', async (p) => { await box(p); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await until(p, () => document.querySelector('.dock .fr-a'), 'the first message'); await press('.fr-x .fr-o', 'Other agents')(p); await until(p, () => document.querySelector('.fr-d'), 'the window'); await wait(300) }],
  ['21-not-ready-later', 'full&still&claudeout&codexout', async (p) => { await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .first-r .fr-o'), 'the line'); await wait(500) }],
  ['08-check-failed', 'empty&stuck', async (p) => { await press('[aria-label^=Model]', '')(p); await until(p, () => document.querySelector('.pk-st'), 'the menu'); await p.run(() => document.querySelector('.pk-g[data-agent=codex]')?.scrollIntoView({ block: 'center' })); await wait(300) }],
  ['09-offline', 'empty&offline'],
  ['10-example-chosen', 'empty', async (p) => { await press('.fr-ex button', 'Make')(p); await wait(300) }],
  ['11-keyboard-focus', 'empty&noagent', async (p) => { await p.run(() => { const h = document.querySelector('.start h1'); h.tabIndex = -1; h.focus() }); await p.key('Tab'); await wait(200) }],
  ['12-other-agents', 'empty&noagent', async (p) => { await press('.fr-x .fr-o', 'Other agents')(p); await until(p, () => document.querySelector('.fr-d'), 'the window'); await wait(300) }],
  ['12b-what-each-needs', 'empty&noagent', async (p) => { await press('.fr-x .fr-o', 'Other agents')(p); await until(p, () => document.querySelector('.fr-d'), 'the window'); await press('.fr-d .acts button', 'What each needs')(p); await until(p, () => document.querySelector('.cmp-d'), 'the table'); await wait(300) }],
  ['18-only-codex', 'empty&noclaude'],
  ['18b-only-codex-signed-out', 'empty&noclaude&codexout'],
  ['19-claude-signed-out-codex-ready', 'empty&claudeout'],
  ['20-only-another-agent', 'empty&onlyother'],
  ['16-hover-example', 'empty', async (p) => { await until(p, () => document.querySelectorAll('.fr-ex button').length > 1, 'the examples'); const r = await p.run(() => { const b = document.querySelectorAll('.fr-ex button')[1].getBoundingClientRect(); return [b.left + 30, b.top + 10] }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r[0], y: r[1] }); await wait(300) }],
  ['17-brought-chats-over', 'empty&old&noagent', async (p) => { await until(p, () => [...document.querySelectorAll('button')].some((b) => b.innerText.trim() === 'Bring them over'), 'what was found'); await p.run(() => [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === 'Bring them over').click()); await until(p, () => document.querySelector('.fr-a'), 'the first task'); await wait(1200) }],
]
const sizes = [['1366', 1366, 820], ['900', 900, 700]].filter(([n]) => !process.env.SIZES || process.env.SIZES.includes(n)), themes = [false, true].filter((l) => !process.env.THEMES || process.env.THEMES.includes(l ? 'light' : 'dark'))
await withEdge(async (p) => {
  const shoot = async (name, q, act, w, h, light) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': light ? 'light' : 'dark', 'prefers-reduced-motion': 'reduce' })
    await p.open('?' + q); await until(p, () => document.querySelector('.start .box textarea') || document.querySelector('.hello-in') || document.querySelector('.box textarea'), 'the first start')
    // The first start fills in as the lazy parts arrive: the line (or its hidden place) and, where there is room, the examples.
    if (!q.startsWith('full')) await until(p, () => document.querySelector('.hello-in') || (document.querySelector('.start .fr') && (document.querySelector('.fr-ex button') || !document.querySelector('.fr-ex'))), 'the line and examples')
    await wait(500); if (act) await act(p)
    writeFileSync(join(out, `${name}-${tag}${light ? 'light' : 'dark'}-${w}.png`), await p.shot())
  }
  for (const [name, q, act] of states) {
    if (only && !only.split(',').some((o) => name.includes(o))) continue
    for (const [, w, h] of sizes) for (const light of themes) await shoot(name, q, act, w, h, light)
  }
  if (!only || only.includes('small')) for (const light of themes) { await shoot('14-very-small', 'empty&signedout&nogit', null, 480, 400, light); await shoot('15-very-small-nothing-installed', 'empty&noagent', null, 480, 400, light) }
  if (p.errors.length) console.log(p.errors.join('\n'))
})
console.log(out)
