// Adding a skill or a plugin: one of ours with one click, one of somebody else after a clear question, several at one address, one
// that is refused, one that changed, and taking them out again. All of it is made up. npm run demo first. With a folder behind it:
// pictures in dark and light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), row = (k) => `.pl-screen [data-key="${k}"]`, card = (id) => `[data-offer="${id}"]`
  const press = async (s) => { await until(p, `document.querySelector('${s}')`, s); await p.run((s) => { const b = document.querySelector(s); if (!b) throw Error(`no ${s}`); b.click() }, s) }
  const named = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)); if (!b) throw Error(`no ${t}`); b.click() }, s, t)
  const says = (s, re) => until(p, `(${re}).test(document.querySelector('${s}')?.innerText ?? '')`, `${s} says ${re}`)
  const there = (s) => until(p, `document.querySelector('${s}')`, s), gone = (s) => until(p, `!document.querySelector('${s}')`, `no ${s}`)
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(250); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const open = async (q) => { await p.open(`?full&still&${q}`); await there('.side-plugins'); await press('.side-plugins'); await there('.pl-disc [data-offer] .b') }
  const link = async (t) => { await press('.pl-addb'); await there('#pl-text'); await p.run(() => document.querySelector('#pl-text').focus()); await p.type(t); await named('.pl-add .b', 'Look at it') }
  await p.size(1440, 900)

  await open('x=1'); await p.run(() => document.querySelector('.pl-disc').scrollIntoView()); await snap('find-more')
  // Ours are there at once, the others come from a file.
  await until(p, `document.querySelector('.pl-offers').children.length === 8`, 'eight are recommended')
  await press(`${card('savrion/explain-project')} .b`); await says(card('savrion/explain-project'), /Added/); await there(row('skill:explain-project'))
  assert.equal(await p.run(() => !!document.querySelector('.pl-add')), false, 'one of ours needs no question')
  await press(`${row('skill:explain-project')} .pl-open`); await says('.pl-det', /by Savrion[\s\S]*Apache-2\.0[\s\S]*Remove/); await snap('ours')
  await named('.pl-end .b', 'Remove'); await gone(row('skill:explain-project')); await named('.toast button', 'Undo'); await there(row('skill:explain-project'))
  console.log('ok one of ours is added with one click, taken out and brought back')

  await open('x=1'); await press(`${card('anthropic/docx')} .b`); await says('.pl-add', /Made by Anthropic[\s\S]*2 files that an agent can run[\s\S]*Its page, version [0-9a-f]{7}/); await snap('official')
  await named('.pl-add button', 'Read what it tells agents'); await there('.pl-add pre'); await named('.pl-add .acts .b', 'Add'); await gone('.pl-add'); await says(card('anthropic/docx'), /Added/)
  await p.run(() => document.querySelector('.pl-find input').focus()); await p.type('expo'); await says('.pl-disc', /You can add/)
  await p.key('Escape'); await named('[role=tab]', 'Plugins'); await says('.pl-disc', /Most used/); await press('.pl-disc [data-offer] .b'); await says('.pl-add', /claude plugin install/); await snap('plugin'); await p.key('Escape'); await gone('.pl-add')
  console.log('ok an official one says who made it and what it can run, and a plugin shows the commands')

  await open('x=1'); await link('https://github.com/some-studio/many'); await says('.pl-add', /Which one do you want\?[\s\S]*pitch/); await snap('several')
  await named('.addsk-c button', 'pitch'); await says('.pl-add', /Add pitch\?[\s\S]*From some-studio, and not checked by Savrion/); await named('.pl-add .b', 'Back'); await says('.pl-add', /Which one/); await p.key('Escape'); await gone('.pl-add')
  await link('some-studio/risky'); await says('.pl-add', /no licence[\s\S]*Somebody Else made it[\s\S]*without asking[\s\S]*git status[\s\S]*every command runs without asking you[\s\S]*not its apps and its hooks/); await snap('risky')
  await p.run(() => document.querySelectorAll('.addsk-s input')[0].click()); await named('.pl-add .acts .b', 'Add'); await there(row('skill:rollback')); assert.equal(await p.run((s) => !!document.querySelector(s), row('skill:deploy')), false, 'only what you chose')
  await link('some-studio/stranger'); await says('.pl-add', /isn’t in the main version of this project\. Someone else may have made it\./); assert.doesNotMatch(await text('.pl-add'), /From some-studio/); assert.equal((await text('.pl-add')).split('Someone else may').length, 2, 'said once'); await snap('stranger'); await p.key('Escape'); await gone('.pl-add')
  await link('some-studio/refused'); await says('.pl-add', /hooks[\s\S]*doesn’t add those/); assert.equal(await p.run(() => [...document.querySelectorAll('.pl-add .acts .b')].length), 1, 'only Close'); await snap('refused'); await p.key('Escape')
  await press('.pl-addb'); await named('.pl-add .b', 'A skill in a folder'); await says('.pl-add', /From a folder on this computer/)
  console.log('ok several to choose from, what is risky is said, some are refused, and one in a folder')

  await open('skillchanged'); await says('.pl-ask', /weekly-report changed after you added it/); await named('.pl-ask .b', 'Look at it'); await says('.pl-add', /changed\. Use it like this\?[\s\S]*curl/); await snap('changed'); await named('.pl-add .b', 'Not now'); await gone('.pl-add')
  await open('skillold'); await says(card('anthropic/frontend-design'), /Official/); await press(`${card('anthropic/frontend-design')} .b`); await says('.pl-add', /Add Frontend design\?/)
  await open('skillhas'); await press(`${card('anthropic/docx')} .b`); await says('.pl-add', /Claude Code already has another skill/)
  await open('skillbad'); await press(`${card('anthropic/docx')} .b`); await says('.pl-add', /couldn’t be read[\s\S]*Try again/)
  await open('noplugs'); await says('.pl-in', /Give your agents more[\s\S]*Recommended/); await snap('nothing-yet')
  console.log('ok a changed one waits, a newer one, a name that is taken, offline, and nothing there yet')

  for (const w of [900, 480]) {
    await p.size(1440, 900); await open('x=1'); await p.size(w, 800); await wait(300)
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.pl-screen')].every((e) => e.scrollWidth <= e.clientWidth)), `nothing sideways at ${w}`)
    await p.run(() => document.querySelector('.pl-disc').scrollIntoView()); await snap(`find-more-${w}`)
    await press(`${card('anthropic/docx')} .b`); await says('.pl-add', /Made by Anthropic/); assert.ok(await p.run(() => { const d = document.querySelector('.pl-add').getBoundingClientRect(); return d.left >= 0 && d.right <= innerWidth && d.bottom <= innerHeight }), `the window fits at ${w}`); await snap(`official-${w}`)
  }
  assert.deepEqual(p.errors, [])
  console.log('ok narrow windows')
})
