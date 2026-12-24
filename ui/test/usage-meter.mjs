import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { withEdge, until, wait } from './edge.mjs'

// Usage meters: they read as how full, never as loading. The sidebar, Agents and the Usage page say the same thing.
await withEdge(async (p) => {
  const see = (q, what = q) => until(p, q, what)
  const hover = async (q) => {
    const at = await p.run((q) => { const r = document.querySelector(q).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, q)
    await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: at[0], y: at[1] }); await wait(250)
  }
  const away = () => p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x: 2, y: 2 })
  const still = () => p.run(() => [...document.querySelectorAll('.meter, .meter *, .gauge, .gauge *')].flatMap((e) => [...e.getAnimations()].filter((a) => a.playState === 'running' && a.effect?.getTiming().iterations === Infinity).map(() => e.className)))
  const settings = async (page) => {
    if (!(await p.run(() => !!document.querySelector('aside[aria-label="Settings"], .set-in')))) await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await see(`[...document.querySelectorAll('.side-l .nav')].some((e) => e.innerText.trim() === ${JSON.stringify(page)})`, `${page} in the settings list`)
    await p.run((t) => [...document.querySelectorAll('.side-l .nav')].find((e) => e.innerText.trim() === t).click(), page)
  }
  await p.size(1366, 820)
  // Every place reads one shared minute (usage.ts), but the test reads them one after another, and the forecast moves on with
  // the clock: a minute that turns between two reads would change "out around". A stopped clock compares them to the minute.
  const frozen = Date.now()
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{
    const T = ${frozen}, Real = Date
    globalThis.Date = class extends Real { constructor(...a) { super(...(a.length ? a : [T])) } static now() { return T } }
  }` })

  // A time on another day has its date in front ("21 Dec, 00:11"), as near midnight. The computer says how a time is written:
  // Americans read "12:24 AM" and "Dec 21". Both are tried here, whatever this computer is set to.
  const at = '((?:(?:\\d{1,2} \\w{3,4}|\\w{3} \\d{1,2}), )?\\d{1,2}:\\d\\d(?:\\s[AP]M)?)'
  for (const locale of ['en-GB', 'en-US']) for (const [query, codexShort, codexHead] of [
    // The speed is known: Codex runs out before its reset. Everyone says when.
    ['?full&still&forecast', new RegExp(`^out around ${at}$`), (t) => new RegExp(`^91% used, out around ${t}, .+ before the reset$`)],
    // Not known yet: how much, and when it starts again. Nobody says it lasts, or that it's used up.
    ['?full&still', new RegExp(`^91%, resets ${at}$`), (t) => new RegExp(`^91% used, starts again at ${t}$`)],
  ]) {
    await p.locale(locale)
    await p.open(query)
    await see('document.querySelectorAll(".nav.use .gauge").length === 2', 'two plans in the sidebar')
    const side = await p.run(() => Object.fromEntries([...document.querySelectorAll('.nav.use')].map((b) => [b.querySelector(':scope > span').innerText, b.querySelector('.use-w')?.innerText ?? ''])))
    assert.equal(/[AP]M/.test(side.Codex), locale === 'en-US', `${locale}: ${side.Codex}`)
    assert.equal(side.Claude, '', 'a plan with room is quiet')
    const time = side.Codex.match(codexShort)?.[1]
    assert.ok(time, `${query}, ${locale}: sidebar said "${side.Codex}"`)
    // The sidebar has the plan gauge of claude/status: still, an arc on a soft track, and the row marked when it is tight.
    assert.deepEqual(await still(), [], 'nothing turns')
    assert.ok(await p.run(() => [...document.querySelectorAll('.nav.use .gauge')].every((i) => i.querySelector('.g-track') && i.querySelector('.g-arc'))), 'an arc on a track')
    assert.equal(await p.run(() => document.querySelector('.nav.use[aria-label^="Codex"]').className.includes('tight')), true, 'a nearly full plan is marked')
    // Hover: the number and the time.
    await hover('.nav.use[aria-label^="Codex"]')
    assert.match(await p.run(() => { const e = document.querySelector('.nav.use[aria-label^="Codex"] .use-peek'); return getComputedStyle(e).display === 'none' ? '' : e.innerText }), /^91% · resets in /)
    assert.match(await p.run(() => document.querySelector('.nav.use[aria-label^="Codex"]').title), new RegExp(`91% used, starts again at`))
    await away()
    // The Usage page says the same.
    await settings('Usage')
    await see('document.querySelectorAll(".use-p .plan:not(.plan-columns)").length === 2', 'plans on Usage')
    const head = await p.run(() => [...document.querySelectorAll('.use-p .plan')].find((x) => x.innerText.includes('Codex')).querySelector('.plan-m > div > b').innerText)
    assert.match(head, codexHead(time))
    // One static bar instead of a ring: it is as full as the number says.
    assert.match(await p.run(() => [...document.querySelectorAll('.use-p .plan')].find((x) => x.innerText.includes('Codex')).querySelector('.plan-bar > i').style.width), /^91%$/)
    // And so does Agents.
    await settings('Agents and models')
    await see('document.querySelector(".ag .use")?.innerText.includes("%")', 'agents usage')
    const agent = await p.run(() => [...document.querySelectorAll('.ag')].find((x) => x.innerText.includes('Codex')).querySelector('.use').innerText)
    assert.ok(agent.includes(time) && agent.startsWith('91% used'), agent)
    assert.deepEqual(await still(), [])
    await p.key('Escape')
  }

  // A failed task: its memory meter is a meter, not something that loads.
  await p.open('?full&still')
  await see('document.querySelector(".side .nav")')
  await p.run(() => [...document.querySelectorAll('.side .nav')].find((b) => b.innerText.includes('Fix broken anchors')).click())
  // Its memory has room, so no ring next to Send: nothing there that could look like loading.
  await see('document.querySelector(".box .mem, .mem")', 'the memory ring'); await wait(300)
  assert.equal(await p.run(() => document.querySelector('.mem')?.innerText), '', 'the memory ring has no number while there is room')
  assert.deepEqual(await still(), [])
  if (process.env.SHOT) writeFileSync(process.env.SHOT + '-failed.png', await p.shot())
  assert.deepEqual(p.errors, [])
  console.log('ok usage meters: still, filled, the same words in the sidebar, Agents and Usage')
})
