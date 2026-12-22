import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

// Nothing shows that doesn't apply to you: for each thing, once where it has to stay away and once where it has to be there.
// node test/sense.mjs, after npm run demo. With a word only the parts with that word in their name.
const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  await p.size(1280, 800)
  const box = async (q) => { await p.open(`?${q}&still`); await until(p, 'document.documentElement.dataset.parts !== undefined', 'every screen read', 15000) }
  const by = async (s, t) => { const b = `[...document.querySelectorAll(${str(s)})].find((x) => x.innerText.trim().startsWith(${str(t)}))`; await until(p, b, `${s} "${t}"`); await p.run(`${b}.click()`) }
  const text = (s) => p.run((s) => [...document.querySelectorAll(s)].map((x) => x.innerText).join('\n'), s), there = (s) => until(p, `document.querySelector(${str(s)})`, s), has = (s) => p.run((s) => !!document.querySelector(s), s)
  /// What is read after the page itself is drawn comes a moment later, and a busy computer makes that moment long.
  const says = (s, re) => until(p, `${re}.test([...document.querySelectorAll(${str(s)})].map((x) => x.innerText).join('\\n'))`, `${s} says ${re}`)
  const top = (t) => by('.side > .nav', t), view = async (t) => { await top('Overview'); await by('.views button', t) }
  const settings = async (t) => { await by('.side-b .nav', 'Settings'); await by('.side-l .nav', t); await until(p, `document.querySelector('.set-page h1')?.innerText.trim() === ${str(t)}`, t); await there('.set-page .set-in'); await wait(400) }
  const part = async (name, f) => { if (only && !name.includes(only)) return; await f(); console.log('ok ', name) }

  await part('overview, first start: one agent is enough', async () => {
    await box('empty&noagent'); await top('Overview'); await there('.ov-set'); let s = await text('.ov-one')
    assert.match(s, /One of these is enough/); assert.match(s, /Get Claude Code/); assert.match(s, /Get Codex CLI/); assert.match(s, /Check again/); assert.doesNotMatch(s, /\d of \d/)
    await box('empty&codexout'); await top('Overview'); await there('.ov-set'); s = await text('.ov-one'); assert.match(s, /Claude Code/); assert.doesNotMatch(s, /Codex|enough/, 'Codex is no step when Claude is ready')
  })
  await part('pull requests: search comes with the first one', async () => {
    await box('empty'); await view('Pull requests'); await until(p, `/No open pull requests/.test(document.querySelector('.ov')?.innerText)`, 'nothing open'); assert.ok(!(await has('.gh-find')))
    await box('full'); await view('Pull requests'); await there('.title .gh-find')
  })
  await part('issues: nothing open is one calm page', async () => {
    await box('empty'); await view('Issues'); await until(p, `/No open issues/.test(document.querySelector('main')?.innerText)`, 'nothing open'); assert.ok(!(await has('.iss'))); assert.doesNotMatch(await text('main'), /Newest first|New issue/, 'no project to write one in')
    await box('full'); await view('Issues'); await there('.iss .gh-find'); await says('.iss', /Newest first/)
  })
  await part('models: only agents that are here, once one is ready', async () => {
    await box('full&justclaude'); await settings('Models'); await there('.mod-a'); assert.deepEqual(await p.run(() => [...document.querySelectorAll('.mod-a')].map((x) => x.getAttribute('aria-label'))), ['Claude Code'])
    await box('full&codexout'); await settings('Models'); await says('.mod-agents', /Codex[\s\S]*Signed out/)
    await box('empty&noagent'); await settings('Models'); await says('.mod-agents', /Install Codex/)
  })
  await part('general: copies only when there are any', async () => {
    await box('empty'); await settings('General'); await says('.set-general', /Open files in/); assert.doesNotMatch(await text('.set-general'), /Copies of the code/)
    await box('full'); await settings('General'); await says('.set-general', /Copies of the code\s+\d+ cop/)
  })
  await part('project: about copies only when tasks work in one', async () => {
    await box('full&justone&infolder'); await settings('tidepool'); await there('.pro-page [role=radio]'); assert.doesNotMatch(await text('.pro-page'), /Copies go to|Getting copies ready/)
    await by('.pro-page [role=radio]', 'In a copy'); await until(p, `/Copies go to[\\s\\S]*Getting copies ready/.test(document.querySelector('.pro-page').innerText)`, 'both lines')
  })
  await part('review: a pull request only for a project on GitHub', async () => {
    for (const [q, on] of [['full', true], ['full&ghnone', false]]) {
      await box(q); await view('Pull requests'); if (on) await there('.title .gh-find'); else await says('.ov', /None of your projects is on GitHub/); await top('New task'); await by('.nav.task', 'Fix double'); await there('.review footer, .review .bar'); await wait(300)
      assert.equal(await p.run(() => [...document.querySelectorAll('.review .b')].some((b) => /^Pull request/.test(b.innerText.trim()))), on, q)
    }
  })
  await part('overview, limit: a plan that runs out only when your work leans on it', async () => {
    await box('full&justone'); await top('Overview'); await there('.ov-need'); await says('.side-b', /Codex\s*91%/); assert.doesNotMatch(await text('.ov'), /Codex is almost used up/, 'only the sidebar says it')
    await box('full'); await top('Overview'); await until(p, `/Codex is almost used up/.test(document.querySelector('.ov')?.innerText)`, 'a task uses Codex')
  })
  await part('more: Later only when something is put away', async () => {
    await box('full&justone'); await top('More'); await there('.menu .mi'); assert.doesNotMatch(await text('.menu'), /Later/)
    await box('full&later'); await top('More'); await says('.menu', /Later/)
  })
  await part('usage: grouping and days come with the first use', async () => {
    // While it's still adding up, the choices keep their place.
    await box('empty'); await settings('Usage'); await says('[aria-label="What used it"]', /Nothing yet/); assert.ok(!(await has('[aria-label="Grouped by"]')))
    await box('full'); await settings('Usage'); await there('[aria-label="Grouped by"]')
  })
  assert.deepEqual(p.errors, [])
})
