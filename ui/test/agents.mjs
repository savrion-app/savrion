// OpenCode and agents that you add yourself: in Settings, and where you pick one. npm run demo first. With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s), more = () => text('.block[aria-label="More agents"]')
  const snap = async (name) => { if (!shots) return; for (const scheme of ['dark', 'light']) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(250); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const open = async (q) => { await p.open('?full', true); await p.run(() => localStorage.clear()); await p.open(`?full&still&${q}`, true); await until(p, `document.querySelector('.box textarea')`, 'the box') }
  const settings = async () => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await wait(300); await until(p, `[...document.querySelectorAll('.side-l .nav')].some((b) => b.innerText.startsWith('Agents'))`, 'the pages'); await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.startsWith('Agents')).click()); await until(p, `document.querySelector('.block[aria-label="More agents"]')`, 'the agents') }
  const press = (s) => p.run((s) => document.querySelector(s).click(), s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const named = (s, t) => p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t)
  const menu = async () => { await press('[aria-label^=Model]'); await until(p, `document.querySelector('.models')`, 'the menu') }
  await p.size(1440, 900)

  await open('x=1'); await menu(); assert.doesNotMatch(await text('.models'), /OpenCode/); await p.key('Escape')
  await settings(); assert.match(await more(), /OpenCode[\s\S]*Found on this computer/); await snap('agents')
  await press('[aria-label="Use OpenCode"]'); await sees(/Its models and keys stay in OpenCode/); await sees(/Set in OpenCode/)
  console.log('ok OpenCode is there, and off until you switch it on')

  await named('.block .b', 'Add an agent'); await until(p, `document.activeElement?.placeholder === 'Gemini'`, 'the name has the keys')
  await p.type('Gemini'); await p.run(() => document.querySelectorAll('.agent-add input')[1].focus()); await p.type('missing --acp'); await snap('add')
  await p.key('Tab'); assert.equal(await p.run(() => document.activeElement.innerText), 'Add it'); await p.key('Enter')
  await sees(/isn’t on this computer/)
  await p.run(() => { const i = document.querySelectorAll('.agent-add input')[1]; i.focus(); i.select() }); await p.type('gemini-dev --acp'); await named('.agent-add .b', 'Add it')
  await until(p, `!document.querySelector('.agent-add')`, 'the form closes'); assert.match(await more(), /Gemini[\s\S]*It can do a step without asking first/); await snap('added')
  console.log('ok your own agent: a wrong command says why, a right one is in the list')

  await p.key('Escape'); await until(p, `document.querySelector('.box textarea')`, 'the box'); await menu()
  assert.match(await text('.models'), /Set in Gemini[\s\S]*without asking first/); await snap('menu')
  await named('.model', 'Set in Gemini'); await wait(200); assert.match(await text('[aria-label^=Model]'), /Gemini/); await p.key('Escape')
  await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Fix it'); await p.key('Enter'); await sees(/Fix it/)
  await until(p, `document.querySelector('[aria-label="Chat with Gemini"]')`, 'it starts with that agent')
  console.log('ok where you pick it, one line says what can’t be kept safe, and a task starts with it')

  await open('ownagent'); await settings(); await press('[aria-label="More for Gemini"]'); await wait(100); await named('.menu .mi', 'Take it off'); await until(p, `!document.querySelector('[aria-label="Use Gemini"]')`, 'it is gone')
  await open('noopencode&ownbad'); await settings(); assert.match(await more(), /OpenCode\s*Not on this computer\s*Get it/); assert.match(await more(), /Doesn’t work yet[\s\S]*didn’t answer\. Start it once in a terminal: there it says why\.\s*Copy command\s*Check again/)
  // Get it is the same for each: one line under it, with what to do.
  for (const [n, re] of [['OpenCode', /npm i -g opencode-ai@latest[\s\S]*its instructions[\s\S]*Copy[\s\S]*Check again/], ['Gemini CLI', /npm i -g @google\/gemini-cli[\s\S]*Copy[\s\S]*Check again/], ['Cursor CLI', /Its page says how[\s\S]*Open its page[\s\S]*Check again/]]) { await press(`[aria-label="Get it: ${n}"]`); await until(p, `document.querySelector('.agent-more.get')`, n); assert.match(await text('.agent-more.get'), re); await press(`[aria-label="Get it: ${n}"]`); await until(p, `!document.querySelector('.agent-more.get')`, n + ' closed') }
  await press('[aria-label="Get it: OpenCode"]')
  await named('.agent-more.get .b', 'Check again'); await until(p, `/No change yet/.test(document.querySelector('.agent-more.get')?.innerText ?? '')`, 'what the check found'); await snap('trouble')
  for (const w of [1000, 480]) { await p.size(w, 800); await wait(300); assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth)); await snap(`trouble-${w}`) }
  console.log('ok one that isn’t there or doesn’t answer says how to go on')
  await p.size(1440, 900); await open('opencode&manymodels'); await menu(); await snap('many'); await p.run(() => document.querySelector('.model-f input').focus()); await p.type('model 299'); await until(p, `document.querySelectorAll('.model').length === 1`, 'one is left'); await p.key('Enter')
  await until(p, `document.querySelector('[aria-label^=Model]').innerText.includes('Model 299')`, 'it is chosen')
  console.log('ok among hundreds of models you search')
  assert.deepEqual(p.errors, [])
})
