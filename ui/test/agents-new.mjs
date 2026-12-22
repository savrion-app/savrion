// Claude Code and Codex keep themselves up to date: one quiet message, one switch, one calm line when it didn't work.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/${n}.png`, await p.shot()) }
  const page = async (name) => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await until(p, `[...document.querySelectorAll('.side-l .nav')].some((b) => b.innerText.startsWith('${name}'))`, 'the pages'); await p.run((name) => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.startsWith(name)).click(), name) }
  const row = '.agents-new', sw = `${row} [role=switch]`, box = `document.querySelector('.start .box textarea')`
  await p.size(1280, 800)

  await p.open('?full&agentnew'); await until(p, box, 'the box'); await until(p, `/Claude Code is 2\\.1\\.355 now/.test(document.body.innerText)`, 'the message'); await shot('agents-new-said')
  assert.equal(await p.run(() => document.querySelectorAll('[role=dialog]').length), 0, 'no popup')
  await p.open('?full&agentnew&keep', true); await until(p, `document.documentElement.dataset.parts === ''`, 'all is read'); await wait(500)
  assert.ok(!await p.run(() => /2\.1\.355 now/.test(document.body.innerText)), 'only once')
  console.log('ok   one quiet message, once')

  await p.open('?full&agentstays'); await until(p, box, 'the box'); await page('Agents'); await until(p, `document.querySelector('${sw}')`, 'the switch'); await wait(300); await shot('agents-new-stays')
  assert.equal(await p.run((s) => document.querySelector(s).getAttribute('aria-checked'), sw), 'true', 'on until you turn it off')
  assert.match(await p.run(() => document.querySelector('[data-trouble=claude]').innerText), /stays on 2\.1\.354\. There was no good connection/)
  await p.run((s) => document.querySelector(s).click(), sw); await until(p, `document.querySelector('${sw}').getAttribute('aria-checked') === 'false'`, 'off')
  assert.match(await p.run((s) => document.querySelector(s).innerText, row), /Now you update them yourself/); assert.ok(!await p.run(() => document.querySelector('[data-trouble]')), 'off says nothing more'); await shot('agents-new-off')
  console.log('ok   one switch, and one calm line'); assert.deepEqual(p.errors, [])
})
