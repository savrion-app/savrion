// The first start: every agent with where it stands and its one action, examples under the box, offline, and what each
// agent needs. With the demo, headless: SAVRION_DEMO=<demo build> node test/firstrun.mjs
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const open = async (q) => { await p.open('?' + q); await until(p, `document.querySelector('.fr-a') && document.querySelector('.start .box textarea')`, 'the first start') }
  const asks = () => p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) }), asked = (cmd) => p.run((cmd) => window.asked.filter((r) => r.cmd === cmd).map((r) => r.args), cmd)
  const stand = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.dataset.stand ?? null, k)
  const tip = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.title ?? '', k), said = () => p.run(() => document.querySelector('.fr').getAttribute('aria-label'))
  const row = (k) => p.run((k) => document.querySelector(`.fr-a[data-agent="${k}"]`)?.innerText ?? '', k)
  const press = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.trim().startsWith(t)); if (!b) throw new Error(`no ${t}`); b.click() }, s, t)
  const box = () => p.run(() => document.querySelector('.start .box textarea').value)
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1366, 820); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 700)}`) } }

  await test('both ready: each agent says what it has and who pays, and the box is in the middle', async () => {
    await open('empty')
    assert.deepEqual([await stand('claude'), await stand('codex'), await stand('opencode')], ['ready', 'ready', 'off'])
    // Ready ones are one quiet line of logos: what each has and who pays is in its title.
    assert.match(await tip('claude'), /Claude Code is ready\. Opus 5\.5 and Sonnet 5\.5, with your Claude plan/)
    assert.match(await tip('codex'), /GPT-6\.2 Sol, with your ChatGPT plan/)
    assert.match(await said(), /2 agents are ready/)
    assert.equal(await p.run(() => document.querySelectorAll('.fr-r').length), 0, 'no rows when nothing needs you')
    assert.ok(!/is ready/.test(await p.run(() => document.querySelector('.fr').innerText)), 'ready is said once, by the line')
    // No warning card on top of the rows: the rows are the one place that says it.
    assert.equal(await p.run(() => document.querySelectorAll('.start .first-r.warn').length), 0)
    const mid = await p.run(() => { const r = document.querySelector('.start .box').getBoundingClientRect(); return (r.top + r.bottom) / 2 / innerHeight })
    assert.ok(mid > 0.35 && mid < 0.72, `the box is near the middle, at ${mid.toFixed(2)}`)
    await asks(); await press('.fr-a[data-agent=opencode] button', 'Turn on'); await press('.fr-a[data-agent=opencode] button', 'Turn'); await until(p, () => /3 agents are ready/.test(document.querySelector('.fr')?.getAttribute('aria-label')), 'OpenCode on')
    // Once nothing needs you, the line of agents goes: readiness shows only while something isn't ready.
    await until(p, () => !document.querySelector('.fr-s, .fr-r'), 'the line goes')
    assert.equal((await asked('agent.switch')).length, 1, 'a fast second press does nothing more')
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

  await test('nothing installed: one clear first step, and a message waits', async () => {
    await open('empty&noagent')
    assert.deepEqual([await stand('claude'), await stand('codex'), await stand('opencode')], ['install', 'install', 'install'])
    assert.match(await p.run(() => document.querySelector('.fr-h').innerText), /Get one agent ready to begin/)
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.fr-a .b.pri')].map((b) => b.innerText.trim())), ['Get Claude Code'], 'only one main button')
    assert.ok(await p.run(() => document.querySelector('.fr-a[data-agent=opencode]').classList.contains('opt')), 'OpenCode is optional')
    await press('.fr-a button', 'Get Claude Code'); await press('.fr-a button', 'Get Codex CLI')
    assert.deepEqual(await p.run(() => window.opened), ['https://code.claude.com/docs/en/setup', 'https://learn.chatgpt.com/docs/codex/cli'])
    await asks(); await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type('keep this'); await p.key('Enter')
    await until(p, has('Claude Code isn’t installed yet. Your message stays here'), 'the row says why')
    assert.deepEqual(await asked('task.start'), []); assert.equal(await box(), 'keep this')
    // Coming back from the installer looks again.
    await p.run(() => window.dispatchEvent(new Event('focus'))); assert.equal((await asked('agents.check')).length, 1)
  })

  await test('signed out: sign in from the row, and it turns ready', async () => {
    await open('empty&signedout')
    assert.equal(await stand('claude'), 'signin'); assert.match(await row('claude'), /Your browser opens/)
    await asks(); await press('.fr-a button', 'Sign in to Claude'); await until(p, has('Finish it in your browser'), 'waiting')
    await until(p, () => /Claude Code is ready/.test(document.querySelector('.fr')?.getAttribute('aria-label')), 'ready')
    assert.match(await said(), /Claude Code is ready/)
    assert.deepEqual(await asked('agent.signin'), [{ agent: 'claude', account: '' }])
  })

  await test('a signed-out second account in the box gets its own row and sign-in, not "is ready"', async () => {
    await open('empty&accounts')
    await until(p, () => document.querySelector('[aria-label^=Model]'), 'the model menu'); await press('[aria-label^=Model]', '')
    await until(p, () => document.querySelector('[data-account=acc-client]'), 'the Client account'); await press('[data-account=acc-client]', ''); await p.key('Escape')
    await until(p, () => document.querySelector('.fr-a[data-agent=codex]')?.dataset.stand === 'signin', 'the Client row')
    assert.match(await row('codex'), /Codex, Client isn’t signed in/)
    await asks(); await p.run(() => document.querySelector('.start .box textarea').focus()); await p.type('for the client'); await p.key('Enter')
    await until(p, has('Sign in to Codex first. Your message stays here'), 'the row says why')
    assert.deepEqual(await asked('task.start'), [])
    await press('.fr-a[data-agent=codex] button', 'Sign in to Codex')
    await until(p, () => document.querySelector('.fr-a[data-agent=codex]')?.dataset.stand === 'ready', 'Client ready')
    assert.deepEqual(await asked('agent.signin'), [{ agent: 'codex', account: 'acc-client' }])
  })

  await test('an agent that fails its check can be checked again, and offline says what still works', async () => {
    await open('empty&stuck&offline')
    // Claude Code is ready, so Codex waits quietly in the line, with its one action.
    assert.equal(await stand('codex'), 'silent'); assert.match(await tip('codex'), /doesn’t answer yet/)
    assert.match(await p.run(() => document.querySelector('.fr-off').innerText), /You’re offline[\s\S]*send it when you’re back/)
    await asks(); await press('.fr-a[data-agent=codex] button', 'Check again'); await wait(300)
    assert.equal((await asked('agents.check')).length, 1)
  })

  await test('what each needs: side by side, Escape closes it', async () => {
    await open('empty&codexout')
    await press('.fr button[aria-haspopup]', ''); await until(p, () => document.querySelector('.cmp-d'), 'the window')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('.cmp-r')].map((r) => r.getAttribute('aria-label'))), ['Install', 'Sign in with', 'Models', 'Paid through', 'Without internet'])
    assert.match(await p.run(() => document.querySelector('.cmp-d').innerText), /Your ChatGPT account[\s\S]*Models on this computer are free/)
    await p.key('Escape'); await until(p, () => !document.querySelector('.cmp-d'), 'closed')
    await p.size(480, 640); await press('.fr button[aria-haspopup]', ''); await until(p, () => document.querySelector('.cmp-d'), 'narrow')
    assert.ok(await p.run(() => document.querySelector('.cmp-d').scrollWidth <= innerWidth), 'fits a narrow window')
  })

  await test('a very small window keeps the choice and the box first', async () => {
    await p.size(480, 400); await p.open('?empty&codexout'); await until(p, () => document.querySelector('.fr-a'), 'rows')
    assert.ok(await p.run(() => { const r = document.querySelector('.box .perm').getBoundingClientRect(), b = document.querySelector('.start .box').getBoundingClientRect(), a = document.querySelector('.fr').getBoundingClientRect(); return r.top >= 0 && r.bottom <= innerHeight && b.bottom <= innerHeight && a.top > b.top }), 'the box with its permission comes first, the agents after it')
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth), 'nothing sideways')
  })

  await test('after the first task the start screen is as before', async () => {
    await p.open('?full&still'); await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'the box')
    // No agents section any more; the quiet suggestions stay on every New task, and keep their place from the first frame.
    assert.equal(await p.run(() => document.querySelectorAll('.fr').length), 0); assert.equal(await p.run(() => document.querySelectorAll('.fr-ex').length), 1)
  })
})
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
