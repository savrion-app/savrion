// More than one account, limits that you set yourself, and what a project brings along. npm run demo first. With a folder behind it: pictures.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until as untilOf, wait, withEdge } from './edge.mjs'

const until = (p, is, what) => untilOf(p, `!!(${is})`, what)

const shots = process.argv[2]
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const snap = async (name, schemes = ['dark', 'light']) => { if (!shots) return; for (const scheme of schemes) { await p.cdp('Emulation.setEmulatedMedia', { features: [{ name: 'prefers-color-scheme', value: scheme }] }); await wait(700); const { data } = await p.cdp('Page.captureScreenshot', { format: 'png' }); writeFileSync(join(shots, `${name}-${scheme}.png`), Buffer.from(data, 'base64')) } }
  const text = (s = 'body') => p.run((s) => document.querySelector(s)?.innerText ?? '', s), sees = (re) => until(p, `(${re}).test(document.body.innerText)`, String(re))
  const press = async (s) => { await until(p, `document.querySelector(${JSON.stringify(s)})`, s); await p.run((s) => document.querySelector(s).click(), s); await wait(120) }
  const named = async (s, t) => { await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].some((b) => b.innerText.trim().startsWith(${JSON.stringify(t)}))`, t); await p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t); await wait(120) }
  const box = async (q) => { await p.open(`?full&still&${q}`); await until(p, `document.querySelector('.start .box textarea')`, 'the new task box') }
  const settings = async (page) => { await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click()); await named('.side-l .nav', page); await wait(250) }
  const task = (t) => named('.nav.task', t), fits = (s) => p.run((s) => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll(s)].every((e) => e.scrollWidth <= e.clientWidth + 1), s)
  const did = (t) => console.log('ok', t)
  await p.size(1440, 900)

  // A second Codex account offers models and effort levels that the usual account doesn't.
  await box('accounts')
  await p.run(() => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result.t === 'snapshot') {
        window.structuredClone = copy
        const client = result.snapshot.agents.find((a) => a.kind === 'codex').accounts.find((a) => a.id === 'acc-client')
        client.signed_in = true
        client.models = [{ id: 'client-default', name: 'Client default', efforts: ['medium'], default: true }, { id: 'client-only', name: 'Client only', efforts: ['low', 'extra'], default: false }]
      }
      return result
    }
    window.heard = (r) => { if (r.cmd === 'task.start') window.started = r.args }
    window.restart()
  })
  await press('[aria-label^=Model]'); await press('[data-account=acc-client]')
  const selected = () => text('.model[role=option][aria-selected=true] b')
  const initial = await selected()
  await named('.model[role=option]', 'Client only')
  const chosen = await selected(), efforts = await text('.effort-s'), label = await p.run(() => document.querySelector('[aria-label^="Model:"]').getAttribute('aria-label'))
  await p.key('Escape'); await press('.box textarea'); await p.type('Check the model'); await p.key('Enter')
  await until(p, 'window.started', 'task.start')
  assert.deepEqual(await p.run(() => { const { agent, account, model, effort } = window.started; return { agent, account, model, effort } }), { agent: 'codex', account: 'acc-client', model: 'client-only', effort: 'low' })
  assert.equal(initial, 'Client default'); assert.equal(chosen, 'Client only'); assert.match(efforts, /Low\s*Extra/); assert.match(label, /Client only, low/)
  did('the selected account supplies the default, model, effort and message sent to the engine')

  await box('accounts')
  await press('[aria-label^=Model]'); await press('[data-account=acc-work]'); await p.key('Escape')
  await press('.box textarea'); await p.type('Only for Work')
  await until(p, `localStorage.getItem('draft:new') === JSON.stringify('Only for Work')`, 'saved draft')
  await p.open('?full&still&accounts&keep', true)
  await press('[aria-label^=Model]')
  await until(p, `document.querySelector('[data-account=acc-work]')`, 'the account on reopening')
  assert.equal(await p.run(() => document.querySelector('[data-account=acc-work]').getAttribute('aria-checked')), 'true', 'the restored draft keeps its account')
  await p.key('Escape'); await press('.box textarea')
  await p.run(() => {
    const copy = window.structuredClone
    window.structuredClone = (value, options) => {
      const result = copy(value, options)
      if (result.t !== 'snapshot') return result
      window.structuredClone = copy
      const agents = result.snapshot.agents
      agents.find((a) => a.kind === 'claude').accounts = []
      return { t: 'changes', changes: [{ is: 'agents', agents }] }
    }
    window.starts = []
    window.heard = (r) => { if (r.cmd === 'task.start') window.starts.push(r.args.account) }
    window.restart()
  })
  await until(p, `!document.querySelector('.side-b').innerText.includes('Claude, Work')`, 'Work removed')
  await p.key('Enter'); await wait(250)
  assert.deepEqual(await p.run(() => window.starts), [], 'a removed account cannot send')
  assert.equal(await p.run(() => document.querySelector('.box textarea').value), 'Only for Work')
  await sees(/account is unavailable/)
  await press('[aria-label^=Model]'); await named('.model[role=option]', 'Opus'); await p.key('Escape')
  await press('.box textarea'); await p.key('Enter'); await until(p, 'window.starts.length', 'send after an explicit pick')
  assert.deepEqual(await p.run(() => window.starts), [''])
  did('a removed account keeps the draft until you choose again')

  // A restored Client draft uses the same model ID as Personal but a different effort.
  await box('accounts')
  await p.run(() => {
    localStorage['draft:new'] = JSON.stringify('Only for Client')
    localStorage['draft:new:destination'] = JSON.stringify({
      agent: 'codex', account: 'acc-client', model: 'gpt-6.2-sol', effort: 'extra', project: '', works: 'alone', fake: false,
    })
  })
  await p.open('?full&still&accounts&keep', true)
  await until(p, `document.querySelector('.start textarea')?.value === 'Only for Client'`, 'restored Client draft')
  await sees(/Codex isn’t signed in/)
  const destination = () => p.run(() => {
    const { account, model, effort } = JSON.parse(localStorage['draft:new:destination'])
    return { account, model, effort }
  })
  const expected = { account: 'acc-client', model: 'gpt-6.2-sol', effort: 'extra' }
  assert.deepEqual(await destination(), expected, 'Personal cannot replace the signed-out Client effort')
  await p.run(() => {
    window.starts = []
    window.heard = r => { if (r.cmd === 'task.start') window.starts.push(r.args) }
    window.refreshClient = state => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t !== 'snapshot') return result
        window.structuredClone = copy
        const agents = result.snapshot.agents, codex = agents.find(a => a.kind === 'codex')
        if (state === 'missing') codex.accounts = []
        else {
          const client = codex.accounts.find(a => a.id === 'acc-client')
          client.signed_in = true
          if (state === 'ready') client.models = [{ id: 'gpt-6.2-sol', name: 'Client model', efforts: ['medium', 'extra'], default: true }]
        }
        return { t: 'changes', changes: [{ is: 'agents', agents }] }
      }
      window.restart()
    }
    window.refreshClient('missing')
  })
  await sees(/account is unavailable/)
  assert.deepEqual(await destination(), expected)
  await p.run(() => window.refreshClient('waiting'))
  await sees(/effort is unavailable/)
  await press('.box textarea'); await p.key('Enter'); await wait(250)
  assert.deepEqual(await p.run(() => window.starts), [], 'do not send with a substituted effort')
  assert.deepEqual(await destination(), expected)
  await p.run(() => window.refreshClient('ready'))
  await until(p, `document.querySelector('.start [aria-label^="Model:"]')?.getAttribute('aria-label').includes('Client model, extra')`, 'original Client choice')
  await press('.box textarea'); await p.key('Enter')
  await until(p, 'window.starts.length', 'send to restored account')
  assert.deepEqual(await p.run(() => window.starts.map(({ account, model, effort }) => ({ account, model, effort }))), [expected])
  did('restoring an account preserves its own model and effort')

  // Accounts.
  await box('x=1'); assert.equal(await p.run(() => document.querySelectorAll('.side-b .use').length), 2, 'one ring for each agent')
  await settings('Agents'); await until(p, `document.querySelectorAll('.acc').length === 2`, 'both agents'); await press('[aria-label="More for Claude Code"]'); await named('.menu .mi', 'Add an account'); await until(p, `document.activeElement?.placeholder === 'Work'`, 'the name'); await p.type('Work'); assert.ok(await p.run(() => [...document.querySelectorAll('.acc-c > span')].every((e) => e.getBoundingClientRect().width > 200)), 'the choices are readable'); await snap('add-account', ['dark'])
  assert.match(await text('.acc form'), /The sign-in is never shared/); await p.key('Enter'); await until(p, `document.querySelectorAll('[data-account]').length === 2`, 'two accounts')
  assert.match(await text('.acc'), /Usual account[\s\S]*Work[\s\S]*Not signed in/); await named('.acc .b', 'Sign in to Claude'); await sees(/Finish it in your browser/); await sees(/signed in to Claude with Work/)
  await named('.acc > .b', 'Add another'); await p.type('work'); await p.key('Enter'); await sees(/already has this name/); await p.key('Escape'); await wait(100)
  did('an account is added and signed in to with the agent itself')
  await press('[data-account^=acc] [aria-haspopup=menu]'); await named('.menu .mi', 'What it has'); await sees(/has no skills, plugins/); await press('.acc-d [role=switch]'); await sees(/12 skills, 3 plugins, 2 tool servers and your rules in CLAUDE\.md/); await sees(/key in its settings: sentry/); await snap('account')
  await press('[data-account^=acc] [aria-haspopup=menu]'); await named('.menu .mi', 'Take it off'); await sees(/Its folder is still there/); await named('.toast .b, .toast button', 'Undo'); await until(p, `document.querySelectorAll('[data-account]').length === 2 && !document.querySelector('[aria-label^="The folder of"]')`, 'it is back')
  await press('[data-account^=acc] [aria-haspopup=menu]'); await named('.menu .mi', 'Take it off'); await named('.acc-d .b', 'Delete the folder'); await sees(/folder of Work is deleted/); await until(p, `!document.querySelector('[data-account]')`, 'one account again')
  did('what it has, taking it off the list with Undo, and its folder as a question of its own')

  await box('accounts'); assert.match(await text('.side-b'), /Claude, Personal[\s\S]*Claude, Work/); await snap('start')
  const mine = () => p.run(() => [...document.querySelectorAll('.acc-o[aria-checked=true]')].map((b) => b.querySelector('b').innerText))
  await press('[aria-label^=Folder]'); await named('.menu .mi', 'tidepool'); await press('[aria-label^=Model]'); await until(p, `document.querySelector('.acc-o')`, 'the accounts'); await snap('menu')
  const first = await mine(); await press('[data-account=acc-work]'); assert.ok((await mine()).includes('Work')); await press('[data-account=usual]'); assert.ok((await mine()).includes('Personal')); assert.equal(first.length, 2)
  // One that isn't signed in: the same card as for the agent itself, and nothing is sent.
  await press('[data-account=acc-client]'); await p.key('Escape'); await sees(/Codex isn’t signed in/); did('the model menu chooses the account of a new task')
  await box('accounts'); await task('Where do we')
  // The new-task box and its model menu can still be on screen while the chat loads.
  await until(p, `document.querySelector('.title h1')?.innerText.startsWith('Where do we') && document.querySelector('.chat .box textarea')`, 'the selected chat')
  await press('.chat .box [aria-label^=Model]'); await sees(/starts a new session there, with what was said so far/)
  const other = await p.run(() => document.querySelector('.plan-a .acc-o[aria-checked=false] b').innerText); await press('.plan-a .acc-o[aria-checked=false]'); await sees(/Go on with another account/); await sees(/can’t take its own memory of this chat/); await wait(300); await snap('move')
  await named('.dialog .b', await p.run(() => [...document.querySelectorAll('.dialog .b')].at(-1).innerText.trim())); await sees(new RegExp(`Moved from \\w+ \\(\\w+\\) to\\s+\\w+ \\(${other}\\)`)); did('another account in a chat is a move that says what it does')

  // Limits.
  await box('x=1'); await settings('Usage'); await until(p, `document.querySelector('[aria-label="Your limits"]')`, 'the limits'); assert.equal(await p.run(() => document.querySelectorAll('[aria-label="Your limits"] .cap').length), 0, 'no limit until you set one'); assert.doesNotMatch(await text('[aria-label="Your limits"]'), /suggest|recommend/i)
  await named('[aria-label="Your limits"] .b', 'Add a limit'); assert.doesNotMatch(await text('.cap-f'), /Money/, 'no money without a key'); assert.doesNotMatch(await text('.cap-f'), /Percent/, 'no percentage of every plan'); await p.type('200,000'); await p.key('Enter'); await until(p, `document.querySelector('[data-cap]')`, 'the limit'); assert.match(await text('[data-cap]'), /Every agent, 200,000 tokens a day/)
  await press('[data-cap] [aria-label^=Change]'); await press('.cap-f [aria-label^=For]'); await named('.menu .mi', 'Claude'); await named('.cap-f [role=radio]', 'Percent'); await p.run(() => document.querySelector('.cap-f input').focus()); await p.type('80'); await p.key('Enter'); await until(p, `/Claude, 80% of the plan \\(5 hours\\)/.test(document.querySelector('[data-cap]')?.innerText ?? '')`, 'the new one')
  await press('[data-cap] [aria-label^=Remove]'); await until(p, `!document.querySelector('[data-cap]')`, 'gone'); await named('.toast .b, .toast button', 'Undo'); await until(p, `document.querySelector('[data-cap]')`, 'back'); did('a limit is set, changed and removed, and only what is known is offered')
  await box('caps&accounts'); await settings('Usage'); await until(p, `document.querySelectorAll('[data-cap]').length === 3`, 'three'); assert.equal(await p.run(() => document.querySelectorAll('.cap.full').length), 1); await snap('usage')
  await box('capped'); await task('Fix double charge'); await sees(/Your limit of 200,000 tokens a day is reached/); await wait(600); await snap('limit'); await named('.answer', 'Hand it to another agent'); await sees(/Hand over to another agent/); await p.key('Escape'); await wait(200); assert.match(await text(), /Your limit of 200,000/, 'it still asks'); await wait(600); await named('.answer', 'Go on with'); await until(p, `!/Your limit of 200,000 tokens a day is reached/.test(document.querySelector('.dock').innerText)`, 'the answer'); did('at a limit there is one question, and handing over asks to whom')

  // What a project brings.
  await box('brings'); assert.equal(await p.run(() => !!document.querySelector('.bro-a')), false, 'nothing without a project'); await press('[aria-label^=Folder]'); await named('.menu .mi', 'tidepool'); await sees(/This project brings 3 skills and 1 tool server\. Use them\?/)
  assert.ok(await p.run(() => { const r = [...document.querySelectorAll('.mode-l')].map((e) => e.getBoundingClientRect()); return r.every((x, i) => !i || x.top >= r[i - 1].bottom) }), 'the lines above the box stand below each other'); await snap('ask')
  await press('.bro-a .b'); await until(p, `document.querySelectorAll('.bro-l li').length === 4`, 'the list'); await sees(/not other files that those load/); assert.ok(await p.run(() => { const r = [...document.querySelectorAll('.mode-l')].map((e) => e.getBoundingClientRect()); return r.every((x, i) => !i || x.top >= r[i - 1].bottom) }), 'also behind the list'); assert.match(await text('.bro'), /node scripts\/db\.js --read-only[\s\S]*DATABASE_URL[\s\S]*git log --oneline/); await snap('brings')
  await p.run(() => document.querySelector('.bro-l input').click()); await wait(80); await named('.bro .acts .b', 'Use these 3'); await until(p, `!document.querySelector('.bro-a') && !document.querySelector('.bro')`, 'the answer is kept')
  await settings('Plugins'); await until(p, `document.querySelector('.pl-screen .pl')`, 'the plugins'); await press('[aria-label^="Where the switches count"]'); await named('.menu .mi', 'tidepool'); await until(p, `document.querySelector('[data-plug="server:shop-db"]')`, 'the server'); assert.match(await text('[data-plug="server:shop-db"]'), /You said no/); assert.ok(await p.run(() => !!document.querySelector('[data-plug="skill:orders"] [role=switch]')))
  await press('[data-plug="server:shop-db"] .pl-open'); await until(p, `document.querySelector('.pl-det')`, 'its page'); await named('.pl-det .pl-ln.to', 'What this project brings'); await until(p, `document.querySelectorAll('.bro-l li').length === 4`, 'all of them'); await p.run(() => document.querySelector('.bro-l input').click()); await wait(80); await named('.bro .acts .b', 'Use all 4'); await until(p, `document.querySelector('[data-plug="server:shop-db"] [aria-label="Turn off shop-db in tidepool"]')`, 'it is on now, with its switch'); did('a project is asked once, and the Plugins page changes the answer')
  await box('brought'); await press('[aria-label^=Folder]'); await named('.menu .mi', 'tidepool'); await sees(/1 skill of this project changed since your yes\. Use it like this\?/); did('only what changed asks again')

  for (const w of [1000, 480]) {
    await p.size(1440, 900); await box('accounts&caps&brings'); await settings('Agents'); await press('[data-account=acc-work] [aria-haspopup=menu]'); await named('.menu .mi', 'What it has'); await p.size(w, 800); await wait(300); assert.ok(await fits('.set-page'), `agents ${w}`); await snap(`account-${w}`, ['dark'])
    await p.size(1440, 900); await box('accounts&caps'); await settings('Usage'); await named('[aria-label="Your limits"] .b', 'Add a limit'); await p.size(w, 800); await wait(300); assert.ok(await fits('.set-page'), `usage ${w}`); await snap(`usage-${w}`, ['dark'])
    await p.size(1440, 900); await box('brings'); await press('[aria-label^=Folder]'); await named('.menu .mi', 'tidepool'); await press('.bro-a .b'); await p.size(w, 800); await wait(300); assert.ok(await fits('.dialog'), `brings ${w}`); await snap(`brings-${w}`, ['dark'])
  }
  did('small windows'); assert.deepEqual(p.errors, [])
})
