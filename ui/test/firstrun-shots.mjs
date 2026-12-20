// Pictures of every state of the first start, dark and light, wide and narrow. Headless, with the demo.
// SAVRION_DEMO=<demo build> OUT=<folder> node test/firstrun-shots.mjs [name]
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const out = process.env.OUT ?? join(import.meta.dirname, '../node_modules/.firstrun-shots'), only = process.argv[2]
mkdirSync(out, { recursive: true })
const press = (s, t) => (p) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.trim().startsWith(t)); b.click() }, s, t)
const states = [
  ['01-both-ready', 'empty'],
  ['02-one-ready-one-signed-out', 'empty&codexout'],
  ['03-signed-out', 'empty&signedout'],
  ['04-signing-in', 'empty&signcode', async (p) => { await press('.fr-a button', 'Sign in to Claude')(p); await until(p, () => document.querySelector('.sign-m input'), 'the code field') }],
  ['05-now-ready', 'empty&signedout', async (p) => { await press('.fr-a button', 'Sign in to Claude')(p); await until(p, () => document.querySelector('.fr-a.now'), 'ready') }],
  ['06-nothing-installed', 'empty&noagent'],
  ['07-sent-while-not-ready', 'empty&noagent', async (p) => { await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type('Make a to-do list page for my browser'); await p.key('Enter'); await wait(700) }],
  ['08-check-failed', 'empty&stuck'],
  ['09-offline', 'empty&offline'],
  ['10-example-chosen', 'empty', async (p) => { await press('.fr-ex button', 'Make')(p); await wait(300) }],
  ['11-keyboard-focus', 'empty&noagent', async (p) => { await p.run(() => { const h = document.querySelector('.start h1'); h.tabIndex = -1; h.focus() }); await p.key('Tab'); await wait(200) }],
  ['12-what-each-needs', 'empty&codexout', async (p) => { await press('.fr button[aria-haspopup]', '')(p); await until(p, () => document.querySelector('.cmp-d'), 'the window'); await wait(300) }],
  ['16-hover-example', 'empty', async (p) => { const r = await p.run(() => { const b = document.querySelectorAll('.fr-ex button')[1].getBoundingClientRect(); return [b.left + 30, b.top + 10] }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: r[0], y: r[1] }); await wait(300) }],
  ['17-brought-chats-over', 'empty&old&noagent', async (p) => { await until(p, () => [...document.querySelectorAll('button')].some((b) => b.innerText.trim() === 'Bring them over'), 'what was found'); await p.run(() => [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === 'Bring them over').click()); await until(p, () => document.querySelector('.fr-a'), 'the first task'); await wait(1200) }],
  ['13-settings-agents', 'empty&noagent', async (p) => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await until(p, () => document.querySelector('.side-l .nav'), 'settings'); await press('.side-l .nav', 'Agents')(p); await until(p, () => document.querySelector('.set-in .agent'), 'agents'); await wait(400) }],
]
const sizes = [['1366', 1366, 820], ['900', 900, 700]]
await withEdge(async (p) => {
  const shoot = async (name, q, act, w, h, light) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': light ? 'light' : 'dark', 'prefers-reduced-motion': 'reduce' })
    await p.open('?' + q); await until(p, () => (document.querySelector('.fr-a') && document.querySelector('.start .box textarea')) || document.querySelector('.hello-in'), 'the first start')
    await wait(500); if (act) await act(p)
    writeFileSync(join(out, `${name}-${light ? 'light' : 'dark'}-${w}.png`), await p.shot())
  }
  for (const [name, q, act] of states) {
    if (only && !name.includes(only)) continue
    for (const [, w, h] of sizes) for (const light of [false, true]) await shoot(name, q, act, w, h, light)
  }
  if (!only || only.includes('small')) for (const light of [false, true]) { await shoot('14-very-small', 'empty&signedout&nogit', null, 480, 400, light); await shoot('15-very-small-nothing-installed', 'empty&noagent', null, 480, 400, light) }
  if (p.errors.length) console.log(p.errors.join('\n'))
})
console.log(out)
