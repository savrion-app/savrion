// A Claude Code or Codex from before the newest models lists only older ones. The menu says why, and updates it from there.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText.replace(/\s+/g, ' ').trim() ?? '', s)
  const shot = async (n) => { if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/${n}.png`, await p.shot()) }
  const menu = async (q) => { await p.open(q); await until(p, `document.querySelector('.start .box textarea')`, 'the box'); await wait(400); await p.run(() => document.querySelector('[aria-label^=Model]').click()); await until(p, `document.querySelector('.menu.pk')`, 'the menu'); await wait(300) }
  await p.size(1280, 800)

  await menu('?full&updates&oldmodels'); await shot('old-models')
  for (const [k, who, was, model, line] of [['claude', 'Claude Code', '2\\.1\\.206', 'Opus 5\\.6', 'claude update'], ['codex', 'Codex', '0\\.144\\.4', 'GPT-6\\.3 Astra', 'codex update']]) {
    const up = `.menu.pk [data-agent=${k}] .pk-new`
    assert.equal(await text(up), 'Get newer models'); assert.match(await p.run((s) => document.querySelector(s).title, up), new RegExp(`${who} of your terminal\\. That one is ${was}, from before ${model.replace('Astra', 'Astra')}\\.`))
    await p.run((s) => document.querySelector(s).click(), up); await until(p, `document.querySelector('.up-a:not(.leaving)')`, 'the question'); await wait(300); await shot('old-models-' + k)
    assert.match(await text('.up-a'), new RegExp(`Update ${who}\\?.*${line}`)); assert.ok(await p.run(() => !!document.querySelector('.menu.pk')), 'the menu stays under it')
    await p.run(() => document.querySelector('.up-a .b.pri').click()); await until(p, `!document.querySelector('${up}')`, 'the line goes with the new version', 8000)
    await until(p, `/${model}/.test(document.querySelector('.menu.pk [data-agent=${k}]')?.innerText)`, 'the new models are there'); await until(p, `!document.querySelector('.up-a')`, 'the question is gone')
    console.log(`ok   ${who}: an old list says why, and updates from the menu`)
  }

  await menu('?full'); assert.equal(await p.run(() => document.querySelectorAll('.pk-new').length), 0, 'a new one says nothing')
  console.log('ok   a new one says nothing'); assert.deepEqual(p.errors, [])
})
