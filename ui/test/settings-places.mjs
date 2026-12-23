// Where everything in Settings is: nine pages in the list, four that open from a line, and every older name still leads there.
// node test/settings-places.mjs, after npm run demo. With a folder behind it: pictures, dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const J = JSON.stringify, there = (s, what = s) => until(p, `!!document.querySelector(${J(s)})`, what), press = async (s) => { await there(s); await p.run((s) => document.querySelector(s).click(), s) }
  const head = (t) => until(p, `document.querySelector('.set-t h1')?.innerText === ${J(t)}`, t), side = async (t) => { const f = `[...document.querySelectorAll('.side-l .nav')].find((b) => b.querySelector('span')?.innerText === ${J(t)})`; await until(p, f, t); await p.run(`${f}.click()`) }
  const big = () => p.run(() => { const s = document.createElement('style'); s.textContent = ':root { font-size: 12.5% !important }'; document.head.append(s); dispatchEvent(new Event('resize')) })
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': scheme }); await wait(350); writeFileSync(join(shots, `${name}-${scheme}.png`), await p.shot()) } await p.media({ 'prefers-color-scheme': 'dark' }) }
  const open = async (q = '') => { await p.open(`?full&still${q}`); await until(p, `document.documentElement.dataset.parts !== undefined`, 'every screen'); await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await there('.set-page') }
  await p.size(1366, 820)

  await open()
  assert.deepEqual(await p.run(() => { const h = document.querySelector('.side-l .nav-h'); return [...document.querySelectorAll('.side-l .nav')].filter((b) => b.compareDocumentPosition(h) & 4).map((b) => b.innerText.trim()) }),
    ['General', 'Appearance', 'Shortcuts', 'Agents and models', 'Permissions', 'Rules', 'Usage', 'Storage and memory', 'Privacy'])
  console.log('ok nine pages')

  // From a line and back, also with only the keyboard.
  for (const [page, into, title, ready] of [['General', 'old', 'Bring chats over', '.set-in .block'], ['General', 'support', 'Help and support', '.support-page'], ['Agents and models', 'models', 'How each model did', '.mod-cmp'], ['Agents and models', 'computers', 'Other computers', '.set-in .block']]) {
    await side(page); await head(page); await there(`[data-into=${into}]`); await p.run((s) => document.querySelector(s).focus(), `[data-into=${into}]`); await p.key('Enter'); await head(title); await there(ready)
    assert.ok(await p.run(() => document.activeElement?.matches('.set-up')), `${title}: the way back has the focus`)
    assert.equal(await p.run(() => document.querySelector('.side-l .nav.on')?.innerText.trim()), page, 'the list still says where you are')
    await wait(300); await snap(into); await p.key('Enter'); await head(page)
    await until(p, `document.activeElement?.dataset.into === ${J(into)}`, `${title}: back on its line`)
  }
  console.log('ok four pages open from a line, and going back puts you on that line')

  // The search in Settings: the old name and the new one, each to the right place.
  const goes = [
    ['computers', 'Other computers where tasks can run', 'Other computers'], ['ssh', 'Other computers where tasks can run', 'Other computers'], ['subagent', 'Model and effort of new tasks', 'Agents and models'], ['models', 'How each model did in your projects', 'How each model did'],
    ['bring chats', 'Projects and chats of Claude Code and Codex', 'Bring chats over'], ['import', 'Projects and chats of Claude Code and Codex', 'Bring chats over'], ['support', 'Copy the versions', 'Help and support'], ['report a problem', 'Report a problem', 'Help and support'],
    ['resources', 'What each task takes of this computer', 'Storage and memory'], ['kept after a delete', 'Rescued files', 'Storage and memory'], ['rescued', 'Rescued files', 'Storage and memory'],
  ]
  for (const [word, line, title] of goes) {
    await p.run(() => { const e = document.querySelector('.side .set-find input'); e.focus(); e.select() }); await p.type(word)
    const f = `[...document.querySelectorAll('.set-page .ln.to')].find((b) => b.innerText.trim() === ${J(line)})`; await until(p, f, `“${word}” finds ${line}`)
    if (word === 'models') await snap('search'); await p.run(`${f}.click()`); await head(title)
  }
  for (const [word, line] of [['connections', 'Pictures with OpenAI'], ['mcp servers', 'Apps, skills and plugins of your agents']]) {
    if (!(await p.run(() => !!document.querySelector('.side .set-find input')))) { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await there('.side .set-find input') }
    await p.run(() => { const e = document.querySelector('.side .set-find input'); e.focus(); e.select() }); await p.type(word)
    const f = `[...document.querySelectorAll('.set-page .ln.to')].find((b) => b.innerText.trim() === ${J(line)})`; await until(p, f, `“${word}” finds ${line}`); await p.run(`${f}.click()`); await until(p, `!document.querySelector('.set-page') && document.querySelector('.pl-screen')`, 'Plugins'); assert.ok(await p.run(() => !!document.querySelector('aside[aria-label=Settings] .set-find input') && document.querySelector('.set-find input').value === ''), 'Settings stays, and the search is empty again')
  }
  console.log('ok the search finds every page by its old and its new name')

  // Ctrl K finds them too.
  for (const [word, title] of [['Other computers', 'Other computers'], ['Help and support', 'Help and support'], ['Kept after a delete', 'Storage and memory'], ['Bring chats over', 'Bring chats over']]) {
    await open(); await p.key('Escape'); await until(p, `!document.querySelector('.set-page')`, 'out of Settings'); await p.key('k', { ctrl: true }); await there('[role=dialog] input'); await p.type(word); await until(p, `/Settings|Bring/.test(document.querySelector('[role=dialog]').innerText)`, word); await wait(250); await p.key('Enter'); await head(title)
  }
  console.log('ok Ctrl K')

  // Model and effort on one button, and which agent is next.
  await open(); await side('Agents and models'); await there('[aria-label="Ready to work"] .block-n'); await wait(300); await snap('agents'); await press('[aria-label^="Model for new tasks"]'); await there('.start-m'); await snap('agents-menu')
  assert.match(await p.run(() => document.querySelector('.start-m').innerText), /Opus 5\.5[\s\S]*Low effort[\s\S]*High effort/); await p.key('Escape')
  await side('General'); await there('[data-into=support]'); await p.run(() => document.querySelector('.set-page').scrollTo(0, 1e6)); await wait(300); await snap('general-end')
  await side('Storage and memory'); await until(p, `document.querySelector('.helds li.held') && document.querySelector('.res-d .val')?.innerText !== '…' && document.querySelector('.res .tab-r')`, 'measured'); await snap('storage')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.set-in h2')].map((h) => h.innerText)), ['Rescued files', 'Space on the drive', 'Agents on this computer'])

  // Narrow, and with text at 200%: nothing is cut off or runs out of the page.
  for (const [w, large] of [[480, false], [480, true], [1366, true]]) for (const [page, into] of [['General'], ['General', 'old'], ['General', 'support'], ['Agents and models'], ['Agents and models', 'models'], ['Agents and models', 'computers'], ['Storage and memory']]) {
    await p.size(1366, 820); await open('&judged&computers&old'); await side(page); await head(page); if (into) { await press(`[data-into=${into}]`); await there('.set-up') }
    await p.size(w, 800); if (large) await big(); await wait(450)
    const out = await p.run(() => { const s = document.querySelector('.set-page'), edge = s.getBoundingClientRect().right; return [s.scrollWidth - s.clientWidth, [...s.querySelectorAll('button, b, h1, h2')].filter((e) => e.offsetParent && !e.closest('.hidden') && e.getBoundingClientRect().right > edge + 1).map((e) => e.innerText.slice(0, 40))] })
    assert.ok(out[0] <= 1 && !out[1].length, `${into ?? page} at ${w}${large ? ', text 200%' : ''}: ${J(out)}`); await snap(`${(into ?? page).split(' ')[0].toLowerCase()}-${w}${large ? '-large' : ''}`)
  }
  console.log('ok they fit at 480 wide and with text at 200%')
  assert.deepEqual(p.errors, [])
})
