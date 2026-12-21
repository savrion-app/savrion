// Agents that Savrion knows and found on this computer: one click turns one on, with its own logo. Only the browser demo
// answers here, so nothing is installed or started.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  // The row shows the name; how it starts and how much it asks wait in the row's tooltip, so they count as its text.
  const more = () => p.run(() => [...document.querySelectorAll('.block[aria-label="More agents"] .agent')].map((r) => [r.innerText, ...[...r.querySelectorAll('[title]')].map((t) => t.title)].join('\n')).join('\n'))
  const calls = () => p.run(() => window.said.filter((r) => r.cmd.startsWith('agent.')).map(({ cmd, args }) => ({ cmd, args })))
  const open = async (q) => {
    await p.open(`?full&still&${q}`, true)
    await until(p, 'window.savrionDemo && document.querySelector(".box textarea")', 'demo')
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, `[...document.querySelectorAll('.side-l .nav')].some((b) => b.innerText.startsWith('Agents'))`, 'the pages')
    await p.run(() => [...document.querySelectorAll('.side-l .nav')].find((b) => b.innerText.startsWith('Agents')).click())
    await until(p, 'document.querySelector(".block[aria-label=\'More agents\']")', 'more agents')
    await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) })
  }
  await p.size(1440, 900)
  await open('x=1')
  // Copilot is one of the agents up front; the other three found ones wait behind one click.
  await until(p, 'document.querySelectorAll(".ag.found").length === 1 && document.querySelector(".agent-others")', 'one found up front')
  assert.match(await p.run(() => document.querySelector('.agent-others').innerText), /3 more found on this computer/)
  await p.run(() => document.querySelector('.agent-others').click())
  await until(p, 'document.querySelectorAll(".ag.found").length === 4', 'four found')
  // Real logos, loaded when first shown, in their own colours.
  await until(p, 'document.querySelector(".ag.found[data-known=copilot] svg[data-brand=copilot]")', 'the Copilot logo')
  assert.equal(await p.run(() => document.querySelector('.ag.found[data-known=qwen] svg').getAttribute('fill')), '#6950EF')
  const text = await more()
  assert.match(text, /Copilot CLI[\s\S]*Asks before each step\. copilot --acp --stdio/)
  assert.match(text, /Grok Build[\s\S]*It can do a step without asking first\. grok agent stdio/)
  // Aider has no ACP: Savrion runs it itself, and says that it acts without asking.
  assert.match(text, /Aider[\s\S]*Acts without asking\. aider/)
  assert.ok(await p.run(() => !!document.querySelector('.ag.found[data-known=aider]')))
  assert.deepEqual(await calls(), [], 'nothing starts by looking')

  await p.run(() => document.querySelector('[aria-label="Turn on Qwen Code"]').click())
  await until(p, 'document.querySelector(\'[aria-label="Use Qwen Code"]\')', 'turned on')
  assert.deepEqual(await calls(), [{ cmd: 'agent.add', args: { name: 'Qwen Code', command: 'qwen --acp' } }])
  await until(p, '!document.querySelector(".ag.found[data-known=qwen]")', 'no longer offered')
  assert.ok(await p.run(() => !!document.querySelector('.ag:not(.found) svg[data-brand=qwen]')), 'its logo stays')
  assert.match(await more(), /Qwen Code[\s\S]*It asks before each step/)
  console.log('ok   a found agent is turned on with one click and keeps its logo')

  // All that Savrion knows are presets too, each with its logo, its command and its instructions.
  await p.run(() => [...document.querySelectorAll('.block .b')].find((b) => b.innerText.startsWith('Add an agent')).click())
  await until(p, 'document.querySelectorAll(".agent-presets .b").length >= 35', 'all presets')
  await p.run(() => [...document.querySelectorAll('.agent-presets .b')].find((b) => b.innerText.startsWith('Goose')).click())
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.agent-add input[type=text]')].map((i) => i.value)), ['Goose', 'goose acp'])
  assert.ok(await p.run(() => !!document.querySelector('.agent-presets svg[data-brand=goose]')))
  assert.match(await p.run(() => document.querySelector('.agent-get').innerText), /Sign in with Goose[\s\S]*Its instructions/)
  await p.run(() => [...document.querySelectorAll('.agent-presets .b')].find((b) => b.innerText.startsWith('Aider')).click())
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('.agent-add input[type=text]')].map((i) => i.value)), ['Aider', 'aider'])
  assert.match(await p.run(() => document.querySelector('.agent-get').innerText), /on this computer[\s\S]*acts without asking/)
  for (const id of ['cortex', 'poolside', 'hermes']) assert.ok(await p.run((id) => !!document.querySelector(`.agent-presets svg[data-brand=${id}]`), id), id)
  assert.deepEqual((await calls()).length, 1, 'a preset only fills the fields')
  for (const w of [1000, 480]) { await p.size(w, 800); await wait(300); assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), `fits ${w}`) }
  console.log('ok   every known agent is a preset with its logo')

  await p.size(1440, 900)
  await open('nofound')
  await wait(400)
  assert.equal(await p.run(() => document.querySelectorAll('.ag.found').length), 0)
  assert.deepEqual(p.errors, [])
  console.log('ok   nothing found, nothing offered')
})
