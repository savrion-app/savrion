// Only the browser demo handles agent.add. No installed agent is launched.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const click = async (selector, label) => {
    const button = `[...document.querySelectorAll('${selector}')].find(b => b.innerText.trim().startsWith('${label}'))`
    await until(p, button, label)
    await p.run(`${button}.click()`)
  }
  const form = () => until(p, 'document.querySelector(".agent-add")', 'agent form')
  const values = () => p.run(() => [...document.querySelectorAll('.agent-add input[type=text]')].map(i => i.value))
  const calls = () => p.run(() => window.said.filter(r => r.cmd.startsWith('agent.')))
  await p.size(1440, 900)
  await p.open('?full&still')
  await until(p, 'window.savrionDemo && document.querySelector(".box textarea")', 'demo')
  await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
  await click('.side-l .nav', 'Agents')
  await click('.block .b', 'Add an agent')
  await form()
  await p.run(() => { window.said = []; window.heard = r => window.said.push(r) })
  // The details are one click away in the form.
  await p.run(() => document.querySelector('.agent-how summary').click())
  const help = await p.run(() => document.querySelector('.block[aria-label="More agents"]').innerText)
  assert.match(help, /Ollama/)
  assert.match(help, /LM Studio/)
  assert.match(help, /experimental/)
  assert.match(help, /Goose CLI/)
  assert.match(help, /without asking/)
  assert.match(help, /keys out of the command/)
  assert.deepEqual(await values(), ['', ''])
  for (const [name, command] of [
    ['Copilot CLI', 'copilot --acp --stdio'],
    ['Antigravity', 'agy acp'],
    ['Kiro CLI', 'kiro-cli acp'],
    ['Grok Build', 'grok agent stdio'],
    ['Gemini CLI', 'gemini --acp'],
  ]) {
    await click('.agent-add .b', name)
    assert.deepEqual(await values(), [name, command])
  }
  await click('.agent-add .b', 'Cancel')
  await until(p, '!document.querySelector(".agent-add")', 'cancel closes')
  assert.deepEqual(await calls(), [])
  await click('.block .b', 'Add an agent')
  await form()
  assert.deepEqual(await values(), ['', ''])
  await p.size(480, 400)
  await click('.agent-add .b', 'Gemini CLI')
  // After the window got small the layout can take a moment on a busy computer.
  await until(p, `(() => { const f = document.querySelector('.agent-add'); return f.scrollWidth <= f.clientWidth })()`, 'the form fits at 480')
  // The warning and Add it can be below the window while filling these fields.
  await p.run(() => document.querySelector('.agent-add input').focus())
  await p.key('Enter')
  await p.key('Tab')
  assert.ok(await p.run(() => document.activeElement.matches('.agent-add input.mono')))
  await p.key('Enter')
  assert.deepEqual(await calls(), [])
  await click('.agent-add .b', 'Add it')
  await until(p, `document.querySelector('[aria-label="Use Gemini CLI"]')`, 'added once')
  assert.deepEqual((await calls()).map(({ cmd, args }) => ({ cmd, args })), [{ cmd: 'agent.add', args: { name: 'Gemini CLI', command: 'gemini --acp' } }])
  // A correction must also wait for explicit activation, including from the keyboard.
  await click('.block .b', 'Add an agent')
  await form()
  await click('.agent-add .b', 'Kiro CLI')
  const command = async (text) => {
    await p.run(() => { const i = document.querySelector('.agent-add input.mono'); i.focus(); i.select() })
    await p.type(text)
  }
  await command('missing acp')
  await click('.agent-add .b', 'Add it')
  await until(p, 'document.querySelector(".agent-add [role=alert]")', 'missing program')
  await command('kiro-cli acp')
  await p.key('Enter')
  assert.equal((await calls()).length, 2)
  await p.key('Tab')
  assert.equal(await p.run(() => document.activeElement.innerText), 'Add it')
  await p.key('Enter')
  await until(p, `document.querySelector('[aria-label="Use Kiro CLI"]')`, 'added by keyboard')
  assert.deepEqual((await calls()).slice(1).map((r) => r.args.command), ['missing acp', 'kiro-cli acp'])
  assert.match(help, /startup checks/)
  assert.match(help, /new messages/)
  assert.match(help, /Stop/)
  // Simulate a reply that doesn't list the requested agent.
  await p.size(1440, 900)
  await click('.block .b', 'Add an agent')
  await form()
  await click('.agent-add .b', 'Grok Build')
  await p.run(() => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result.t === 'reply' && result.result.ok?.is === 'agents') {
        result.result.ok.agents = []
        window.structuredClone = copy
      }
      return result
    }
  })
  await click('.agent-add .b', 'Add it')
  await until(p, 'document.body.innerText.includes("couldn’t confirm")', 'unknown result explained')
  assert.doesNotMatch(await p.run(() => document.body.innerText), /Grok Build is ready/)
  assert.deepEqual(p.errors, [])
  console.log('ok   experimental agents wait for Add it')
})
