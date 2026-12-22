// A Claude Code from before the newest models lists only older ones. The menu says why, and updates it from there.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText.replace(/\s+/g, ' ').trim() ?? '', s)
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/${n}.png`, await p.shot()) }
  const menu = async (q) => { await p.open(q); await until(p, `document.querySelector('.start .box textarea')`, 'the box'); await wait(400); await p.run(() => document.querySelector('[aria-label^=Model]').click()); await until(p, `document.querySelector('.menu.pk')`, 'the menu'); await wait(300) }
  await p.size(1280, 800)

  await menu('?full&updates&oldmodels'); await shot('old-models')
  assert.match(await text('.pk-up'), /Claude Code of your terminal, which is 2\.1\.206\. Update it for newer models, such as Opus 5\.6\. Update/)
  await p.run(() => document.querySelector('.pk-up .b').click()); await until(p, `document.querySelector('.up-a')`, 'the question'); await wait(300); await shot('old-models-ask')
  assert.match(await text('.up-a'), /Update Claude Code\?.*claude update/); assert.ok(await p.run(() => !!document.querySelector('.menu.pk')), 'the menu stays under it')
  await p.run(() => document.querySelector('.up-a .b.pri').click()); await until(p, `!document.querySelector('.pk-up')`, 'the line goes with the new version', 8000)
  await until(p, `/Opus 5\\.6/.test(document.querySelector('.menu.pk [data-agent=claude]')?.innerText)`, 'the new models are there')
  console.log('ok   an old list says why, and updates from the menu')

  await menu('?full'); assert.equal(await p.run(() => document.querySelectorAll('.pk-up').length), 0, 'a new one says nothing')
  console.log('ok   a new one says nothing'); assert.deepEqual(p.errors, [])
})
