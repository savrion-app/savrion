// Adding a service from the catalogue and signing in to it: the states a person meets. The service and its page are made up, and no
// browser opens. npm run demo first. With a folder behind it: pictures in dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), card = (n) => `.pl-screen [data-key="server:${n}"]`
  const press = (s) => p.run((s) => { const b = document.querySelector(s); if (!b) throw Error(`no ${s}`); b.click() }, s)
  const named = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)); if (!b) throw Error(`no ${t}`); b.click() }, s, t)
  const says = (s, re) => until(p, `(${re}).test(document.querySelector('${s}')?.innerText ?? '')`, `${s} says ${re}`)
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(250); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const open = async (q) => { await p.open(`?full&still&${q}`); await until(p, `document.querySelector('.side-plugins')`, 'the sidebar'); await press('.side-plugins'); await until(p, `document.querySelector('${card('sentry')}')`, 'the list') }
  await p.size(1440, 900)

  await open('x=1'); await says(card('sentry'), /Not connected[\s\S]*sign in once[\s\S]*Connect/); await snap('not-connected')
  await named(`${card('sentry')} .b`, 'Connect'); await says(card('sentry'), /Waiting for your browser[\s\S]*auth\.sentry\.example/); await snap('waiting')
  assert.ok(!(await text(card('sentry'))).includes('state='), 'never the whole address')
  await says(card('sentry'), /Connected/); await press(`${card('sentry')} .pl-open`); await says('.pl-det', /Connected, checked[\s\S]*Sign out[\s\S]*Kept by Claude Code/); await snap('connected')
  await named('.pl-det .b', 'Sign out'); await says('.pl-det', /Not connected/)
  console.log('ok not connected, waiting, connected and signed out')

  await open('signold'); await says(card('sentry'), /Sign-in expired[\s\S]*Sign in again/); await snap('expired')
  await open('signno'); await named(`${card('sentry')} .b`, 'Connect'); await says(card('sentry'), /Access refused[\s\S]*Try again/); await snap('refused')
  await open('signbad'); await named(`${card('sentry')} .b`, 'Connect'); await says(card('sentry'), /isn’t connected\. This service only lets in programs/)
  await open('signwait'); await named(`${card('sentry')} .b`, 'Connect'); await says(card('sentry'), /auth\.sentry/); await named(`${card('sentry')} .b`, 'Stop'); await says(card('sentry'), /Not connected/)
  assert.doesNotMatch(await text(card('sentry')), /You stopped/, 'you know that you stopped it')
  console.log('ok expired, refused, not let in and stopped')

  // From the catalogue: what it is, then straight on to the browser, first for one agent and then for the other.
  await open('x=1'); await until(p, `document.querySelector('[data-offer="service/notion"] .b')`, 'the services'); await press('[data-offer="service/notion"] .b')
  await says('.pl-add', /Add Notion\?[\s\S]*Notion gets what an agent asks[\s\S]*can also change things[\s\S]*once for Claude Code and once for Codex[\s\S]*https:\/\/mcp\.notion\.com\/mcp/)
  assert.equal(await p.run(() => document.querySelectorAll('.pl-add .pi svg[aria-label]').length), 0, 'its name, and not its logo'); await snap('add')
  await named('.pl-add .b', 'Add and sign in'); await says(card('notion'), /1 of 2: for Claude Code/); await says(card('notion'), /2 of 2: for Codex/); await says(card('notion'), /Connected/)
  await press(`${card('notion')} .pl-open`); await says('.pl-det', /Its sign-in goes too/); await named('.pl-end .b', 'Remove'); await until(p, `!document.querySelector('${card('notion')}')`, 'it is gone')
  console.log('ok a service is added, signed in for both and removed')

  for (const w of [900, 480]) { await p.size(1440, 900); await open('signwait'); await p.size(w, 800); await wait(300); await named(`${card('sentry')} .b`, 'Connect'); await says(card('sentry'), /auth\.sentry/); await wait(200)
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.pl-screen')].every((e) => e.scrollWidth <= e.clientWidth)), `nothing sideways at ${w}`); await snap(`waiting-${w}`) }
  assert.deepEqual(p.errors, [])
})
