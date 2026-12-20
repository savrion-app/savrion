// Added agents can act without asking. These are demo controls only, no live provider or GitHub.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const text = (selector) => p.run((s) => document.querySelector(s)?.innerText ?? '', selector)
  const click = async (selector, label = '') => {
    const b = `[...document.querySelectorAll('${selector}')].find(b => b.checkVisibility() && b.innerText.trim().startsWith('${label}'))`
    await until(p, b, label || selector)
    await p.run(`${b}.click()`)
  }
  const dismiss = async (s) => {
    await p.key('Escape')
    await until(p, `!document.querySelector('${s}')`, 'closed ' + s)
  }
  const model = async (label) => {
    await click('.au-s [aria-label^="Model:"]')
    await click('.model', label)
    await until(p, `document.querySelector('.au-s [aria-label^="Model:"]').innerText.includes('${label.replace('Set in ', '')}')`, label)
    if (await p.run('!!document.querySelector(".models")')) await dismiss('.models')
  }
  const mode = async () => {
    await click('.au-l [aria-label^="Setting:"]')
    await until(p, 'document.querySelector(".modes .mode")', 'permission choices')
    return text('.modes')
  }
  await p.size(1440, 900)
  await p.open('?full&autos&hub&still&ownagent&opencode&knownagent')
  await until(p, 'window.savrionDemo && document.documentElement.dataset.parts !== undefined', 'demo')
  await click('.side > .nav', 'Automations')
  await click('[data-auto=au6] .au-name')
  assert.match(await mode(), /Asks before every edit and command/)
  await dismiss('.modes')
  await model('Set in Gemini')
  const menu = await mode()
  assert.doesNotMatch(menu, /Asks before every edit|Only reads|Asks before something risky/)
  assert.match(menu, /without asking/)
  await click('.mode', 'Ask me')
  await until(p, '!document.querySelector(".modes")', 'Ask me')
  assert.match(await text('.au-w > .au-risk'), /without asking/)
  await click('.au-s [aria-label^="When it starts:"]')
  await click('.au-pop [role=radio]', 'Everybody')
  for (const selector of ['.au-pop .au-risk', '.au-w > .au-risk']) {
    const risk = await text(selector)
    assert.match(risk, /everyone on the internet/)
    assert.match(risk, /without asking/)
    assert.doesNotMatch(risk, /still asks/)
  }
  await dismiss('.au-pop')
  await click('.au-s [aria-label^="When it starts:"]')
  await click('.au-pop [role=radio]', 'At a time')
  await dismiss('.au-pop')
  assert.match(await text('.au-w > .au-risk'), /without asking/)
  await model('Set in OpenCode')
  assert.equal(await text('.au-w > .au-risk'), '')
  assert.match(await mode(), /Asks before every edit and command/)
  await dismiss('.modes')
  // An agent that Savrion knows to ask first gets the same questions as OpenCode, with its own logo.
  await model('Qwen3 Coder')
  assert.equal(await text('.au-w > .au-risk'), '')
  const asks = await mode()
  assert.match(asks, /Asks before every edit and command/)
  assert.match(asks, /Asks before something risky/)
  assert.match(asks, /Only reads/)
  await dismiss('.modes')
  await until(p, 'document.querySelector(".au-s [aria-label^=\'Model:\'] svg[data-brand=qwen]")', 'the Qwen logo')
  assert.deepEqual(p.errors, [])
  console.log('ok   approval warnings follow the selected agent and automation trigger')
})
