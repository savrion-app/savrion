// Plugins: a screen of its own next to the sidebar. One row for what both agents have, a page for each, switches that say when
// they fail, adding from a link after a clear question, search, many of them, none, and small windows. npm run demo first.
// With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), row = (key) => `.pl-screen [data-key="${key}"]`
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(250); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const press = (s) => p.run((s) => document.querySelector(s).click(), s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const named = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)); if (!b) throw Error(`no ${t}`); b.click() }, s, t)
  const isOn = (key) => p.run((s) => document.querySelector(s)?.getAttribute('aria-checked') ?? null, `${row(key)} [role=switch]`)
  const turned = (key, to) => until(p, `document.querySelector('${row(key)} [role=switch]')?.getAttribute('aria-checked') === '${to}' && !document.querySelector('${row(key)} [aria-busy]')`, `${key} is ${to}`)
  // Every start is like on a new computer: the Plugins screen is remembered as the last one, and must not come back here.
  const box = async (q) => { await p.open(`?full&still&${q}`); await until(p, `document.querySelector('.box textarea')`, 'the box') }
  const plugins = async () => { await press('.side-plugins'); await until(p, `document.querySelector('.pl-screen .pl, .pl-screen .pl-empty, .pl-screen .pl-none')`, 'the plugins') }
  const scope = async (t) => { await press('[aria-label^="Where the switches count"]'); await wait(80); await named('.menu .mi', t); await wait(150) }
  const slash = async () => {
    await press('.side .nav'); await until(p, `document.querySelector('.box textarea')`, 'the box')
    if (await p.run(() => /No folder/.test(document.querySelector('[aria-label^=Folder]').innerText))) {
      await press('[aria-label^=Folder]'); await until(p, `[...document.querySelectorAll('.menu .mi')].some(b => b.innerText.trim().startsWith('tidepool'))`, 'the project')
      await named('.menu .mi', 'tidepool'); await until(p, `document.querySelector('[aria-label^=Folder]')?.innerText.includes('tidepool')`, 'the chosen folder')
    }
    await p.run(() => document.querySelector('.box textarea').focus()); await p.type('/')
    await until(p, `document.querySelector('#pmt [role=option]')`, 'the slash menu')
    const t = await text('#pmt'); await p.key('Backspace'); await until(p, `!document.querySelector('#pmt')`, 'the slash menu closed')
    return t
  }
  await p.size(1440, 900)

  await box('x=1'); await plugins(); await snap('list')
  assert.ok(await p.run(() => !!(document.querySelector('aside[aria-label=Tasks]') && !document.querySelector('aside[aria-label=Settings]') && document.querySelector('.side-plugins.on'))), 'the sidebar stays, with Plugins chosen')
  assert.equal(await p.run(() => document.querySelectorAll('[data-key="plugin:frontend-design"]').length), 1, 'the plugin both agents have is one row')
  assert.equal(await p.run(() => document.querySelectorAll('[data-key="plugin:frontend-design"] .pl-ag').length), 2, 'with both agents'); assert.equal(await p.run(() => document.querySelectorAll('[data-key="plugin:frontend-design"] .pl-ag.off').length), 1, 'and Codex has it off')
  assert.match(await text(row('plugin:frontend-design')), /Only in Claude Code/)
  assert.equal(await p.run(() => document.querySelectorAll('[data-key="server:playwright"] .pl-ag').length), 2)
  assert.ok(await p.run(() => !!(document.querySelector('[data-key="server:postgres"] .pi svg[aria-label=PostgreSQL]') && document.querySelector('[data-key="server:claude.ai gmail"] .pi svg[aria-label=Gmail]') && document.querySelector('[data-key="server:playwright"] .pi-own svg[aria-label=Playwright]') && document.querySelector('[data-key="plugin:frontend-design"] .pi-none .i') && document.querySelectorAll('[data-key="server:claude.ai gmail"] .pi stop').length > 4)), 'their own marks in full colour, the icon of a plugin when there is none')
  assert.match(await text('[aria-label="Needs attention"]'), /postgres[\s\S]*Doesn’t work[\s\S]*sentry[\s\S]*Not connected/)
  assert.equal(await isOn('server:claude.ai gmail'), null); assert.match(await text(row('server:claude.ai gmail')), /Always on/)
  assert.match(await text(row('plugin:commit-commands')), /Off in Claude Code/); assert.equal(await isOn('skill:frontend-design:design'), null)
  console.log('ok a screen of its own, one row for what both agents have, with its own mark')

  // It isn't in the list of Settings, but its search finds it. Then it stays in Settings, also for the page of one of them, and Back goes to the work.
  const inSet = () => p.run(() => !!document.querySelector('aside[aria-label=Settings]') && !document.querySelector('aside[aria-label=Tasks]'))
  const byWord = async () => {
    await p.run(() => { const e = document.querySelector('aside[aria-label=Settings] .set-find input'); e.focus(); e.select() }); await p.type('mcp servers')
    await until(p, `[...document.querySelectorAll('.set-page .ln.to')].some((b) => /^Apps, skills and plugins/.test(b.innerText.trim()))`, 'the search finds Plugins'); await p.run(() => [...document.querySelectorAll('.set-page .ln.to')].find((b) => /^Apps, skills and plugins/.test(b.innerText.trim())).click())
  }
  await box('x=1'); await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await until(p, `document.querySelector('aside[aria-label=Settings] .set-find input')`, 'the settings')
  assert.equal(await p.run(() => [...document.querySelectorAll('aside[aria-label=Settings] .side-l .nav')].some((b) => b.innerText.trim() === 'Plugins')), false, 'not in the list'); await byWord()
  await until(p, `document.querySelector('.pl-screen .pl')`, 'the plugins'); assert.ok(await inSet(), 'the list of the settings stays'); await snap('settings')
  await press(`${row('plugin:frontend-design')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page'); assert.ok(await inSet(), 'also for one of them'); await snap('settings-one')
  await p.key('Escape'); await until(p, `!document.querySelector('.pl-det') && document.querySelector('.pl-screen .pl')`, 'back in the list'); assert.ok(await inSet())
  await press(`${row('plugin:frontend-design')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page'); await press('.pl-crumb > button'); await until(p, `!document.querySelector('.pl-det')`, 'back with its title'); assert.ok(await inSet())
  await named('aside[aria-label=Settings] .nav', 'Agents and models'); await until(p, `document.querySelector('.set-page h1')?.innerText === 'Agents and models'`, 'another page'); await byWord(); await until(p, `document.querySelector('.pl-screen .pl')`, 'the plugins again')
  await p.run(() => document.querySelector('aside[aria-label=Settings] input').focus()); await p.type('font'); await until(p, `/with “font”/.test(document.querySelector('.set-page h1')?.innerText ?? '')`, 'what a search found'); await p.key('Escape'); await until(p, `document.querySelector('.pl-screen .pl')`, 'and then Plugins again')
  await named('aside[aria-label=Settings] .nav', 'Back'); await until(p, `document.querySelector('.box textarea') && document.querySelector('aside[aria-label=Tasks]')`, 'the work'); console.log('ok from Settings it stays in Settings')
  await box('x=1'); await plugins()

  // Its page: a switch for each agent where the engine has one for each.
  // Savrion starts Claude with its hooks off, so the page of a plugin with one says so.
  await press(`${row('plugin:commit-commands')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page')
  await until(p, `/Its hook doesn’t run in Claude Code here/.test(document.querySelector('.pl-det')?.innerText ?? '')`, 'its hook'); assert.doesNotMatch(await text('.pl-det'), /Runs programs on this computer|Codex runs its/)
  await p.key('Escape'); await until(p, `!document.querySelector('.pl-det')`, 'back in the list')
  await press(`${row('plugin:frontend-design')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page'); await snap('plugin')
  assert.match(await text('.title-l'), /Plugins[\s\S]*frontend-design/)
  assert.equal(await p.run(() => document.querySelectorAll('.pl-agent [role=switch]').length), 2, 'one switch for each agent')
  await p.run(() => document.querySelectorAll('.pl-agent [role=switch]')[1].click())
  await until(p, `document.querySelectorAll('.pl-agent [role=switch]')[1]?.getAttribute('aria-checked') === 'true' && !document.querySelector('.pl-det [aria-busy]')`, 'Codex has it too')
  assert.match(await text('.pl-det'), /What it can do[\s\S]*design[\s\S]*What it can reach[\s\S]*Version and source/); await named('.pl-det .pl-ln.to', 'design'); await until(p, `document.querySelector('.pl-det[data-key="skill:frontend-design:design"]')`, 'the skill in it')
  assert.match(await text('.pl-det'), /Part of[\s\S]*frontend-design/)
  await p.key('Escape'); await until(p, `document.querySelector('.pl-det[data-key="plugin:frontend-design"]')`, 'back to the plugin')
  await p.key('Escape'); await until(p, `!document.querySelector('.pl-det') && document.querySelector('.pl-screen .pl')`, 'back to the list')
  assert.ok(await p.run(() => document.activeElement?.closest('[data-key]')?.dataset.key === 'plugin:frontend-design'), 'on the row you opened')
  assert.doesNotMatch(await text(row('plugin:frontend-design')), /Only in/)
  await press(`${row('server:playwright')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page')
  assert.equal(await p.run(() => document.querySelectorAll('.pl-agent [role=switch]').length), 0, 'skills and servers have one switch for both'); assert.match(await text('.pl-det'), /One switch for both agents[\s\S]*Runs on this computer[\s\S]*npx -y @playwright\/mcp@latest/)
  // The one thing to do on the page: Turn off, then Turn on, and the list follows.
  await named('.pl-do .b', 'Turn off'); await until(p, `[...document.querySelectorAll('.pl-do .b')].some((b) => b.innerText.trim() === 'Turn on')`, 'it is off')
  await named('.pl-do .b', 'Turn on'); await until(p, `[...document.querySelectorAll('.pl-do .b')].some((b) => b.innerText.trim() === 'Turn off')`, 'it is on again')
  await snap('server'); await press('.pl-crumb button'); await until(p, `!document.querySelector('.pl-det')`, 'the list')
  console.log('ok each has a page, with a switch for each agent where that can be, and Esc goes back')

  await press(`${row('skill:db-migrate')} [role=switch]`); await turned('skill:db-migrate', 'false')
  const t1 = await slash(); assert.match(t1, /release-notes/); assert.doesNotMatch(t1, /db-migrate/)
  await plugins(); await press('[aria-label^="Where the switches count"]'); await wait(80); await p.run(() => document.querySelectorAll('.menu .mi')[1].click()); await wait(150); const name = await p.run(() => document.querySelector('.pl-w').innerText)
  await until(p, `document.querySelector('${row('server:shop-db')}')`, 'the project')
  assert.equal(await isOn('skill:db-migrate'), 'false'); await press(`${row('skill:db-migrate')} [role=switch]`); await turned('skill:db-migrate', 'true')
  assert.match(await text(row('server:shop-db')), /Not checked yet/); assert.equal(await isOn('server:shop-db'), 'true', 'a server of the project that you said yes to has a switch'); await snap('project')
  await press(`${row('skill:db-migrate')} .pl-open`); await until(p, `document.querySelector('.pl-det')`, 'its page'); assert.match(await text('.pl-det'), new RegExp(`Only in ${name}`)); await named('.pl-det .b', 'Same as everywhere'); await until(p, `[...document.querySelectorAll('.pl-do .b')].some((b) => b.innerText.trim() === 'Turn on') && !/Same as everywhere/.test(document.querySelector('.pl-det').innerText)`, 'as everywhere again')
  await p.key('Escape'); await until(p, `!document.querySelector('.pl-det')`, 'the list')
  await scope('Everywhere'); await press(`${row('skill:db-migrate')} [role=switch]`); await turned('skill:db-migrate', 'true'); assert.match(await slash(), /db-migrate/)
  console.log('ok a switch for everywhere and one for a project, and the / menu follows')

  await plugins(); await named('.pl-gh .b', 'Check all'); await sees(/Checking/); await until(p, `!/Checking/.test(document.body.innerText)`, 'the answers'); await wait(100)
  assert.match(await text(row('server:playwright')), /Works/)
  await press('.pl-addb'); await until(p, `document.activeElement?.id === 'pl-text'`, 'the field has the keys')
  await p.type('npx x --api-key=abc'); await p.key('Enter'); await sees(/has a key in it/)
  await p.run(() => document.querySelector('#pl-text').select()); await p.type('npx -y @upstash/context7@latest'); await named('.pl-add .b', 'Look at it'); await sees(/Let your agents run this/)
  assert.match(await text('.pl-add'), /npx -y @upstash\/context7@latest[\s\S]*same rights as you[\s\S]*newest version/); assert.equal(await p.run((s) => !!document.querySelector(s), row('server:upstash')), false, 'nothing before the yes')
  await snap('question')
  await p.run(() => document.querySelector('.pl-add input').select()); await p.type('docs'); await wait(150); await named('.pl-l [role=radio]', 'Also in'); await wait(80)
  assert.match(await text('.pl-add'), /claude mcp add --scope user docs -- npx[\s\S]*codex mcp add docs -- npx/)
  await named('.pl-l [role=radio]', 'Only when'); await named('.pl-add .b', 'Yes, add it'); await until(p, `document.querySelector('${row('server:docs')}') && !document.querySelector('.pl-add')`, 'it is in the list')
  // Right click: what you can do with it, also taking it out.
  await p.run((s) => document.querySelector(s).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 500, clientY: 300 })), `${row('server:docs')} .pl-open`); await until(p, `document.querySelector('.menu')`, 'the menu')
  assert.match(await text('.menu'), /Open[\s\S]*Turn off[\s\S]*Check now[\s\S]*Copy the command[\s\S]*Remove/); await snap('menu')
  await p.media({ 'prefers-reduced-motion': 'no-preference' })
  await p.run(() => { window.left = false; new MutationObserver(() => { if (document.querySelector('.pl-screen .leaving[data-key="server:docs"]')) window.left = true }).observe(document.body, { childList: true, subtree: true, attributes: true }) })
  await named('.menu .mi', 'Remove'); await until(p, `!document.querySelector('${row('server:docs')}')`, 'it is gone'); assert.equal(await p.run(() => window.left), true, 'it goes with motion')
  await named('.toast .b, .toast button', 'Undo'); await until(p, `document.querySelector('${row('server:docs')}')`, 'it is back')
  await p.run((s) => document.querySelector(s).dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: 500, clientY: 300 })), `${row('server:playwright')} .pl-open`); await until(p, `document.querySelector('.menu')`, 'the menu'); assert.doesNotMatch(await text('.menu'), /Remove/); await p.key('Escape')
  console.log('ok nothing is added before the yes, and what was added can be removed and brought back')

  // Keys: / finds, arrows go from row to row, Esc clears.
  await p.run(() => document.querySelector('.pl-screen').focus()); await p.run(() => document.querySelector('.pl-screen').dispatchEvent(new KeyboardEvent('keydown', { key: '/', bubbles: true, cancelable: true })))
  assert.ok(await p.run(() => document.activeElement === document.querySelector('.pl-find input')), '/ goes to the search')
  await p.type('sentry'); await until(p, `document.querySelectorAll('.pl-screen [data-key]').length === 1`, 'one is left'); await p.key('Escape'); await until(p, `document.querySelectorAll('.pl-screen .pl').length > 5`, 'all are back')
  await p.key('ArrowDown'); const a = await p.run(() => document.activeElement.closest('[data-key]')?.dataset.key); await p.key('ArrowDown'); const b = await p.run(() => document.activeElement.closest('[data-key]')?.dataset.key)
  assert.ok(a && b && a !== b, 'the arrows go from row to row'); await p.key('Enter'); await until(p, `document.querySelector('.pl-det[data-key="${b}"]')`, 'Enter opens it'); await p.key('Escape')
  await p.run(() => document.querySelector('.pl-find input').focus()); await p.type('zzqqx'); await sees(/Nothing with “zzqqx”/); await snap('none-found')
  await named('.pl-none .b', 'Clear the search'); await p.type('https://mcp.linear.app/mcp'); await sees(/looks like the link/); await named('.pl-none .b', 'Add it from a link'); await sees(/Connect your agents to this/); await p.key('Escape'); await until(p, `!document.querySelector('.pl-add')`, 'closed')
  console.log('ok keys, search, and a search that finds nothing offers what helps')

  // A switch that doesn't work says so where you clicked, and a fast second click waits for the first.
  await box('plugswitchfail'); await plugins()
  await p.run((s) => { const b = document.querySelector(s); b.click(); b.click(); b.click() }, `${row('skill:db-migrate')} [role=switch]`)
  await until(p, `document.querySelector('${row('skill:db-migrate')} .pl-err')`, 'the failure'); assert.match(await text(row('skill:db-migrate')), /didn’t switch[\s\S]*disk is full/)
  assert.equal(await isOn('skill:db-migrate'), 'true', 'it stays as it is'); await snap('failed')
  await named(`${row('skill:db-migrate')} .b`, 'Try again'); await turned('skill:db-migrate', 'false'); assert.equal(await p.run((s) => !!document.querySelector(s), `${row('skill:db-migrate')} .pl-err`), false)
  await p.run((s) => { const b = document.querySelector(s); b.click(); b.click() }, `${row('skill:release-notes')} [role=switch]`); await turned('skill:release-notes', 'false')
  await wait(300); assert.equal(await isOn('skill:release-notes'), 'false', 'a double click is one click')
  console.log('ok a failed switch says why and tries again, and a double click is one click')

  await box('plugbad&manyplugs'); await plugins(); await sees(/wrong at line 14/); await named('.pl-more', '55 more skills'); await until(p, `document.querySelectorAll('.pl-screen .pl').length > 60 && document.querySelector('[role=tab][aria-selected=true]')?.innerText.startsWith('Skills')`, 'all of them'); await snap('many')
  await box('plugfail'); await plugins(); await sees(/can’t be read now/); await named('.pl-none .b', 'Try again'); await until(p, `document.querySelector('.pl-screen .pl')`, 'the list')
  await box('noplugs'); await plugins(); await sees(/Give your agents more to work with/); assert.match(await text('.pl-empty'), /Skills[\s\S]*Apps[\s\S]*Plugins/); await snap('empty')
  await sees(/Recommended[\s\S]*Most used/)
  console.log('ok many of them, a broken file, a list that can’t be read, and none')

  for (const w of [900, 480]) {
    await p.size(1440, 900); await box('plugnames'); await plugins(); await p.size(w, 800); await wait(300)
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.pl-screen')].every((e) => e.scrollWidth <= e.clientWidth)), `nothing sideways at ${w}`); await snap(`list-${w}`)
    await p.run(() => document.querySelector('[data-key="server:sentry"] .pl-open').click()); await until(p, `document.querySelector('.pl-det')`, 'its page')
    assert.ok(await p.run(() => [...document.querySelectorAll('.pl-screen')].every((e) => e.scrollWidth <= e.clientWidth)), `its page at ${w}`); await snap(`page-${w}`)
  }
  console.log('ok small windows')
  assert.deepEqual(p.errors, [])
})
