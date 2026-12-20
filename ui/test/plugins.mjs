// Settings, Plugins: what your agents have, the switches, Check, and adding one after a clear question. npm run demo first. With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), row = (id) => `[data-plug="${id}"]`
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(250); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const press = (s) => p.run((s) => document.querySelector(s).click(), s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const named = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)); if (!b) throw Error(`no ${t}`); b.click() }, s, t)
  const isOn = (id) => p.run((s) => document.querySelector(s)?.getAttribute('aria-checked') ?? null, `${row(id)} [role=switch]`)
  const turned = (to) => until(p, `document.querySelector('[data-plug="skill:db-migrate"] [role=switch]')?.getAttribute('aria-checked') === '${to}'`, `the switch is ${to}`)
  const box = async (q) => { await p.open('?full', true); await p.run(() => localStorage.clear()); await p.open(`?full&still&${q}`, true); await until(p, `document.querySelector('.box textarea')`, 'the box') }
  const settings = async () => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await until(p, `[...document.querySelectorAll('.side-l .nav')].some((b) => b.innerText.startsWith('Plugins'))`, 'the pages'); await named('.side-l .nav', 'Plugins') }
  const list = () => until(p, `document.querySelector('.pl-page .pl')`, 'the list')
  const scope = async (t) => { await press('[aria-label^="Where the switches count"]'); await wait(80); await named('.menu .mi', t); await wait(150) }
  const slash = async () => {
    await p.key('Escape')
    await until(p, `document.querySelector('.box textarea')`, 'the box')
    if (await p.run(() => /No folder/.test(document.querySelector('[aria-label^=Folder]').innerText))) {
      await press('[aria-label^=Folder]')
      await until(p, `[...document.querySelectorAll('.menu .mi')].some(b => b.innerText.trim().startsWith('tidepool'))`, 'the project')
      await named('.menu .mi', 'tidepool')
      await until(p, `document.querySelector('[aria-label^=Folder]')?.innerText.includes('tidepool')`, 'the chosen folder')
    }
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type('/')
    await until(p, `document.querySelector('#pmt [role=option]')`, 'the slash menu')
    const t = await text('#pmt')
    await p.key('Backspace')
    await until(p, `!document.querySelector('#pmt')`, 'the slash menu closed')
    return t
  }
  await p.size(1440, 900)

  await box('x=1'); await settings(); await list(); await snap('list')
  assert.equal(await p.run((s) => document.querySelectorAll(s + ' .pl-a svg, ' + s + ' .pl-a img').length, row('server:playwright')), 2, 'one row with two logos')
  assert.match(await text(row('server:sentry')), /Needs a sign-in/); assert.match(await text(row('server:postgres')), /Doesn’t work/)
  assert.equal(await isOn('server:claude.ai gmail'), null); assert.match(await text(row('server:claude.ai gmail')), /Always on/)
  assert.match(await text(row('plugin:commit-commands')), /Off in Claude Code/); assert.equal(await isOn('skill:frontend-design:design'), null)
  await press(`${row('server:postgres')} .pl-b`); await sees(/isn’t on this computer/); assert.match(await text(row('server:postgres')), /Gets DATABASE_URL/); await snap('open')
  console.log('ok what both agents have is one row, and a row without a switch says why')

  await press(`${row('skill:db-migrate')} [role=switch]`); await turned('false')
  const t1 = await slash(); assert.match(t1, /release-notes/); assert.doesNotMatch(t1, /db-migrate/)
  await settings(); await list(); await press('[aria-label^="Where the switches count"]'); await wait(80); await p.run(() => document.querySelectorAll('.menu .mi')[1].click()); await wait(150); const name = await p.run(() => document.querySelector('.pl-w').innerText)
  assert.equal(await isOn('skill:db-migrate'), 'false'); await press(`${row('skill:db-migrate')} [role=switch]`); await turned('true'); assert.ok((await text(row('skill:db-migrate'))).includes(`Only in ${name}`)); assert.match(await text(row('server:shop-db')), /Not checked yet/); assert.equal(await isOn('server:shop-db'), 'true', 'a server of the project that you said yes to has a switch'); await snap('project')
  await press(`${row('skill:db-migrate')} .pl-b`); await wait(80); await named(`${row('skill:db-migrate')} .b`, 'Same as everywhere'); await turned('false')
  await scope('Everywhere'); await press(`${row('skill:db-migrate')} [role=switch]`); await turned('true'); assert.match(await slash(), /db-migrate/)
  console.log('ok a switch for everywhere and one for a project, and the / menu follows')

  await settings(); await list(); await named('.pl-t .b', 'Check all'); await sees(/Checking/); await until(p, `!/Checking/.test(document.body.innerText)`, 'the answers'); await wait(100)
  assert.match(await text(row('server:playwright')), /Works/)
  await named('.pl-t .b', 'Add a tool server'); await until(p, `document.activeElement?.id === 'pl-text'`, 'the field has the keys')
  await p.type('npx x --api-key=abc'); await p.key('Enter'); await sees(/has a key in it/)
  await p.run(() => document.querySelector('#pl-text').select()); await p.type('npx -y @upstash/context7@latest'); await named('.pl-add .b', 'Look at it'); await sees(/Let your agents run this/)
  assert.match(await text('.pl-add'), /npx -y @upstash\/context7@latest[\s\S]*same rights as you[\s\S]*newest version/); assert.equal(await p.run((s) => document.querySelector(s), row('server:upstash')), null, 'nothing before the yes')
  await snap('question')
  await p.run(() => document.querySelector('.pl-add input').select()); await p.type('docs'); await wait(150); await named('.pl-l [role=radio]', 'The agents'); await wait(80)
  assert.match(await text('.pl-add'), /claude mcp add --scope user docs -- npx[\s\S]*codex mcp add docs -- npx/); await snap('commands')
  await named('.pl-l [role=radio]', 'Savrion only'); await named('.pl-add .b', 'Yes, add it'); await until(p, `document.querySelector('${row('server:docs')}')`, 'it is in the list')
  await press(`${row('server:docs')} .pl-b`); await wait(80); await named(`${row('server:docs')} .b`, 'Take it out'); await until(p, `!document.querySelector('${row('server:docs')}')`, 'it is gone')
  await named('.toast .b, .toast button', 'Undo'); await until(p, `document.querySelector('${row('server:docs')}')`, 'it is back')
  await press(`${row('server:playwright')} .pl-b`); await wait(80); assert.doesNotMatch(await text(row('server:playwright')), /Take it out/)
  console.log('ok nothing is added before the yes, and what was added can be taken out and brought back')

  await p.run(() => document.querySelector('.pl-t input').focus()); await p.type('sentry'); await until(p, `document.querySelectorAll('.pl').length === 1`, 'one is left'); await p.key('Escape'); await until(p, `document.querySelectorAll('.pl').length > 5`, 'all are back')
  await box('plugbad&manyplugs'); await settings(); await list(); await sees(/wrong at line 14/); await named('.pl-page .b', '48 more'); await until(p, `document.querySelectorAll('.pl').length > 60`, 'all of them'); await snap('trouble')
  await box('plugfail'); await settings(); await sees(/can’t be read now/); await named('.set-in .b', 'Try again'); await list()
  await box('noplugs'); await settings(); await sees(/Nothing here yet/); await snap('empty')
  console.log('ok searching, many of them, a broken file, and none')

  for (const w of [1000, 480]) {
    await p.size(1440, 900); await box('plugnames'); await settings(); await list(); await named('.pl-t .b', 'Add a tool server'); await wait(80); await p.type('https://mcp.linear.app/mcp'); await p.key('Enter'); await sees(/Connect your agents/)
    await p.size(w, 800)
    // Edge can report the new viewport before the app receives its resize event.
    await until(p, w === 480
      ? "document.documentElement.dataset.w === 'narrow' && !document.querySelector('.side-l')"
      : "document.documentElement.dataset.w === 'medium' && document.querySelector('.side-l')", 'the resized settings layout')
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && document.querySelector('.set-page').scrollWidth <= document.querySelector('.set-page').clientWidth)); await snap(`question-${w}`)
    await p.run(() => [...document.querySelectorAll('.pl-add .b')].at(-1).click()); await wait(80); await press(`${row('server:sentry')} .pl-b`); await wait(100); assert.ok(await p.run(() => document.querySelector('.set-page').scrollWidth <= document.querySelector('.set-page').clientWidth)); await snap(`list-${w}`)
  }
  console.log('ok small windows')
  assert.deepEqual(p.errors, [])
})
