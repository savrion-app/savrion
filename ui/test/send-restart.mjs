// A send that got no answer because Savrion restarted in between: nothing that can send it twice. Also a Retry that shows
// one bubble, a failed message that keeps its card when the same words go later, and Search your chats when Search is open.
// Each part runs on its own; the test fails at the end if one of them did.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify
await withEdge(async (p) => {
  await p.size(1366, 820)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.starts = []; window.sent = []; window.reads = 0
    window.heard = r => { if (r.cmd === 'task.send') sent.push(r.args); if (r.cmd === 'chat.read') reads++; if (['task.start', 'task.send', 'task.schedule'].includes(r.cmd)) starts.push(r.cmd) }
  ` })
  const spot = (s, t = '') => `[...document.querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && [e.ariaLabel, e.innerText, e.title].some((x) => (x || '').trim().startsWith(${str(t)})))`
  const press = async (s, t) => { await until(p, spot(s, t), `${s} ${t}`); await p.run(`${spot(s, t)}.click()`) }
  const chat = async (q, title) => {
    await p.open(`?full&still${q}`)
    await until(p, spot('.nav.task', title), title)
    const came = `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && document.querySelector('[data-chat] .row')`
    await press('.nav.task', title); await until(p, came, 'the chat')
    await wait(300)
  }
  const send = async (text) => { await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.type(text); await p.key('Enter') }
  const bubbles = (text) => p.run((text) => [...document.querySelectorAll('[data-chat] .me .bubble')].filter((b) => b.innerText.trim() === text).length, text)
  const started = async (q) => {
    await p.open(`?full&still${q}`)
    await until(p, () => document.activeElement?.matches('.start .box textarea'), 'New task')
    await p.type('Add a dark mode toggle to the settings'); await p.key('Enter')
  }
  const failed = []
  const part = async (name, f) => {
    try { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }
    catch (e) { failed.push(name); p.errors.splice(0); console.log(`NOT ${name}\n    ${String(e.message).split('\n').slice(0, 6).join('\n    ')}`) }
  }

  await part('a message the engine kept before it restarted shows once, without a card', async () => {
    await chat('&restartsaved', 'Where do we round prices?')
    await send('Check the tax rounding too')
    // The answer is lost, the new engine comes back with the message.
    await until(p, () => window.starts.length === 1, 'sent')
    await wait(1500)
    assert.equal(await p.run(() => document.querySelector('.ns')?.innerText ?? ''), '', 'no card')
    assert.equal(await bubbles('Check the tax rounding too'), 1)
  })

  await part('a message that may not have arrived says so, and Retry looks before it sends', async () => {
    await chat('&restartlost', 'Where do we round prices?')
    await send('Check the tax rounding too')
    await until(p, () => document.querySelector('.ns[aria-label]'), 'the card')
    const card = await p.run(() => ({ label: document.querySelector('.ns').ariaLabel, text: document.querySelector('.ns').innerText }))
    assert.equal(card.label, 'Not confirmed as sent'); assert.match(card.text, /Not confirmed as sent/); assert.doesNotMatch(card.text, /didn.t get it/)
    assert.match(card.text, /Retry checks the chat first/)
    await press('.ns .b', 'Retry')
    let most = 0
    for (let i = 0; i < 12; i++) { most = Math.max(most, await bubbles('Check the tax rounding too')); await wait(100) }
    await until(p, () => !document.querySelector('.ns'), 'the card goes')
    assert.equal(most, 1, 'one bubble'); assert.deepEqual(await p.run(() => window.starts), ['task.send', 'task.send'])
  })

  await part('Retry shows one bubble, also when the message comes in before the answer', async () => {
    await chat('&refuseonce&slowreply', 'Where do we round prices?')
    await send('Check the tax rounding too')
    await until(p, () => document.querySelector('.ns')?.innerText.includes('The disk is full'), 'the card')
    await press('.ns .b', 'Retry')
    let most = 0
    for (let i = 0; i < 20; i++) { most = Math.max(most, await bubbles('Check the tax rounding too')); await wait(100) }
    assert.equal(most, 1)
    await until(p, () => !document.querySelector('.ns'), 'the card goes')
  })

  await part('the same words sent again stand in the queue, and the card stays', async () => {
    await chat('&refuseonce', 'Upgrade to Vite 8')
    await until(p, () => document.querySelectorAll('.waits').length === 2, 'two waiting')
    await send('Use pnpm, not npm')
    await until(p, () => document.querySelector('.ns')?.innerText.includes('The disk is full'), 'the card')
    await send('Use pnpm, not npm')
    await until(p, () => window.starts.length === 2, 'sent again')
    await wait(800)
    assert.equal(await p.run(() => document.querySelectorAll('.waits').length), 3)
    assert.ok(await p.run(() => !!document.querySelector('.ns')), 'the card stays')
  })

  await part('a first message the engine kept before it restarted finds its task, and nothing comes back in the box', async () => {
    await started('&restartsaved')
    await until(p, () => document.querySelector('[data-recovered-start] h3'), 'the card')
    await until(p, () => document.querySelector('[data-recovered-start] h3').textContent === 'Your message started a task', 'it started a task')
    assert.equal(await p.run(() => document.querySelector('.start .box textarea')?.value), '')
    assert.deepEqual(await p.run(() => window.starts), ['task.start'])
    // Deleted after that: the card doesn't offer it as if it works.
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.innerText.startsWith('Add a dark mode')).focus()); await p.key('Delete')
    await until(p, () => document.querySelector('[data-recovered-start] h3')?.textContent === 'You deleted this task', 'it says so')
  })

  await part('a first message that may not have arrived is still starting, without Put back', async () => {
    await started('&restartlost')
    await until(p, () => document.querySelector('[data-recovered-start] h3'), 'the card')
    assert.equal(await p.run(() => document.querySelector('[data-recovered-start] h3').textContent), 'Still starting')
    assert.ok(await p.run(() => ![...document.querySelectorAll('[data-recovered-start] button')].some((b) => b.innerText === 'Put back in the box')))
    assert.equal(await p.run(() => document.querySelector('.start .box textarea')?.value), '')
  })

  // "Edit and send again" with its two buttons. The words don't come back in the box, where Enter would send them a second time.
  for (const button of ['Send', 'Send as a new message']) for (const how of ['saved', 'lost']) await part(`a changed message, ${button}, ${how}: never sent twice`, async () => {
    const T = 'Where do we round prices?', words = T + ' And the tax too?', box = () => p.run(() => document.querySelector('.chat .box:not(.waits) textarea').value)
    await chat('&restart' + how, T)
    await p.run(() => document.querySelector('[data-chat] [aria-label^="Edit and send again"]').click()); await until(p, () => document.querySelector('.me-ed .pri:not([aria-disabled=true]):not([disabled])'), 'the field')
    await p.run(() => { const e = document.querySelector('.me-ed textarea'); e.focus(); e.setSelectionRange(e.value.length, e.value.length) }); await p.type(' And the tax too?'); await press('.me-ed button', button)
    await until(p, () => window.starts.length === 1 && !document.querySelector('.me-ed'), 'sent')
    if (how === 'lost') {
      await until(p, () => document.querySelector('.ns')?.ariaLabel === 'Not confirmed as sent', 'the card'); assert.equal(await box(), ''); await press('.ns .b', 'Retry'); await until(p, () => !document.querySelector('.ns') && window.starts.length === 2, 'the card goes')
    } else await wait(1500)
    await wait(300); assert.equal(await box(), ''); assert.equal(await p.run(() => document.querySelector('.ns')?.innerText ?? ''), '', 'no card'); assert.equal(await bubbles(words), 1)
    assert.deepEqual(await p.run(() => window.starts), how === 'lost' ? ['task.send', 'task.send'] : ['task.send'])
  })

  // An engine that knows numbers: one press is one number (once.ts).
  const T = 'Where do we round prices?', W = 'Check the tax rounding too', card = () => p.run(() => document.querySelector('.ns')?.innerText ?? '')
  await part('an older engine gets no number', async () => {
    await chat('', T); await send(W); await until(p, () => window.sent.length === 1, 'sent'); assert.equal(await p.run(() => 'send' in window.sent[0]), false)
  })
  await part('with numbers: Retry sends the same number at once, without a look in the chat', async () => {
    await chat('&once&restartlost', T); await send(W); await until(p, () => document.querySelector('.ns[aria-label]'), 'the card')
    assert.match(await card(), /Not confirmed as sent[\s\S]*Retry can.t send it twice/)
    const reads = await p.run(() => window.reads); await press('.ns .b', 'Retry')
    await until(p, () => window.sent.length === 2, 'again'); assert.equal(await p.run(() => window.reads), reads, 'no look first')
    let most = 0; for (let i = 0; i < 12; i++) { most = Math.max(most, await bubbles(W)); await wait(100) }
    assert.equal(most, 1, 'one bubble'); await until(p, () => !document.querySelector('.ns'), 'the card goes')
    const [a, b] = await p.run(() => window.sent.map((x) => x.send)); assert.match(a, /^[0-7][0-9A-HJKMNP-TV-Z]{25}$/); assert.equal(a, b)
  })
  await part('with numbers: the number stays on the card after the window closes', async () => {
    await chat('&once&restartlost', T); await send(W); await until(p, () => document.querySelector('.ns[aria-label]'), 'the card')
    const first = await p.run(() => window.sent[0].send)
    assert.ok(await p.run((n) => Object.keys(localStorage).some((k) => k.startsWith('notsent:') && localStorage[k].includes(n)), first), 'kept')
  })
  await part('with numbers: a message the engine kept shows once, without a card', async () => {
    await chat('&once&restartsaved', T); await send(W); await until(p, () => window.starts.length === 1, 'sent'); await wait(1500)
    assert.equal(await card(), ''); assert.equal(await bubbles(W), 1)
  })
  await part('with numbers: Edit on the card makes a new one', async () => {
    await chat('&once&restartlost', T); await send(W); await until(p, () => document.querySelector('.ns[aria-label]'), 'the card')
    await press('.ns .b', 'Edit'); await until(p, () => document.querySelector('.chat .box textarea').value === 'Check the tax rounding too', 'in the box')
    await p.run(() => document.querySelector('.chat .box textarea').focus()); await p.key('Enter'); await until(p, () => window.sent.length === 2, 'sent')
    const [a, b] = await p.run(() => window.sent.map((x) => x.send)); assert.ok(a && b && a !== b)
  })
  await part('with numbers: the same words twice are two messages', async () => {
    await chat('&once', 'Upgrade to Vite 8'); await until(p, () => document.querySelectorAll('.waits').length === 2, 'two waiting')
    for (let n = 1; n <= 2; n++) { await send(W); await until(p, `window.sent.length === ${n}`, 'sent'); await wait(700) }
    const all = await p.run(() => window.sent.map((x) => x.send)); assert.equal(new Set(all).size, 2); assert.equal(await bubbles(W), 2)
  })
  for (const button of ['Send', 'Send as a new message']) await part(`with numbers: a changed message, ${button}, keeps its number on Retry`, async () => {
    await chat('&once&restartlost', T); await p.run(() => document.querySelector('[data-chat] [aria-label^="Edit and send again"]').click())
    await until(p, () => document.querySelector('.me-ed .pri:not([aria-disabled=true]):not([disabled])'), 'the field')
    await p.run(() => { const e = document.querySelector('.me-ed textarea'); e.focus(); e.setSelectionRange(e.value.length, e.value.length) }); await p.type(' And the tax too?'); await press('.me-ed button', button)
    await until(p, () => document.querySelector('.ns')?.ariaLabel === 'Not confirmed as sent', 'the card'); await press('.ns .b', 'Retry'); await until(p, () => window.sent.length === 2 && !document.querySelector('.ns'), 'the card goes')
    const [a, b] = await p.run(() => window.sent.map((x) => x.send)); assert.ok(a); assert.equal(a, b)
  })
  await part('with numbers: what has no card asks once more by itself, with the same number', async () => {
    await p.size(1440, 900); await p.open('?full&still&once&restartlost'); await press('.nav.task', 'Fix double charge'); await until(p, () => document.querySelector('.ai-r .b'), 'the changes', 20000)
    await press('.ai-r .b', 'Get a second opinion'); await press('.ai-who .mi', 'Codex'); await until(p, () => document.querySelector('.ai-f'), 'the list', 20000)
    await press('.ai-f .b', 'Fix this'); await until(p, () => window.sent.length === 1, 'sent'); await wait(400); assert.equal(await p.run(() => window.sent.length), 1, 'it waits for the engine')
    await p.run(() => window.restart()); await until(p, () => document.querySelector('.ai-f').innerText.includes('Sent to Claude'), 'sent')
    const [a, b] = await p.run(() => window.sent.map((x) => x.send)); assert.ok(a); assert.equal(a, b); await p.size(1366, 820)
  })

  // Your comments on the changes have no card, so they keep their number themselves, also when the window closes.
  const twoComments = async (q) => {
    await p.size(1440, 900); await p.open('?full&still&once' + q); await press('.nav.task', 'Fix double charge'); await until(p, () => document.querySelectorAll('.review .num').length > 7, 'the changes', 20000)
    for (const [i, words] of [[3, 'Why twice?'], [6, 'One place for the key']]) {
      const [x, y] = await p.run(`(() => { const r = document.querySelectorAll('.review .num')[${i}].getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
      for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: type === 'mouseMoved' ? 'none' : 'left', clickCount: 1 })
      await until(p, () => document.querySelector('.review textarea'), 'the field'); await p.type(words); await p.key('Enter'); await until(p, () => !document.querySelector('.review textarea'), 'written')
    }
  }
  const back = async (n) => { await press('.review .bar .b', 'Send back'); await until(p, `window.sent.length === ${n}`, 'sent') }
  const reviews = () => p.run(() => Object.keys(localStorage).filter((k) => k.startsWith('review:')).map((k) => JSON.parse(localStorage[k])).find((m) => m?.comments.length) ?? null)
  await part('with numbers: comments keep their number when the window closes before the answer', async () => {
    await twoComments('&restartlost'); await back(1)
    const first = await p.run(() => window.sent[0]); assert.equal((await reviews()).sent.send, first.send)
    await p.open('?full&still&once&keep', true); await press('.nav.task', 'Fix double charge'); await until(p, () => document.querySelector('.review .bar'), 'the changes', 20000)
    await back(1); const again = await p.run(() => window.sent[0]); assert.equal(again.send, first.send); assert.equal(again.text, first.text)
    await wait(300); assert.equal(await reviews(), null, 'they went')
  })
  await part('with numbers: a comment you changed since goes with a new number, and the other one with it', async () => {
    await twoComments('&restartlost'); await back(1); const first = await p.run(() => window.sent[0].send)
    await p.run(() => { const k = Object.keys(localStorage).find((k) => k.startsWith('review:')), m = JSON.parse(localStorage[k]); m.comments[0].text = 'Why three times?'; localStorage[k] = JSON.stringify(m) })
    await p.open('?full&still&once&keep', true); await press('.nav.task', 'Fix double charge'); await until(p, () => document.querySelector('.review .bar'), 'the changes', 20000)
    await back(1); const again = await p.run(() => window.sent[0]); assert.ok(again.send && again.send !== first)
    assert.match(again.text, /Why three times\?[\s\S]*One place for the key/)
  })
  await part('with numbers: a comment that may only be answered now goes as it is now', async () => {
    await twoComments('&restartlost'); await back(1); const first = await p.run(() => window.sent[0].send)
    await p.run(() => { const k = Object.keys(localStorage).find((k) => k.startsWith('review:')), m = JSON.parse(localStorage[k]); m.comments[0].fix = false; localStorage[k] = JSON.stringify(m) })
    await p.open('?full&still&once&keep', true); await press('.nav.task', 'Fix double charge'); await until(p, () => document.querySelector('.review .bar'), 'the changes', 20000)
    await back(1); const again = await p.run(() => window.sent[0]); assert.ok(again.send && again.send !== first); assert.match(again.text, /Only answer this/)
  })
  await part('with numbers: when the first message did arrive, only the comment you changed goes', async () => {
    await twoComments('&restartkept'); await back(1); await until(p, () => document.body.innerText.includes('was restarted before this was done'), 'no answer came', 40000)
    await press('.review .comment [role=radio]', 'Answer only')
    // While the chat can't be read nobody knows, so nothing goes and nothing is lost.
    await p.run(() => { const was = window.heard; window.heard = (r) => { if (r.cmd === 'chat.read' && window.unreadable) throw { kind: 'other', text: 'The disk is gone' }; was(r) }; window.unreadable = true })
    await press('.review .bar .b', 'Send back'); await until(p, () => document.body.innerText.includes('couldn’t look whether your comments arrived'), 'it says so')
    assert.equal(await p.run(() => window.sent.length), 1); assert.equal((await reviews()).comments.length, 2)
    await p.run(() => { window.unreadable = false }); await back(2); const [first, second] = await p.run(() => window.sent)
    await until(p, () => document.body.innerText.includes('Your first message had arrived. Only what is new or changed went to Claude now'), 'it says what went')
    assert.match(first.text, /One place for the key/); assert.notEqual(second.send, first.send)
    assert.match(second.text, /Why twice\?[\s\S]*Only answer this/); assert.doesNotMatch(second.text, /One place for the key/)
    await wait(300); assert.equal(await reviews(), null, 'none is left')
  })
  await part('with numbers: when the first message did arrive and you took a comment away, nothing goes', async () => {
    await twoComments('&restartkept'); await back(1); await until(p, () => document.body.innerText.includes('was restarted before this was done'), 'no answer came', 40000)
    await press('.review .comment .b', 'Remove the comment'); await press('.review .bar .b', 'Send back')
    await until(p, () => document.body.innerText.includes('Your first message had arrived, so nothing went now'), 'it says so')
    assert.equal(await p.run(() => window.sent.length), 1); assert.equal(await reviews(), null, 'none is left')
  })
  await part('with numbers: after a no of the engine your comments get a new number', async () => {
    await twoComments('&refuseonce'); await back(1); await until(p, () => document.body.innerText.includes('The disk is full'), 'why'); assert.equal((await reviews()).sent, undefined)
    await wait(300); await back(2); const [x, y] = await p.run(() => window.sent.map((s) => s.send)); assert.ok(x && y && x !== y); await p.size(1366, 820)
  })

  await part('Search your chats fills Search when it is open already', async () => {
    await p.open('?full&still')
    await until(p, () => document.querySelector('.start .box'), 'New task')
    await p.run(() => { localStorage['draft:starting'] = JSON.stringify([{ text: 'Rename the settings page to Preferences everywhere.', files: [] }]) })
    await p.open('?full&still&keep', true)
    await until(p, () => document.querySelector('[data-recovered-start] h3')?.textContent === 'Not confirmed as sent', 'the card')
    await press('button.nav', 'Search')
    await until(p, () => document.querySelector('[role=dialog] input'), 'Search')
    await press('[data-recovered-start] .b', 'Search your chats')
    await until(p, () => document.querySelector('[role=dialog] input')?.value === 'Rename the settings page to Preferences everywhere.', 'the words in Search')
    await p.key('Escape'); await until(p, () => !document.querySelector('[role=dialog] input'), 'closed')
    await press('button.nav', 'Search')
    await until(p, () => document.querySelector('[role=dialog] input'), 'Search again')
    assert.equal(await p.run(() => document.querySelector('[role=dialog] input').value), '', 'nothing left over')
  })

  assert.deepEqual(failed, [])
})
