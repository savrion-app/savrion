// The first start: one line for the agent of the box, the rest behind Other agents, examples under the box, a first message
// that waits as a chat, offline, and what each agent needs. With the demo, headless: SAVRION_DEMO=<demo build> node test/firstrun.mjs
import assert from 'node:assert/strict'
import { late, until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const open = async (q) => { const t = Date.now(); await p.open('?' + q); await until(p, `document.querySelector('.fr') && document.querySelector('.start .box textarea')`, 'the first start'); late(t, `the load of ${q}`) }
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
  await test('beside Settings stands only an agent that is connected', async () => {
    const rows = () => p.run(() => [...document.querySelectorAll('.side-b .nav')].map((b) => b.querySelector(':scope > span')?.innerText))
    for (const [q, is] of [['empty', ['Claude', 'Codex', 'Settings']], ['empty&codexout', ['Claude', 'Settings']], ['empty&signedout', ['Settings']], ['empty&noagent', ['Settings']]]) { await open(q); await until(p, `JSON.stringify([...document.querySelectorAll('.side-b .nav')].map((b) => b.querySelector(':scope > span')?.innerText)) === ${JSON.stringify(JSON.stringify(is))}`, `the rows of ${q}`).catch(async (e) => { if (!e.hung) assert.deepEqual(await rows(), is, q); throw e }); await wait(200); assert.deepEqual(await rows(), is, q) }
    // It comes as soon as you are signed in.
    await open('empty&signedout'); await press('.fr-a button', 'Sign in to Claude'); await until(p, () => [...document.querySelectorAll('.side-b .nav')].some((b) => b.innerText.startsWith('Claude')), 'the row of Claude')
  })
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

  await test('back in the window twice, quickly: it still looks after the second time, once', async () => {
    await open('empty&noagent'); await asks(); const back = () => p.run(() => window.dispatchEvent(new Event('focus'))), looks = async () => (await asked('agents.check')).length
    await back(); assert.equal(await looks(), 1); await wait(500); await back(); await back(); assert.equal(await looks(), 1, 'not at once')
    await wait(10_000); assert.equal(await looks(), 2)
  })
  // Back in the window after a while: it looks at most every ten seconds.
  const later = () => p.run(() => { const now = Date.now.bind(Date); Date.now = () => now() + 11_000; window.dispatchEvent(new Event('focus')) })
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
    assert.deepEqual(await p.run(() => window.opened), ['https://code.claude.com/docs/en/setup#install-claude-code', 'https://learn.chatgpt.com/docs/codex/cli#getting-started'])
    // Back without it: its own row says so, also behind Other agents. The other rows didn't change.
    const codex = () => p.run(() => document.querySelector('.fr-d .fr-a[data-agent=codex]').innerText)
    assert.doesNotMatch(await codex(), /wasn’t found yet/, 'not before you were away'); await later(); await until(p, () => /wasn’t found yet/.test(document.querySelector('.fr-d .fr-a[data-agent=codex]').innerText), 'it says that it looked')
    assert.match(await p.run(() => document.querySelector('.fr-d .fr-a[data-agent=opencode]').innerText), /Optional/)
    await p.key('Escape'); await until(p, () => !document.querySelector('.fr-d'), 'closed')
  })

  await test('the model menu has the way to get each agent, and coming back from it looks again, wherever you are', async () => {
    await open('empty&noagent'); await press('.start .box [data-shot=pick]', ''); await until(p, () => document.querySelectorAll('.pk .pk-st').length > 1, 'the menu')
    const menu = await p.run(() => document.querySelector('.pk').innerText)
    assert.match(menu, /Install Claude Code, then come back here/); assert.match(menu, /Get Claude Code/); assert.match(menu, /Install Codex CLI, then come back here/); assert.match(menu, /Get Codex CLI/)
    await press('.pk .pk-st button', 'Get Codex CLI'); await p.key('Escape'); await press('.side .nav', 'Overview'); await until(p, () => !!document.querySelector('.ov') && !document.querySelector('.fr'), 'Overview'); await asks()
    await later(); assert.equal((await asked('agents.check')).length, 1)
  })

  // A message sent before its agent is ready is a chat at once.
  const rows = () => p.run(() => [...document.querySelectorAll('.side-l .nav.task')].map((r) => ({ t: r.querySelector('span').innerText, on: r.classList.contains('on') })))
  const newOn = () => p.run(() => [...document.querySelectorAll('.side .nav')].some((b) => b.innerText.startsWith('New task') && b.classList.contains('on')))
  const bubble = () => p.run(() => { const b = document.querySelector('.chat .r-me .bubble'), r = b?.getBoundingClientRect(); return b && { t: b.innerText, top: Math.round(r.top), right: Math.round(r.right) } })
  const waits = () => until(p, () => document.querySelector('.dock .fr-a') && document.querySelector('.side-l .nav.task.on'), 'the first message as a chat')
  const signsIn = () => p.run(() => { [...document.querySelectorAll('.dock .fr-a button')].find((b) => b.innerText.startsWith('Sign in to')).click() })
  const started = () => until(p, () => window.asked.some((r) => r.cmd === 'task.start'), 'sent')
  // Every row and the place of the message, in every frame from here on.
  const watch = () => p.run(() => { window.frames_ = []; const f = () => { const b = document.querySelector('.chat .r-me .bubble'); window.frames_.push([document.querySelectorAll('.side-l .nav.task').length, b ? Math.round(b.getBoundingClientRect().top) : null, !!document.querySelector('.side-l .nav.task.on')].join()); requestAnimationFrame(f) }; f() })
  const watched = () => p.run(() => [...new Set(window.frames_)])

  await test('sent before an agent is installed: a chat at once, with a selected row, a title and an empty New task', async () => {
    await open('empty&noagent'); await asks(); await send('keep this'); await waits()
    assert.deepEqual(await rows(), [{ t: 'keep this', on: true }]); assert.equal(await newOn(), false, 'New task isn’t selected')
    assert.equal(await p.run(() => document.querySelector('.bar h1, header h1, main h1')?.innerText), 'keep this', 'the title bar')
    assert.equal((await bubble()).t, 'keep this')
    assert.match(await p.run(() => document.querySelector('.dock .fr-a').innerText), /Your message goes once Claude Code is installed/)
    assert.equal(await p.run(() => document.activeElement.innerText), 'Get Claude Code', 'the button has the keyboard')
    assert.deepEqual(await asked('task.start'), [])
    await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'New task')
    assert.equal(await box(), '', 'the box is free again'); assert.deepEqual(await rows(), [{ t: 'keep this', on: false }])
  })

  await test('two messages can wait, each in its own chat, and both go', async () => {
    await open('empty&signedout'); await asks(); await send('the first one'); await waits()
    await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'New task'); await send('the second one')
    await until(p, () => document.querySelectorAll('.side-l .nav.task').length === 2 && document.querySelector('.dock .fr-a'), 'two rows')
    await press('.side-l .nav.task', 'the first one'); await until(p, () => document.querySelector('.chat .bubble')?.innerText === 'the first one', 'back in the first')
    await signsIn(); await until(p, () => window.asked.filter((r) => r.cmd === 'task.start').length === 2, 'both sent')
    assert.deepEqual((await asked('task.start')).map((r) => r.text).sort(), ['the first one', 'the second one'])
    await wait(1000); assert.equal((await rows()).length, 2, 'no row twice'); assert.equal((await rows()).find((r) => r.on)?.t, 'the first one')
  })

  await test('the waiting chat becomes the real one: no jump, no second row, and what you typed meanwhile is in its box', async () => {
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits()
    const before = await bubble(); await watch(); await signsIn(); await started()
    await until(p, () => document.querySelector('.box.waits textarea') || document.querySelector('.chat .box:not(.waits) textarea'), 'a box'); await p.type('and make it blue')
    await until(p, () => document.querySelector('.chat .box:not(.waits) textarea'), 'the real chat'); await wait(400)
    const l = await watched()
    assert.deepEqual(l, [`1,${before.top},true`], `one row, selected, and the message in one place: ${l.join(' | ')}`)
    assert.equal((await bubble()).right, before.right)
    assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), 'and make it blue')
    assert.equal((await asked('task.start')).length, 1); assert.ok(!(await p.run(() => localStorage.early)), 'nothing waits any more')
  })

  // The new chat comes twice from the engine: as the answer and as a change for everyone. Which one is first differs, so both are tried.
  // Counted apart: rows on the screen, also one that still fades, chats in the engine, times it was sent, and what the agent was given.
  await test('the waiting chat becomes the real one, whichever news comes first: one row, one chat, one message', async () => {
    for (const order of ['', '&replylate', '&replyfirst']) for (const redrawn of [false, true]) {
      const how = (order || 'as usual') + (redrawn ? ', and the sidebar is drawn all the time' : '')
      await open('empty&signedout' + order); await asks(); await send('Make a page'); await waits(); await watch()
      // The changes of a slow frame wait, while something else draws the list again.
      if (redrawn) await p.run(() => { const raf = window.requestAnimationFrame.bind(window); window.requestAnimationFrame = (f) => (String(f).includes('frames_') ? raf(f) : setTimeout(() => raf(f), 200)); setInterval(() => document.querySelector('.side-l .nav.task')?.click(), 15) })
      await signsIn(); await started(); await until(p, () => !localStorage.early && document.querySelector('.chat .box:not(.waits) textarea'), 'the real chat'); await wait(1000)
      const seen = [...new Set((await watched()).map((x) => x.split(',')[0]))], given = await p.run(() => window.given())
      assert.deepEqual([(await asked('task.start')).length, given.chats, given.messages], [1, 1, ['Make a page']], `sent once, one chat, one message: ${how}`)
      assert.deepEqual(seen, ['1'], `rows on the screen: ${how}`)
    }
  })

  await test('you can look elsewhere while it waits, and it still goes by itself', async () => {
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits(); await signsIn()
    await press('.side .nav', 'Overview'); await until(p, () => !!document.querySelector('.ov'), 'Overview'); await started(); await wait(600)
    assert.ok(await p.run(() => !!document.querySelector('.ov')), 'you stay where you are')
    await press('.side .nav', 'New task'); await until(p, () => document.querySelectorAll('.side-l .nav.task').length === 1, 'one row')
    await press('.side-l .nav.task', 'Make a page'); await until(p, () => document.querySelector('.chat .box textarea') && document.querySelector('.chat .bubble'), 'its chat')
    assert.equal((await bubble()).t, 'Make a page')
  })

  await test('sign-in cancelled or failed: the message stays, and signing in again sends it', async () => {
    await open('empty&signcode'); await asks(); await send('Make a page'); await waits(); await signsIn()
    await until(p, () => document.querySelector('.dock .sign-m'), 'waiting for the browser'); await press('.dock .fr-a button', 'Cancel')
    await until(p, () => /Your message goes once you’re signed in/.test(document.querySelector('.dock .fr-a').innerText) && !document.querySelector('.dock .sign-m'), 'as before')
    assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }]); assert.deepEqual(await asked('task.start'), [])
    await open('empty&signedno'); await asks(); await send('Make a page'); await waits(); await signsIn()
    await until(p, has('The sign-in didn’t finish'), 'why'); assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }]); assert.equal((await bubble()).t, 'Make a page')
    assert.ok(await p.run(() => [...document.querySelectorAll('.dock .fr-a button')].some((b) => b.innerText.startsWith('Sign in to'))), 'it can be tried again')
  })

  await test('the install failed: the line says it wasn’t found, and the message stays', async () => {
    await open('empty&noagent'); await asks(); await send('Make a page'); await waits()
    await p.run(() => window.dispatchEvent(new Event('focus'))); await until(p, has('It wasn’t found yet'), 'it says so')
    assert.equal((await bubble()).t, 'Make a page'); assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }])
  })

  await test('refused by the engine: the chat says why, and Send again tries once more', async () => {
    await open('empty&signedout&refuse'); await asks(); await send('Make a page'); await waits(); await signsIn()
    await until(p, has('Your message didn’t go'), 'it says so'); assert.ok(await p.run(has('The disk is full')))
    assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }]); assert.equal((await bubble()).t, 'Make a page')
    await press('.dock .fr-a button', 'Send again'); await until(p, () => window.asked.filter((r) => r.cmd === 'task.start').length === 2, 'again')
  })

  await test('sent with a file that is still being added, before the sign-in: both go, once', async () => {
    for (const signFirst of [true, false]) {
      await open('empty&signedout'); await asks(); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Read this')
      await p.run(() => {
        const read = FileReader.prototype.readAsDataURL
        FileReader.prototype.readAsDataURL = function (f) { FileReader.prototype.readAsDataURL = read; window.finishPaste = () => read.call(this, f) }
        const d = new DataTransfer(); d.items.add(new File(['sample'], 'pending.txt', { type: 'text/plain' }))
        document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))
      })
      await until(p, () => !!window.finishPaste && document.querySelector('.box').innerText.includes('Adding a file'), 'the file is on its way'); await p.key('Enter'); await wait(200)
      assert.deepEqual(await asked('task.start'), [])
      if (signFirst) { await press('.fr-a button', 'Sign in to Claude'); await until(p, () => !document.querySelector('.start .fr-a:not(.now)'), 'signed in'); assert.deepEqual(await asked('task.start'), [], 'the file first') }
      await p.run(() => window.finishPaste())
      if (!signFirst) { await waits(); assert.deepEqual(await asked('task.start'), [], 'the sign-in first'); assert.match((await bubble()).t, /pending\.txt[\s\S]*Read this/); await signsIn() }
      await started(); await wait(400); const l = await asked('task.start')
      assert.equal(l.length, 1); assert.equal(l[0].text, 'Read this'); assert.match(l[0].files.join(), /pending\.txt$/); assert.equal((await rows()).length, 1)
    }
  })

  // What Settings would have changed: the engine tells the new list of agents.
  // `looking`: whether the engine still looks for the ones that aren't in it.
  const agentsNow = (f, looking = false) => p.run(`(() => { const copy = window.structuredClone; window.structuredClone = (v, o) => { const r = copy(v, o); if (r.t !== 'snapshot') return r; window.structuredClone = copy; const { agents } = r.snapshot; (${f})(agents); return { t: 'changes', changes: [{ is: 'looking', on: ${looking} }, { is: 'agents', agents }] } }; window.restart() })()`)
  await test('its account or agent was removed: it says so, goes nowhere by itself, and you choose another', async () => {
    await open('empty&accounts'); await press('[aria-label^=Model]', ''); await until(p, () => document.querySelector('[data-account=acc-client]'), 'the Client account'); await press('[data-account=acc-client]', ''); await p.key('Escape')
    await until(p, () => document.querySelector('.fr:not([hidden]) .fr-a'), 'not ready'); await asks(); await send('for Client only'); await waits()
    await agentsNow("(l) => { const c = l.find((a) => a.kind === 'codex'); c.accounts = c.accounts.filter((x) => x.id !== 'acc-client') }")
    await until(p, has('The Codex account for this message was removed'), 'it says so'); await wait(300); assert.deepEqual(await asked('task.start'), [], 'not to another account by itself'); assert.equal((await bubble()).t, 'for Client only')
    await press('.dock .fr-a button', 'Choose another'); await until(p, () => document.querySelector('.fr-d'), 'the choice')
    const l = await p.run(() => [...document.querySelectorAll('.fr-d .fr-dr')].map((r) => r.querySelector('b').innerText)); assert.ok(l.includes('Codex') && l.some((t) => /^Claude Code, .*Work/.test(t)), l.join(' | '))
    await p.run(() => [...document.querySelectorAll('.fr-d .fr-dr')].find((r) => /^Claude Code, .*Work/.test(r.innerText)).querySelector('.fr-x button').click())
    await started(); assert.deepEqual((await asked('task.start')).map((r) => [r.agent, r.account, r.text]), [['claude', 'acc-work', 'for Client only']])
    // An agent that you added: first only off, and then removed.
    await open('empty&signedout'); await send('for my own agent'); await waits(); await p.run(() => { const l = JSON.parse(localStorage.early); l[0].agent = 'acp:my-agent'; localStorage.early = JSON.stringify(l) })
    await p.open('?empty&keep', true); await until(p, has('My agent was removed'), 'it says so'); await asks(); await wait(300); assert.deepEqual(await asked('task.start'), [])
    await agentsNow("(l) => { const o = l.find((a) => a.kind === 'opencode'); l.push({ ...o, kind: 'acp:my-agent', found: true, version: null, acp: { ...o.acp, name: 'My agent', command: 'my-agent', on: false, preset: null } }) }")
    await until(p, has('Your message goes once My agent is on'), 'it can be turned on'); assert.deepEqual(await asked('task.start'), [])
  })

  await test('an agent that the engine still looks for is not removed, no other one is offered, and the message goes once it is there', async () => {
    const without = (kinds, looking = true) => agentsNow(`(l) => { for (const k of ${JSON.stringify(kinds)}) l.splice(l.findIndex((a) => a.kind === k), 1); const o = l.find((a) => a.kind === 'opencode'); o.found = false; o.version = null }`, looking)
    const looks = () => p.run(() => document.querySelector('.fr')?.ariaLabel ?? '')
    // Nothing found yet: no line about OpenCode, and what you send is kept.
    await open('empty&signedout'); await without(['claude', 'codex']); await until(p, () => /Looking for agents/.test(document.querySelector('.fr')?.ariaLabel), 'it looks'); await wait(300); assert.equal(await line(), '')
    await asks(); await send('Make a page'); await waits(); await until(p, has('Your message goes once Claude Code is found'), 'it says what it waits for'); assert.equal(await p.run(has('was removed')), false); assert.equal((await bubble()).t, 'Make a page')
    assert.deepEqual(await asked('task.start'), []); assert.match(await looks(), /Looking for agents/)
    // Codex is ready, but you chose Claude Code the last time. The message goes to nobody else.
    const before = async (off) => { await open('empty'); await p.run((off) => { localStorage.choice = JSON.stringify({ agent: 'claude', model: null, effort: null, setting: 'ask_me' }); localStorage['agents-off'] = JSON.stringify(off) }, off); await p.open('?empty&keep', true); await until(p, () => document.querySelector('.fr') && document.querySelector('.start .box textarea'), 'the first start again') }
    await before([]); await without(['claude']); await until(p, () => /Looking for agents/.test(document.querySelector('.fr')?.ariaLabel), 'it looks'); await asks(); await send('Make a page'); await waits(); await wait(300)
    assert.deepEqual(await asked('task.start'), [], 'Codex doesn’t get it'); assert.equal(await p.run(() => JSON.parse(localStorage.early)[0].agent), 'claude')
    // Nobody chose Claude Code, or it's switched off: Codex isn't held up.
    const goes = async (what) => { await without(['claude']); await wait(300); await asks(); await send('Make a page'); await started(); assert.deepEqual((await asked('task.start')).map((r) => r.agent), ['codex'], what) }
    await open('empty&noclaude'); await goes('nobody chose')
    await before(['claude']); await goes('switched off')
    // Sent before, and only then left out.
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits(); await without(['claude']); await until(p, has('Your message goes once Claude Code is found'), 'it still looks'); await wait(300); assert.equal(await p.run(has('was removed')), false); assert.deepEqual(await asked('task.start'), [], 'not to Codex')
    await agentsNow("(l) => { const c = l.find((a) => a.kind === 'claude'); c.signed_in = true }"); await started(); assert.deepEqual((await asked('task.start')).map((r) => [r.agent, r.text]), [['claude', 'Make a page']])
    // It looked everywhere, and Claude Code isn't in the list: then it was removed, and the message still goes to nobody else.
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits(); await without(['claude']); await until(p, has('Your message goes once Claude Code is found'), 'it looks')
    await without(['claude'], false); await until(p, has('Claude Code was removed'), 'it says so'); await wait(300); assert.deepEqual(await asked('task.start'), [], 'removed, and not to Codex'); assert.equal((await bubble()).t, 'Make a page')
  })

  await test('the engine restarts before it answers: Send again only after its next list, so nothing starts twice', async () => {
    const again = () => p.run(() => [...document.querySelectorAll('.dock button')].some((b) => b.innerText.startsWith('Send again')))
    await open('empty&signedout&restartlost'); await asks(); await send('Make a page'); await waits(); await signsIn(); await started(); await wait(700)
    assert.equal(await again(), false, 'nobody knows yet whether it started'); assert.ok(await p.run(has('Starting Claude'))); assert.equal((await bubble()).t, 'Make a page')
    // Its list comes, without the task.
    await p.run(() => window.restart()); await until(p, has('Savrion restarted before it could start'), 'now it is known'); assert.equal(await again(), true)
    await press('.dock button', 'Send again'); await until(p, () => document.querySelector('.chat .box:not(.waits) textarea'), 'the real chat'); assert.equal((await asked('task.start')).length, 2); assert.equal((await rows()).length, 1)
    // Its list comes, with the task: that one takes the place, and nothing is sent again.
    await open('empty&signedout&restartlost'); await asks(); await send('Make a page'); await waits(); await signsIn(); await started(); await wait(300)
    await p.run(() => { const copy = window.structuredClone; window.structuredClone = (v, o) => { const r = copy(v, o); if (r.t !== 'snapshot') return r; window.structuredClone = copy; const a = window.asked.find((x) => x.cmd === 'task.start').args, at = new Date().toISOString()
      r.snapshot.tasks.push({ id: 'kept', chat: 'kept-chat', project: '', title: 'Make a page', agent: a.agent, account: '', model: a.model, effort: a.effort, setting: a.setting, state: 'working', since: at, created: at, problem: null, lines: { files: 0, added: 0, removed: 0 }, question: null, queue: [], context: null, merge: null, seq: 0, now: null, deleted: null, checks: [], works: 'alone', also: [], no_undo: [], subagents: 0, put: { pinned: false }, send: a.send }); return r }; window.restart() })
    await until(p, () => !localStorage.early || localStorage.early === 'null', 'nothing waits any more'); assert.equal(await again(), false); assert.equal((await rows()).length, 1); assert.equal((await asked('task.start')).length, 1)
  })

  // The engine had the message all the same, and was only slow: its task comes after you changed the words here.
  const arrives = (deleted = null) => p.run((deleted) => { const copy = window.structuredClone; window.structuredClone = (v, o) => { const r = copy(v, o); if (r.t !== 'snapshot') return r; window.structuredClone = copy; const a = window.asked.find((x) => x.cmd === 'task.start').args, at = r.snapshot.tasks[0]?.created ?? new Date(Date.now() - 1000).toISOString()
    return { t: 'changes', changes: [{ is: 'task', task: { id: 'kept', chat: 'kept-chat', project: '', title: 'Make a page', agent: a.agent, account: '', model: a.model, effort: a.effort, setting: a.setting, state: 'working', since: at, created: at, problem: null, lines: { files: 0, added: 0, removed: 0 }, question: null, queue: [], context: null, merge: null, seq: 0, now: null, deleted, checks: [], works: 'alone', also: [], no_undo: [], subagents: 0, put: { pinned: false }, send: a.send } }] } }; window.restart() }, deleted)
  const lost = async () => { await open('empty&signedout&restartlost'); await asks(); await send('Make a page'); await waits(); await signsIn(); await until(p, () => document.querySelector('.box.waits textarea'), 'it starts') }
  const known = async () => { await p.run(() => window.restart()); await until(p, has('Savrion restarted before it could start'), 'now it is known') }
  const edits = async () => { await press('.fr-e button', 'Edit message'); await until(p, () => document.activeElement?.matches('.fr-ed textarea'), 'the editor'); await p.type(' in green') }
  const chatBox = async (t) => { await until(p, () => !localStorage.early || localStorage.early === 'null', 'nothing waits any more'); await until(p, () => document.querySelector('.chat .box:not(.waits) textarea'), 'the real chat'); await wait(300); assert.equal(await p.run(() => document.querySelector('.chat .box textarea').value), t); assert.equal((await rows()).length, 1) }
  await test('its task comes late: what you typed since is in the box', async () => {
    await lost(); await p.type('and this'); await known(); assert.equal((await bubble()).t, 'Make a page\nand this')
    await arrives(); await chatBox('and this'); assert.equal((await asked('task.start')).length, 1)
  })
  await test('its task comes late: the message as you changed it is in the box', async () => {
    await lost(); await known(); await edits(); await p.key('Enter'); await until(p, () => !document.querySelector('.fr-ed'), 'saved')
    await arrives(); await chatBox('Make a page in green')
  })
  await test('its task comes while you still change the message: the new words are in the box', async () => {
    await lost(); await known(); await edits(); await arrives(); await chatBox('Make a page in green')
  })
  await test('its task was deleted in another window: it says so, and nothing starts again', async () => {
    await lost(); await p.type('and this'); await known(); await arrives(new Date().toISOString()); await until(p, has('You deleted the task of this message'), 'it says so')
    // A deleted task has no screen. What it never got stands under New task.
    await until(p, () => document.querySelector('.start .box textarea')?.value === 'and this', 'the words that it never got'); assert.equal((await asked('task.start')).length, 1)
  })
  await test('changed and sent again, and that starts: nothing of it stands in the box as well', async () => {
    await lost(); await p.type('and this'); await known(); await press('.dock button', 'Send again')
    await until(p, () => window.asked.filter((r) => r.cmd === 'task.start').length === 2, 'again'); await chatBox(''); assert.equal((await asked('task.start'))[1].text, 'Make a page\nand this')
  })

  await test('a waiting chat has no window of its own: not from the menu, the keys or by dragging it out', async () => {
    await open('empty&signedout'); await send('Make a page'); await waits()
    const opened = () => p.run(() => window.asked.filter((x) => x.do === 'open').length), mouse = (type, x, y, more = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' && !more.buttons ? 'none' : 'left', clickCount: type === 'mouseMoved' ? 0 : 1, ...more })
    const [x, y] = await p.run(() => { const r = document.querySelector('.side-l .nav.task').getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })
    await mouse('mouseMoved', x, y); await mouse('mousePressed', x, y, { button: 'right' }); await mouse('mouseReleased', x, y, { button: 'right' }); await until(p, () => document.querySelector('.menu'), 'its menu')
    assert.ok(!(await p.run(() => document.querySelector('.menu').innerText.includes('own window')))); await p.key('Escape'); await until(p, () => !document.querySelector('.menu'), 'closed')
    await p.key('N', { ctrl: true, shift: true }); await wait(500); assert.equal(await opened(), 0, 'not with the keys')
    await mouse('mouseMoved', x, y); await mouse('mousePressed', x, y); await wait(60); for (let n = 1; n <= 8; n++) { await mouse('mouseMoved', x + ((400 - x) * n) / 8, y + ((-30 - y) * n) / 8, { buttons: 1 }); await wait(25) }
    assert.equal(await p.run(() => document.querySelector('.dc-held')?.innerText), 'Make a page', 'it is held, and promises no window'); await mouse('mouseReleased', 400, -30); await wait(500)
    assert.equal(await opened(), 0, 'not by dragging'); assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }]); assert.equal((await bubble()).t, 'Make a page'); assert.ok(!(await p.run(has('couldn’t open'))))
  })

  // While it starts, the box for more is a draft like any other.
  const more = () => p.run(() => document.querySelector('.box.waits textarea')?.value ?? null), starts = () => until(p, () => document.querySelector('.box.waits textarea'), 'it starts')
  await test('typed while it starts: there again after another chat, and after the window restarts', async () => {
    await open('empty&signedout&slowstart'); await asks(); await send('Make a page'); await waits(); await signsIn(); await starts(); await p.type('and make it')
    await press('.side .nav', 'Overview'); await until(p, () => !!document.querySelector('.ov') && !document.querySelector('.box.waits'), 'Overview')
    await press('.side .nav', 'New task'); await until(p, () => document.querySelector('.side-l .nav.task'), 'its row'); await press('.side-l .nav.task', 'Make a page'); await starts(); assert.equal(await more(), 'and make it', 'the words are still there')
    await until(p, () => document.activeElement?.matches('.box.waits textarea'), 'the keyboard'); await p.type(' blue')
    await until(p, () => document.querySelector('.chat .box:not(.waits) textarea'), 'the real chat', 9000); await until(p, () => document.querySelector('.chat .box textarea').value === 'and make it blue', 'all of it is in its box')
    assert.equal((await asked('task.start')).length, 1)
    // The window restarts in those seconds. This demo's engine then has no such task, so the words go with the message.
    await open('empty&signedout&slowstart'); await send('Make a page'); await waits(); await signsIn(); await starts(); await p.type('and make it blue')
    await p.open('?empty&signedout&keep', true); await until(p, has('Your message didn’t go'), 'it says so'); assert.equal((await bubble()).t, 'Make a page\nand make it blue'); assert.equal((await rows()).length, 1)
  })

  await test('edited while waiting: it doesn’t go halfway, and goes as you left it', async () => {
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits()
    await press('.fr-e button', 'Edit message'); await until(p, () => document.activeElement?.matches('.fr-ed textarea'), 'the editor')
    await p.type(' in green'); await signsIn(); await until(p, () => !document.querySelector('.dock .fr-a:not(.now)'), 'signed in'); await wait(500)
    assert.deepEqual(await asked('task.start'), [], 'it waits for you')
    // Away and back: the words you were changing are still there.
    await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'New task'); await press('.side-l .nav.task', 'Make a page')
    await until(p, () => document.querySelector('.fr-ed textarea'), 'the editor again'); assert.equal(await p.run(() => document.querySelector('.fr-ed textarea').value), 'Make a page in green')
    await p.key('Enter'); await started(); assert.equal((await asked('task.start'))[0].text, 'Make a page in green')
    await until(p, () => document.querySelector('.side-l .nav.task')?.innerText.startsWith('Make a page in green'), 'the new title'); assert.equal((await rows()).length, 1)
    // Escape leaves it as it was.
    await open('empty&noagent'); await asks(); await send('stay so'); await waits(); await press('.fr-e button', 'Edit message'); await until(p, () => document.activeElement?.matches('.fr-ed textarea'), 'the editor')
    await p.type('nope'); await p.key('Escape'); await until(p, () => !document.querySelector('.fr-ed'), 'closed'); assert.equal((await bubble()).t, 'stay so')
  })

  await test('renamed, pinned and deleted while waiting', async () => {
    await open('empty&signedout'); await asks(); await send('Make a page'); await waits()
    await p.key('F2'); await until(p, () => document.querySelector('input.rename'), 'rename'); await p.run(() => document.querySelector('input.rename').select()); await p.type('My page'); await p.key('Enter')
    await until(p, () => document.querySelector('.side-l .nav.task span')?.innerText === 'My page', 'the new name'); await wait(300); assert.deepEqual(await asked('agent.signin'), [], 'Enter only renamed it'); await signsIn(); await started()
    await until(p, () => window.asked.some((r) => r.cmd === 'task.set'), 'the engine hears the name'); assert.equal((await asked('task.set'))[0].title, 'My page')
    await open('empty&noagent'); await asks(); await send('away with it'); await waits(); await p.run(() => document.querySelector('.side-l .nav.task').focus()); await p.key('Delete')
    await until(p, () => !document.querySelector('.side-l .nav.task') && document.querySelector('.start'), 'gone'); await until(p, () => [...document.querySelectorAll('.toast button')].some((b) => b.innerText.startsWith('Undo')), 'Undo'); await press('.toast button', 'Undo')
    await until(p, () => document.querySelector('.side-l .nav.task'), 'back'); assert.deepEqual(await asked('task.delete'), [], 'the engine never heard of it')
  })

  await test('Savrion closes while it waits: the chat is there again, and goes once the agent is ready', async () => {
    await open('empty&signedout'); await send('Make a page'); await waits(); await wait(300)
    await p.open('?empty&signedout&keep', true); await waits(); assert.deepEqual(await rows(), [{ t: 'Make a page', on: true }]); assert.equal((await bubble()).t, 'Make a page')
    await asks(); await signsIn(); await started(); assert.equal((await asked('task.start'))[0].text, 'Make a page'); await wait(800); assert.equal((await rows()).length, 1)
  })

  // Nothing half visible: whatever lies under the dialog has stepped aside.
  await test('Other agents: in every state that isn’t ready, alone on the screen, and the keyboard goes back', async () => {
    const button = () => p.run(() => [...document.querySelectorAll('.fr-o')].filter((b) => b.offsetParent).length)
    for (const q of ['empty&signedout', 'empty&noagent', 'empty&noagent&stuck', 'empty&noagent&offline', 'empty&noclaude&codexout']) { await open(q); await until(p, () => document.querySelector('.fr-o'), q); assert.equal(await button(), 1, q) }
    await open('empty&signcode'); await press('.fr-a button', 'Sign in to Claude'); await until(p, () => document.querySelector('.sign-m'), 'signing in'); assert.equal(await button(), 1, 'while signing in')
    const alone = async (what) => {
      // It fades. On a busy computer that takes longer than its own time.
      await until(p, () => [...document.querySelectorAll('.start-in, .chat-mid, .dock')].every((e) => +getComputedStyle(e).opacity === 0), `${what}: what lies under it is gone`); await wait(300)
      const r = await p.run(() => { const d = document.querySelector('.fr-d').getBoundingClientRect(), m = document.querySelector('.app > main').getBoundingClientRect(); return { off: Math.round((d.left + d.right) / 2 - (m.left + m.right) / 2), in: d.top >= 0 && d.bottom <= innerHeight, seen: [...document.querySelectorAll('.start-in, .chat-mid, .dock')].filter((e) => +getComputedStyle(e).opacity > 0).length, focus: document.querySelector('.fr-d').contains(document.activeElement) } })
      assert.deepEqual(r, { off: 0, in: true, seen: 0, focus: true }, what)
    }
    for (const waiting of [false, true]) {
      await open('empty&signedout'); if (waiting) { await send('Make a page'); await waits() }
      await p.run(() => document.querySelector('.fr-o').focus()); await p.key('Enter'); await until(p, () => document.querySelector('.fr-d'), 'Other agents'); await alone(waiting ? 'in the waiting chat' : 'at the start')
      await p.key('Tab'); assert.ok(await p.run(() => document.querySelector('.fr-d').contains(document.activeElement)), 'Tab stays inside')
      await press('.fr-d .acts button', 'What each needs'); await until(p, () => document.querySelector('.cmp-d'), 'the table'); await p.key('Escape'); await until(p, () => document.querySelector('.fr-d'), 'one step back')
      assert.match(await p.run(() => document.activeElement.innerText), /What each needs/)
      await p.key('Escape'); await until(p, () => !document.querySelector('.fr-d'), 'closed'); await wait(300)
      assert.equal(await p.run(() => document.activeElement.innerText), 'Other agents', 'the keyboard is back on the button')
      await until(p, () => getComputedStyle(document.querySelector('.start-in, .dock')).opacity === '1', 'all of it is back')
    }
  })

  await test('a waiting message can go with another agent that is ready', async () => {
    await open('empty&accounts')
    await press('[aria-label^=Model]', ''); await until(p, () => document.querySelector('[data-account=acc-client]'), 'the Client account'); await press('[data-account=acc-client]', ''); await p.key('Escape')
    await until(p, () => document.querySelector('.fr:not([hidden]) .fr-a'), 'not ready'); await asks(); await send('for anyone'); await waits()
    await press('.dock .fr-o', 'Other agents'); await until(p, () => document.querySelector('.fr-d'), 'Other agents'); await press('.fr-d button', 'Send with Claude')
    await started(); const [r] = await asked('task.start'); assert.deepEqual([r.agent, r.account, r.text], ['claude', '', 'for anyone'])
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
    assert.match(await line(), /You’re offline[\s\S]*goes by itself when you’re back/)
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
