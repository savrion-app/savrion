// The first start: one line for the agent of the box, the rest behind Other agents, examples under the box, a first message
// that waits as a chat, offline, and what each agent needs. With the demo, headless: SAVRION_DEMO=<demo build> node test/firstrun.mjs
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const open = async (q) => { await p.open('?' + q); await until(p, `document.querySelector('.fr') && document.querySelector('.start .box textarea')`, 'the first start') }
  const asks = () => p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) }), asked = (cmd) => p.run((cmd) => window.asked.filter((r) => r.cmd === cmd).map((r) => r.args), cmd)
  const stand = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.dataset.stand ?? null, k)
  const tip = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.title ?? '', k), said = () => p.run(() => document.querySelector('.fr').getAttribute('aria-label'))
  const row = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.innerText ?? '', k)
  const press = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.trim().startsWith(t)); if (!b) throw new Error(`no ${t}`); b.click() }, s, t)
  const box = () => p.run(() => document.querySelector('.start .box textarea').value)
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1366, 820); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 700)}`) } }

  const line = () => p.run(() => document.querySelector('.fr:not([hidden]) .fr-a')?.innerText ?? '')
  const send = async (t) => { await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type(t); await p.key('Enter') }
  const others = async () => { await press('.fr-x .fr-o', 'Other agents'); await until(p, () => document.querySelector('.fr-d'), 'Other agents') }

  await test('both ready: nothing stands between you and the box, and the box is in the middle', async () => {
    await open('empty')
    assert.match(await said(), /2 agents are ready/)
    assert.equal(await p.run(() => document.querySelectorAll('.fr:not([hidden]) .fr-a, .fr-ex ~ .ways').length), 0, 'no setup line when the agent of the box is ready')
    assert.equal(await p.run(() => document.querySelectorAll('.start .first-r.warn').length), 0)
    assert.equal(await p.run(() => document.querySelectorAll('.fr-ex button').length), 3, 'three suggestions')
    const mid = await p.run(() => { const r = document.querySelector('.start .box').getBoundingClientRect(); return (r.top + r.bottom) / 2 / innerHeight })
    assert.ok(mid > 0.35 && mid < 0.72, `the box is near the middle, at ${mid.toFixed(2)}`)
  })

  // Someone with ChatGPT and no Claude: everything follows the agent that is ready, never Claude by default.
  const pickBtn = () => p.run(() => { const b = document.querySelector('.start .box [data-shot=pick]'); return { label: b.getAttribute('aria-label'), text: b.innerText.trim(), logo: b.querySelector('svg[role=img]')?.getAttribute('aria-label') ?? '' } })
  await test('only Codex: Codex leads the box, with the OpenAI mark and GPT models, and nothing asks for Claude', async () => {
    await open('empty&noclaude')
    const b = await pickBtn()
    assert.match(b.text, /GPT/, `the model button shows a GPT model: ${b.text}`); assert.equal(b.logo, 'Codex', 'the OpenAI mark of Codex leads the button')
    assert.equal(await line(), '', 'no line: the agent of the box is ready')
    assert.ok(!(await p.run(() => document.querySelector('.start').innerText.includes('Claude'))), 'nothing on the first start names Claude')
    assert.equal(await p.run(() => document.querySelectorAll('.fr-ex button').length), 3, 'the three suggestions')
    await asks(); await send('make me a page')
    await until(p, () => window.asked.some((r) => r.cmd === 'task.start'), 'the task starts')
    assert.equal((await asked('task.start'))[0].agent, 'codex', 'the first message goes to Codex')
  })
  await test('only Codex, signed out: the line is for Codex and signs in with ChatGPT', async () => {
    await open('empty&noclaude&codexout')
    assert.match(await line(), /Codex isn’t signed in yet/); assert.match(await line(), /ChatGPT/)
    assert.match((await pickBtn()).text, /GPT/)
  })
  await test('Claude signed out and Codex ready: Codex is chosen, no line', async () => {
    await open('empty&claudeout')
    assert.equal((await pickBtn()).logo, 'Codex'); assert.equal(await line(), '')
  })
  await test('only one other agent: Gemini CLI leads the box with its own mark', async () => {
    await open('empty&onlyother')
    const b = await pickBtn()
    assert.match(b.text, /Gemini 3 Pro/); assert.equal(b.logo, 'Gemini CLI'); assert.equal(await line(), '')
  })

  await test('an example fills the box, hides while you type, and comes back when it is empty', async () => {
    await open('empty')
    assert.equal(await p.run(() => document.querySelectorAll('.fr-ex button').length), 3)
    await p.run(() => document.querySelector('.fr-ex button').focus()); await p.key('Enter')
    assert.equal(await box(), 'Make a to-do list page for my browser')
    await until(p, () => !document.querySelector('.fr-ex'), 'the examples step aside')
    assert.equal(await p.run(() => document.activeElement.matches('.start .box textarea')), true, 'the box has the keyboard')
    await p.run(() => { const t = document.querySelector('.start .box textarea'); t.select() }); await p.key('Backspace')
    await until(p, () => document.querySelector('.fr-ex'), 'the examples are back')
  })

  await test('nothing installed: one line with one button, the rest behind Other agents', async () => {
    await open('empty&noagent')
    // Coming back from the installer looks again.
    await asks(); await p.run(() => window.dispatchEvent(new Event('focus'))); assert.equal((await asked('agents.check')).length, 1)
    assert.equal(await stand('claude'), 'install'); assert.match(await line(), /Claude Code isn’t installed yet/)
    assert.equal(await p.run(() => document.querySelectorAll('.fr:not([hidden]) .fr-a').length), 1, 'one line')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.fr .b.pri')].map((b) => b.innerText.trim())), ['Get Claude Code'], 'one main button')
    await press('.fr-a button', 'Get Claude Code')
    await others()
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.fr-d .fr-a')].map((r) => r.dataset.agent + ' ' + r.dataset.stand)), ['codex install', 'opencode install'], 'the agent of the box is in the line, not again here')
    assert.match(await p.run(() => document.querySelector('.fr-d .fr-a[data-agent=opencode]').innerText), /Optional/)
    await press('.fr-d .fr-a[data-agent=codex] button', 'Get Codex')
    assert.deepEqual(await p.run(() => window.opened), ['https://code.claude.com/docs/en/setup', 'https://learn.chatgpt.com/docs/codex/cli'])
    await p.key('Escape'); await until(p, () => !document.querySelector('.fr-d'), 'closed')
  })

  await test('sent before an agent is installed: the message stands as a chat, and Edit message brings it back', async () => {
    await open('empty&noagent'); await asks(); await send('keep this')
    await until(p, () => document.querySelector('.dock .fr-a'), 'the first message as a chat')
    assert.equal(await p.run(() => document.querySelector('.chat .r-me .bubble').innerText), 'keep this')
    assert.match(await p.run(() => document.querySelector('.dock .fr-a').innerText), /Your message goes once Claude Code is installed/)
    assert.equal(await p.run(() => document.activeElement.innerText), 'Get Claude Code', 'the button has the keyboard')
    assert.deepEqual(await asked('task.start'), [])
    await press('.fr-e button', 'Edit message'); await until(p, () => document.querySelector('.start:not([hidden]) .box textarea'), 'the box')
    assert.equal(await box(), 'keep this')
  })

  await test('signed out: sign in from the line, and it says it is ready', async () => {
    await open('empty&signedout')
    assert.equal(await stand('claude'), 'signin'); assert.match(await line(), /Claude Code isn’t signed in yet[\s\S]*Your browser opens/)
    await asks(); await press('.fr-a button', 'Sign in to Claude'); await until(p, has('Finish it in your browser'), 'waiting')
    await until(p, () => document.querySelector('.fr-a.now'), 'ready')
    assert.ok(!(await p.run(() => document.body.innerText.includes('You’re signed in to Claude'))), 'the line says it, no toast on top')
    assert.match(await line(), /Claude Code is ready/); assert.match(await said(), /Claude Code is ready/)
    assert.deepEqual(await asked('agent.signin'), [{ agent: 'claude', account: '' }])
  })

  await test('sent while signed out: the message goes by itself once you are signed in', async () => {
    await open('empty&signedout'); await asks(); await send('Make a to-do list page')
    await until(p, () => document.querySelector('.dock .fr-a'), 'the first message as a chat')
    assert.match(await p.run(() => document.querySelector('.dock .fr-a').innerText), /Your message goes once you’re signed in/)
    assert.deepEqual(await asked('task.start'), [])
    await p.key('Enter'); await until(p, has('Finish it in your browser'), 'Enter signs in')
    await until(p, () => window.asked.some((r) => r.cmd === 'task.start'), 'sent')
    assert.equal((await asked('task.start'))[0].text, 'Make a to-do list page')
    await until(p, () => [...document.querySelectorAll('.r-me')].some((b) => b.innerText.includes('Make a to-do list page')) && !document.querySelector('.dock .fr-a'), 'the chat goes on')
  })

  await test('a signed-out second account in the box gets its own line and sign-in, not "is ready"', async () => {
    await open('empty&accounts')
    await until(p, () => document.querySelector('[aria-label^=Model]'), 'the model menu'); await press('[aria-label^=Model]', '')
    await until(p, () => document.querySelector('[data-account=acc-client]'), 'the Client account'); await press('[data-account=acc-client]', ''); await p.key('Escape')
    await until(p, () => document.querySelector('.fr:not([hidden]) .fr-a[data-agent=codex]')?.dataset.stand === 'signin', 'the Client line')
    assert.match(await line(), /Codex, Client isn’t signed in yet/)
    await asks(); await send('for the client')
    await until(p, has('Your message goes once you’re signed in'), 'the line says why')
    assert.deepEqual(await asked('task.start'), [])
    await press('.dock .fr-a button', 'Sign in to Codex')
    await until(p, () => window.asked.some((r) => r.cmd === 'task.start'), 'sent once ready')
    assert.deepEqual(await asked('agent.signin'), [{ agent: 'codex', account: 'acc-client' }])
    assert.equal((await asked('task.start'))[0].account, 'acc-client')
  })

  await test('offline says what still works', async () => {
    await open('empty&stuck&offline')
    assert.match(await line(), /You’re offline[\s\S]*send it when you’re back/)
  })

  await test('an agent that fails its check can be checked again from Other agents', async () => {
    await open('empty&noagent&stuck'); await others()
    assert.equal(await p.run(() => document.querySelector('.fr-d .fr-a[data-agent=codex]').dataset.stand), 'silent')
    await asks(); await press('.fr-d .fr-a[data-agent=codex] button', 'Check again'); await wait(300)
    assert.equal((await asked('agents.check')).length, 1)
  })

  await test('what each needs: from Other agents, side by side, Escape closes it', async () => {
    await open('empty&noagent'); await others()
    await press('.fr-d .acts button', 'What each needs'); await until(p, () => document.querySelector('.cmp-d'), 'the window')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.cmp-r')].map((r) => r.getAttribute('aria-label'))), ['Install', 'Sign in with', 'Models', 'Paid through', 'Without internet'])
    assert.match(await p.run(() => document.querySelector('.cmp-d').innerText), /Your ChatGPT account[\s\S]*Models on this computer are free/)
    await p.key('Escape'); await until(p, () => !document.querySelector('.cmp-d'), 'closed')
    await p.size(480, 640); await others(); await press('.fr-d .acts button', 'What each needs'); await until(p, () => document.querySelector('.cmp-d'), 'narrow')
    assert.ok(await p.run(() => document.querySelector('.cmp-d').scrollWidth <= innerWidth), 'fits a narrow window')
  })

  await test('a very small window keeps the line, the box and its choice in view', async () => {
    await p.size(480, 400); await p.open('?empty&signedout'); await until(p, () => document.querySelector('.fr-a'), 'the line')
    assert.ok(await p.run(() => { const r = document.querySelector('.box .perm').getBoundingClientRect(), b = document.querySelector('.start .box').getBoundingClientRect(), a = document.querySelector('.fr-a .b.pri').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && b.bottom <= innerHeight && a.top >= 0 }), 'the button, the box and its permission are on screen')
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), 'nothing sideways')
  })

  await test('after the first task the start screen is as before', async () => {
    await p.open('?full&still'); await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'the box')
    // No agents section any more; the quiet suggestions stay on every New task, and keep their place from the first frame.
    assert.equal(await p.run(() => document.querySelectorAll('.fr').length), 0); assert.equal(await p.run(() => document.querySelectorAll('.fr-ex').length), 1)
  })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
