// Accessibility check with axe-core on every screen and state, in dark and in light, and with text at 200%.
// Every rule of WCAG 2.2 A and AA that axe can test. At 200% nothing may scroll sideways out of the window.
// `node test/a11y.mjs --report` lists what it found instead of failing. ONLY=<regex> checks only the screens whose name fits,
// MODES=dark,light,dark200,light200,keys picks the modes; keys walks every screen with Tab alone.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { until, wait, withEdge } from './edge.mjs'

const axe = readFileSync(createRequire(import.meta.url).resolve('axe-core/axe.min.js'), 'utf8')
const report = process.argv.includes('--report')
const only = process.env.ONLY ? new RegExp(process.env.ONLY, 'i') : null
const modes = (process.env.MODES ?? 'dark,light,dark200,light200,keys').split(',')
const tags = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']
const J = JSON.stringify

// ---------- ways to get somewhere
const there = (p, s, what = s) => until(p, `!!document.querySelector(${J(s)})`, what)
const click = (p, q, text = '') => p.run(`(() => { const b = [...document.querySelectorAll(${J(q)})].find((x) => ${J(text)} === '' || x.innerText.trim().startsWith(${J(text)}) || x.title?.startsWith(${J(text)}) || x.getAttribute('aria-label')?.startsWith(${J(text)})); b?.focus(); b?.click(); return !!b })()`)
const must = async (p, q, text) => { if (!(await click(p, q, text))) throw new Error(`Nothing to click: ${q} ${text ?? ''}`) }
const task = async (p, title) => { await must(p, '.nav.task', title); await there(p, '[data-chat], .review, .ov', title); await wait(400) }
const rclick = async (p, q, text = '') => {
  const xy = await p.run(`(() => { const e = [...document.querySelectorAll(${J(q)})].find((x) => x.offsetParent && (!${J(text)} || x.innerText.trim().startsWith(${J(text)}) || x.title?.startsWith(${J(text)}))); if (!e) return null; e.scrollIntoView({ block: 'center' }); const r = e.getBoundingClientRect(); return [r.x + Math.min(r.width / 2, 120), r.y + r.height / 2] })()`)
  if (!xy) throw new Error(`Nothing to right-click: ${q} ${text}`)
  for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x: xy[0], y: xy[1], button: type === 'mouseMoved' ? 'none' : 'right', clickCount: 1 })
  await there(p, '[role=menu]', 'menu')
}
const menu = () => '[role=menu], [role=listbox], [role=dialog]'
const appOf = async (p, name) => { await must(p, '.side-plugins', ''); await there(p, '.sv'); await must(p, `[data-service=${name}] .pl-open`, ''); await there(p, '.pl-det') }
const settingsPage = async (p, name) => { await must(p, '.side-b .nav', 'Settings'); await there(p, '.set-page'); if (name) { await must(p, '.side-l .nav', name); await wait(500) } }
const side = async (p, name, sel) => { await must(p, '.side > .nav, .side-b .nav', name); await there(p, sel, name); await wait(300) }
const recovered = async (p) => {
  // A message kept aside after a send that wasn't confirmed (see recovery-design.mjs).
  await p.run(() => {
    const tide = [...document.querySelectorAll('.side-p')].find((e) => e.textContent.includes('tidepool')).dataset.key.replace(/^p:/, '')
    localStorage['draft:starting'] = JSON.stringify([{ text: 'Make the header fit on a phone', files: [], at: new Date(Date.now() - 3600_000).toISOString(), where: { agent: 'claude', model: 'opus-5.5', project: tide } }])
  })
}

/// [name, query, how to get there]. Every one starts fresh, with reduced motion.
const screens = [
  // New task and the first run
  ['New task', '?full&still', (p) => there(p, '.start .box textarea', 'the box')],
  ['New task, nothing typed yet', '?empty&still', (p) => there(p, '.start .box textarea', 'the box')],
  ['First run', '?empty', async (p) => { await there(p, '.fr, .hello-in', 'first run') }],
  ['First run, no agent', '?empty&noagent', async (p) => { await there(p, '.fr-a, .hello-in', 'first run') }],
  ['First run, signed out', '?empty&signedout', async (p) => { await there(p, '.fr-a, .hello-in', 'first run') }],
  ['First run, offline', '?empty&stuck&offline', async (p) => { await there(p, '.fr-a, .hello-in', 'first run') }],
  ['First run, sent before ready', '?empty&signedout', async (p) => { await there(p, '.fr-a', 'first run'); await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type('Make a page'); await p.key('Enter'); await there(p, '.dock .fr-a', 'the first message') }],
  ['First run, other agents', '?empty&noagent', async (p) => { await there(p, '.fr-a', 'first run'); await must(p, 'button', 'Other agents'); await there(p, '[role=dialog]') }],
  ['First run, what each needs', '?empty&noagent', async (p) => { await there(p, '.fr-a', 'first run'); await must(p, 'button', 'Other agents'); await there(p, '[role=dialog]'); await must(p, '.fr-d button', 'What each needs'); await there(p, '.cmp-d') }],
  // Chat
  ['Chat answered', '?full&still', (p) => task(p, 'Fix double')],
  ['Chat working', '?full&still', (p) => task(p, 'Upgrade to Vite')],
  ['Chat working with notes', '?full&still&donewhen&notes', (p) => task(p, 'Upgrade to Vite')],
  ['Chat approval, command', '?full&still', (p) => task(p, 'Try the migration')],
  ['Chat approval, edit', '?full&still', (p) => task(p, 'Change the rules file')],
  ['Chat approval, page', '?full&still&agentpage', (p) => task(p, 'Look at the cart')],
  ['Chat made pictures and speech', '?full&still&connected', (p) => task(p, 'A picture for the harbour')],
  ['Chat making pictures and speech', '?full&still&making', (p) => task(p, 'Pictures for the harbour')],
  ['Chat pictures that didn’t come', '?full&still&makingcut', async (p) => { await task(p, 'Pictures for the harbour'); await there(p, '.mk-no') }],
  ['Chat approval, a paid picture', '?full&still&connected', (p) => task(p, 'Make a poster of a red fox')],
  ['Chat approval, many files', '?full&still&edits&far', (p) => task(p, 'Make a small clock')],
  ['Chat approval, odd command', '?full&still&odd', (p) => task(p, 'Try the migration')],
  ['Chat at its limit, saved resets', '?full&still&resets=2&atlimit', async (p) => { await there(p, '.nav.task'); await task(p, await p.run(() => window.atlimit.codex)); await there(p, '.halt-r .halt-a .b') }],
  ['Settings Usage, saved resets', '?full&still&resets=2&accounts', async (p) => { await settingsPage(p, 'Usage'); await there(p, '.rs-l') }],
  ['Use a saved reset', '?full&still&resets=2&hardly', async (p) => { await settingsPage(p, 'Usage'); await must(p, '.rs-l .b', 'Use a reset'); await there(p, '.rs-u') }],
  ['A reset without an answer', '?full&still&resets=2&end=unsure', async (p) => { await settingsPage(p, 'Usage'); await must(p, '.rs-l .b', 'Use a reset'); await there(p, '.rs-u'); await wait(700); await must(p, '.rs-d .b.pri'); await until(p, `/know/.test(document.querySelector('.rs-d h2')?.innerText)`, 'no answer') }],
  ['Chat question', '?full&still', (p) => task(p, 'Where do we round')],
  ['Chat Ask two', '?full&still', (p) => task(p, 'Show cancelled')],
  ['Chat choice', '?full&still', (p) => task(p, 'Keys for old')],
  ['Chat plan', '?full&still', (p) => task(p, 'Pause a subscription')],
  ['Chat form of a tool', '?full&still&form', (p) => task(p, 'Report the broken')],
  ['Chat error', '?full&still', (p) => task(p, 'Fix broken anchors')],
  ['Chat failed check', '?full&still&failnow', (p) => task(p, 'Fix double')],
  ['Chat restarted, never begun', '?full&still&restarted', (p) => task(p, 'Never begun')],
  ['Chat code', '?full&still&codes', (p) => task(p, 'Code in answers')],
  ['Chat subagents', '?full&still&subagents', async (p) => { await must(p, '.nav.task', ''); await wait(300); await p.run(() => [...document.querySelectorAll('.nav.task')].find((x) => /subagent|helper/i.test(x.innerHTML))?.click()); await wait(600) }],
  ['Chat recovery', '?full&still', async (p) => { await recovered(p); await p.open('?full&still&keep', true); await there(p, '[data-recovered-start]', 'recovery card') }],
  ['Chat menu', '?full&still', async (p) => { await task(p, 'Fix double'); await rclick(p, '.nav.task', 'Fix double') }],
  ['Chat, pictures and files', '?full&still&made', async (p) => { await task(p, 'Report about'); await there(p, '.made-in .made-b'); await there(p, '.say-p img') }],
  ['Chat, many files', '?full&still&made', async (p) => { await task(p, 'Pictures of every'); await there(p, '.made-m'); await must(p, '.made-m', 'Show') }],
  ['Picture, large', '?full&still&made', async (p) => { await task(p, 'Report about'); await there(p, '.say-p img'); await must(p, '.say-p'); await there(p, '.pic img') }],
  ['Picture menu', '?full&still&made', async (p) => { await task(p, 'Report about'); await there(p, '.say-p img'); await rclick(p, '.say-p') }],
  ['Message box, files by name only', '?full&still&made', async (p) => { await task(p, 'Report about'); await p.run(() => window.dropFiles(['C:\\Users\\sam\\Music\\Theme.mp3', 'C:\\Users\\sam\\logo.svg'])); await there(p, '.chip-l p') }],
  ['Message menu', '?full&still', async (p) => { await task(p, 'Fix double'); await click(p, 'button', 'Chat'); await wait(500); await rclick(p, '.row[data-i] .me, .row[data-i] [class*=me]') }],
  // Composer
  ['Composer + menu', '?full&still', async (p) => { await p.run(() => document.querySelector('.box textarea').focus()); await must(p, '[data-plus]'); await there(p, '[role=listbox]', 'prompt menu') }],
  ['Composer model menu', '?full&still', async (p) => { await must(p, '.box button[aria-label^="Model:"]'); await there(p, '.box [role=dialog], [role=dialog]', 'model menu') }],
  ['Composer setting menu', '?full&still', async (p) => { await must(p, '.box [data-shot=pick]'); await there(p, '.mode-r', 'the menu'); await must(p, '.mode-r'); await there(p, '.modes[role=dialog]', 'setting menu') }],
  ['Composer slash', '?full&still', async (p) => { await p.run(() => document.querySelector('.box textarea').focus()); await p.type('/'); await there(p, '[role=listbox]', 'slash menu') }],
  ['Composer in a chat with a queue', '?full&still', (p) => task(p, 'Upgrade to Vite')],
  // Sidebar
  ['Sidebar task menu', '?full&still', (p) => rclick(p, '.nav.task', 'Where do we round')],
  ['Sidebar project menu', '?full&still', (p) => rclick(p, '.side-p, .nav.cl-head', 'tidepool')],
  ['Sidebar More', '?full&still', async (p) => { await must(p, '.side-more'); await there(p, '[role=menu]') }],
  ['Search', '?full&still&autos', async (p) => { await p.key('k', { ctrl: true }); await there(p, '[role=dialog]'); await p.type('pay'); await wait(300) }],
  ['Search, nothing found', '?full&still', async (p) => { await p.key('k', { ctrl: true }); await there(p, '[role=dialog]'); await p.type('zzqqx'); await wait(300) }],
  ['Sidebar 5000 tasks', '?full&tasks&still', (p) => there(p, '.box textarea', 'the box')],
  ['Sidebar update ready', '?full&still&newversion', (p) => there(p, '.box textarea', 'the box')],
  // Review and Overview
  ['Review', '?full&still', async (p) => { await task(p, 'Fix double'); await p.run(() => [...document.querySelectorAll('[role=tab], .seg button, .b, button')].find((x) => /^(Review|Changes)/.test(x.innerText.trim()))?.click()); await there(p, '.review', 'review'); await wait(400) }],
  ['Overview', '?full&still', (p) => side(p, 'Overview', '.ov')],
  ['Overview, nothing yet', '?empty&still', (p) => side(p, 'Overview', '.ov')],
  // Plugins and Automations
  ['Plugins', '?full&still', (p) => side(p, 'Plugins', '.pl-screen .pl-open, .pl-screen .pl-none, .pl-screen .pl-empty, .pl-screen .pl-err')],
  ['Plugins detail', '?full&still', async (p) => { await side(p, 'Plugins', '.pl-screen .pl-open, .pl-screen .pl-none, .pl-screen .pl-empty, .pl-screen .pl-err'); await must(p, '[data-key="server:playwright"] .pl-open'); await there(p, '.pl-det') }],
  ['Plugins add', '?full&still', async (p) => { await side(p, 'Plugins', '.pl-screen .pl-open, .pl-screen .pl-none, .pl-screen .pl-empty, .pl-screen .pl-err'); await must(p, '.pl-addb'); await wait(400) }],
  ['Plugins none', '?full&still&noplugs', (p) => side(p, 'Plugins', '.pl-screen .pl-open, .pl-screen .pl-none, .pl-screen .pl-empty, .pl-screen .pl-err')],
  ['Plugins search none', '?full&still', async (p) => { await side(p, 'Plugins', '.pl-find input'); await p.run(() => document.querySelector('.pl-find input').focus()); await p.type('zzqqx'); await wait(300) }],
  ['Plugins trouble', '?full&still&plugbad', (p) => side(p, 'Plugins', '.pl-screen .pl-open, .pl-screen .pl-none, .pl-screen .pl-empty, .pl-screen .pl-err')],
  ['Automations', '?full&still&autos&hub', async (p) => { await must(p, '.side .nav', 'Automations'); await there(p, '.au, .au-empty', 'automations') }],
  ['Automation edit', '?full&still&autos', async (p) => { await must(p, '.side .nav', 'Automations'); await there(p, '[data-auto=au1] .au-name'); await must(p, '[data-auto=au1] .au-name'); await there(p, '.au-e') }],
  ['Automations none', '?full&still', async (p) => { await must(p, '.side .nav', 'Automations'); await there(p, '.au-empty', 'automations') }],
  ['Automation new', '?full&still', async (p) => { await must(p, '.side .nav', 'Automations'); await there(p, '.au-empty .b'); await must(p, '.au-empty .b'); await there(p, '.au-ask') }],
  // Toasts
  ['Toast undo', '?full&still', async (p) => { await rclick(p, '.nav.task', 'Faster photo'); await must(p, '[role=menu] .mi', 'Archive'); await there(p, '.toast, [role=status] .b, .toasts *', 'toast'); await wait(300) }],
  ['Toast refused', '?full&still&refuse', async (p) => { await task(p, 'Where do we round'); await p.run(() => document.querySelector('.box textarea')?.focus()); await p.type('Round down instead'); await p.key('Enter'); await wait(1200) }],
  // Settings, the agents list
  ['Plugins, an app with a key', '?full&still&connected&noprice', async (p) => { await appOf(p, 'openrouter') }],
  ['Plugins, a key', '?full&still', async (p) => { await must(p, '.side-plugins', ''); await there(p, '.sv'); await must(p, '.sv > .b', 'Add'); await there(p, '.cn-k input') }],
  ['Plugins, models of an app', '?full&still&connected', async (p) => { await appOf(p, 'openrouter'); await must(p, '.pl-det .drop > .b', '8 models'); await there(p, '.cn-pl .mi') }],
  ['Plugins, an app in trouble', '?full&still&connecttrouble', async (p) => { await must(p, '.side-plugins', ''); await there(p, '.sv') }],
  ['Settings agents, 35 presets', '?full&still', async (p) => { await settingsPage(p, 'Agents'); await until(p, () => [...document.querySelectorAll('.set-page button')].some((b) => b.offsetParent && b.innerText.trim().startsWith('Add an agent')), 'the Add an agent button'); await must(p, '.set-page button', 'Add an agent'); await there(p, '.agent-presets'); await wait(300) }],
  ['Settings agents, picked a preset', '?full&still', async (p) => { await settingsPage(p, 'Agents'); await until(p, () => [...document.querySelectorAll('.set-page button')].some((b) => b.offsetParent && b.innerText.trim().startsWith('Add an agent')), 'the Add an agent button'); await must(p, '.set-page button', 'Add an agent'); await there(p, '.agent-presets'); await must(p, '.agent-presets .b', 'Gemini'); await wait(300) }],
  ['Settings, model and effort of an agent', '?full&still', async (p) => { await settingsPage(p, 'Agents'); await must(p, '[aria-label^="Model for new tasks"]'); await there(p, '.start-m'); await wait(200) }],
  ...[['Agents', 'models', '?full&still&judged'], ['Agents', 'computers', '?full&still&computers'], ['General', 'old', '?full&still&old'], ['General', 'support', '?full&still']].map(([on, page, q]) => [`Settings, ${page} from ${on}`, q, async (p) => { await settingsPage(p, on); await there(p, `[data-into=${page}]`); await must(p, `[data-into=${page}]`); await there(p, '.set-up'); await wait(700) }]),
  ['Settings agents, trouble', '?full&still&noopencode&ownbad', (p) => settingsPage(p, 'Agents')],
  ['Settings usage graph, two accounts', '?full&still&use=58,20@3.9,off&burn', async (p) => { await settingsPage(p, 'Usage'); await there(p, '.burn-i svg', 'the usage graph') }],
  ['Settings usage graph, table', '?full&still&use=58,20@3.9,40&burn', async (p) => { await settingsPage(p, 'Usage'); await there(p, '.burn-i svg', 'the usage graph'); await must(p, '.burn [role=radio]', 'Table'); await there(p, '.burn-t') }],
  ['Settings with a project', '?full&still', async (p) => { await settingsPage(p); await p.run(() => [...document.querySelectorAll('.side-l .nav')].at(-1)?.click()); await wait(500) }],
  ['Settings search', '?full&still', async (p) => { await settingsPage(p); await p.run(() => document.querySelector('.set-find input')?.focus()); await p.type('glass'); await wait(400) }],
]

// Every Settings page, found from its own list.
const settingsPages = async (p) => { await settingsPage(p); return p.run(() => [...document.querySelectorAll('.side-l .nav')].map((x) => x.innerText.trim().split('\n')[0])) }

const found = {}, problem = (key, at, why) => (found[key] ??= new Map()).set(at, why)
const scan = async (p, where) => {
  if (!(await p.run('!!window.axe'))) await p.run(axe)
  const r = await p.run(`axe.run(document, { runOnly: { type: 'tag', values: ${J(tags)} }, resultTypes: ['violations'] }).then((r) => r.violations.map((v) => ({ id: v.id, help: v.help, nodes: v.nodes.map((n) => ({ t: n.target.join(' '), why: n.failureSummary.split('\\n').slice(1, 2).join(' ').slice(0, 160), html: n.html.slice(0, 200) })) })))`)
  // Edge (and so WebView2) puts a part that scrolls and holds nothing to focus in the Tab order by itself, so the keyboard
  // reaches it. axe doesn't know that yet: such a part only counts when the focus can't go there.
  for (const v of r.filter((v) => v.id === 'scrollable-region-focusable')) v.nodes = (await p.run(`${J(v.nodes)}.filter((n) => { const e = document.querySelector(n.t); if (!e) return true; e.focus(); const ok = document.activeElement === e; e.blur(); return !ok })`))
  for (const v of r) for (const n of v.nodes) problem(`${v.id}: ${v.help}`, n.t, `${where}: ${n.why} ${report ? n.html : ''}`)
}
// At 200% nothing may go sideways out of the window: the page or a part that scrolls on its own.
const sideways = (p) => p.run(() => [document.documentElement, document.body, ...document.querySelectorAll('main, .side, .side-l, .body, .set-page, .set-in, .start, .ov, .scroll, .au, .pl-screen, [role=dialog], [role=menu]')]
  .filter((x) => x.scrollWidth > x.clientWidth + 1 && (x === document.documentElement || x === document.body ? getComputedStyle(x).overflow !== 'hidden' : /auto|scroll/.test(getComputedStyle(x).overflowX)))
  .filter((x) => !x.closest('pre, .diff, .dl, .term, .xterm, code, .tablewrap, .codebox'))
  .map((x) => `${String(x.className).slice(0, 40) || x.tagName} ${x.scrollWidth}>${x.clientWidth}`))

// Keyboard alone, on every screen: each Tab stop has a name, a ring and can be seen; Tab never gets stuck outside a menu or a
// dialog, and goes round both the sidebar and the work; a menu or dialog keeps the focus until Esc, which gives it back.
const stopNow = () => {
  const e = document.activeElement, s = getComputedStyle(e), r = e.getBoundingClientRect()
  const name = (e.getAttribute('aria-label') || (e.getAttribute('aria-labelledby') ?? '').split(' ').map((id) => document.getElementById(id)?.innerText ?? '').join(' ') || e.innerText || e.value || e.title || e.placeholder || e.labels?.[0]?.innerText || e.closest('label')?.innerText || '').trim()
  const ring = (s.outlineStyle !== 'none' && parseFloat(s.outlineWidth) > 0 && s.outlineColor !== 'rgba(0, 0, 0, 0)') || s.boxShadow !== 'none'
    || e.matches('textarea, input:not([type=checkbox], [type=radio], [type=range]), [contenteditable], select')
    || ['::before', '::after'].some((x) => { const p = getComputedStyle(e, x); return p.outlineStyle !== 'none' || p.boxShadow !== 'none' })
    // Menu rows and list items show the focus with their own ground: lighter than a row of the same kind without it.
    || [...(e.parentElement?.children ?? [])].some((x) => x !== e && x.tagName === e.tagName && x.classList[0] === e.classList[0] && !x.matches(':hover') && getComputedStyle(x).backgroundColor !== s.backgroundColor)
  const layer = e.closest('[role=dialog], [role=menu], [role=listbox], [aria-modal=true], .menu')
  const id = e.dataset.key || e.id || `${e.tagName}.${String(e.className).slice(0, 30)}:${name.slice(0, 30)}`
  return { id, tag: e.tagName, name: name.slice(0, 60), ring, seen: r.width > 0 && r.height > 0 && r.bottom > 0 && r.top < innerHeight && r.right > 0 && r.left < innerWidth, body: e === document.body || e === document.documentElement, side: !!e.closest('.side'), layer: !!layer }
}
const keyWalk = async (p, where) => {
  // The work part can come a moment after the sidebar, on a busy computer.
  await until(p, () => [...document.querySelectorAll('button, textarea, input, a[href]')].some((x) => !x.closest('.side') && x.offsetParent), 'something to focus in the work').catch(() => {})
  const open = await p.run(() => !!document.querySelector('[role=dialog], [role=menu], [role=listbox]:not(.side-l *)') && !!document.activeElement?.closest('[role=dialog], [role=menu], [role=listbox], .pmt, .menu'))
  if (!open) await p.run(() => { document.activeElement?.blur(); getSelection()?.removeAllRanges() })
  const stops = []
  for (let i = 0; i < 70; i++) { await p.key('Tab'); stops.push(await p.run(stopNow)) }
  for (const s of stops) if (!s.body && (!s.name || !s.ring || !s.seen)) problem(`keys: Tab stop without ${!s.name ? 'a name' : !s.ring ? 'a ring' : 'being seen'}`, s.id, where)
  if (open) {
    if (stops.some((s) => !s.layer && !s.body)) problem('keys: Tab leaves an open menu or dialog', stops.find((s) => !s.layer && !s.body).id, where)
    await p.key('Escape'); await wait(250)
    if (await p.run(() => document.activeElement === document.body)) problem('keys: Esc closes but the focus is lost', where, where)
  } else {
    const ids = new Set(stops.filter((s) => !s.body).map((s) => s.id))
    if (ids.size < 4 || !stops.some((s) => s.side) || !stops.some((s) => !s.side && !s.body)) problem('keys: Tab is stuck or misses a part', `${ids.size} stops, sidebar ${stops.some((s) => s.side)}, work ${stops.some((s) => !s.side && !s.body)}`, where)
  }
}

await withEdge(async (p) => {
  const prepare = async (theme, zoom, q, keep = false) => {
    await p.open(q, keep)
    await until(p, () => document.querySelector('.side-b .nav') || document.querySelector('.start .box textarea, .hello-in'), 'the app')
  }
  // Text at 200% comes after the way there, as when someone makes the text larger on that screen.
  const grow = (zoom) => p.run(`document.documentElement.style.fontSize = ${zoom === 1 ? "''" : `'${6.25 * zoom}%'`}`)
  const check = async (where, zoom) => {
    await wait(300)
    await scan(p, where)
    if (zoom !== 1) for (const w of await sideways(p)) problem(`zoom: scrolls sideways at ${zoom * 100}%`, w, where)
    if (p.errors.length) throw new Error(`${where}: ${p.errors.join('\n')}`)
  }
  for (const mode of modes) {
    const theme = mode === 'keys' ? 'dark' : mode.replace(/\d+$/, ''), zoom = /200$/.test(mode) ? 2 : 1
    await p.size(1440, 900)
    await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'reduce' })
    for (const [name, q, to] of screens) {
      if (only && !only.test(name)) continue
      const t = Date.now()
      try { await prepare(theme, zoom, q); await to(p); await grow(zoom) } catch (e) { problem('test: could not reach the screen', name, `${mode}: ${e.message.split('\n')[0]}`); continue }
      if (mode === 'keys') await keyWalk(p, name); else await check(`${mode} ${name}`, zoom)
      if (process.env.SLOW) console.log(`${mode} ${name} ${Date.now() - t} ms`)
    }
    if (mode !== 'keys' && (!only || only.test('Settings pages'))) {
      await prepare(theme, zoom, '?full&still')
      try {
        const pages = await settingsPages(p)
        for (const page of pages) {
          if (zoom !== 1) { await grow(1); await wait(300) }
          // Some pages lead out of Settings; then the list opens again first.
          if (!(await click(p, '.side-l .nav', page))) { await settingsPage(p); if (!(await click(p, '.side-l .nav', page))) { problem('test: could not reach the screen', `Settings ${page}`, mode); continue } }
          await wait(500); await grow(zoom)
          await check(`${mode} Settings ${page}`, zoom)
        }
      } catch (e) { problem('test: could not reach the screen', 'Settings pages', `${mode}: ${e.message.split('\n')[0]}`) }
    }
  }
})
const total = Object.values(found).reduce((n, m) => n + m.size, 0)
for (const [k, m] of Object.entries(found)) { console.log(`${k} (${m.size})`); for (const [t, w] of m) console.log(`  ${t}\n    ${w}`) }
console.log(`${total} problems`)
if (!report) assert.equal(total, 0, 'axe found problems; run node test/a11y.mjs --report')
