// The message box: @ for files, / and the plus for everything else, sending later, your prompts and the memory of the chat.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const box = () => p.run(() => document.querySelector('.box textarea').value), has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const click = (s, n = 0) => p.run((s, n) => [...document.querySelectorAll(s)].at(n).click(), s, n)
  const press = async (s) => {
    const [x, y] = await p.run((s) => { const r = document.querySelector(s).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, s)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
    await wait(80)
  }
  const open = async (q, t, folder = true) => {
    await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the parts')
    // A page keeps its draft while it closes, so it can't write anything anymore after the emptying.
    await p.run(() => { localStorage.clear(); sessionStorage.clear(); Storage.prototype.setItem = () => {} }); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.box textarea')`, 'the box')
    if (!t && !(await p.run(() => !!document.querySelector('.start .box')))) { await p.run(() => document.querySelector('.side > .nav').click()); await until(p, `document.querySelector('.start .box')`, 'the new task') }
    if (t) { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t); await wait(300) }
    else {
      const want = folder ? 'tidepool' : 'No folder', is = `document.querySelector('[aria-label="${folder ? 'Folder: tidepool' : 'Folder: none'}"]')`
      if (!(await p.run(`!!${is}`))) { await click('[aria-label^="Folder:"]'); await until(p, `document.querySelector('.menu .mi')`, 'the folders'); await p.run((w) => [...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.startsWith(w)).click(), want); await until(p, is, 'the folder') }
    }
    await p.run(() => document.querySelector('.box textarea').focus())
  }
  const list = () => p.run(() => [...document.querySelectorAll('.pmt-i')].map((b) => b.getAttribute('aria-label')))
  const on = () => p.run(() => document.querySelector('.pmt-i.on')?.getAttribute('aria-label') ?? null), shows = (n = 1) => until(p, `document.querySelectorAll('.pmt-i').length >= ${n}`, 'the list')
  const gone = () => until(p, `!document.querySelector('.pmt')`, 'no list'), type = async (t) => { await p.type(t); await wait(60) }
  const inBox = () => p.run(() => document.activeElement === document.querySelector('.box textarea'))
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}\n${/box.mjs:\d+/.exec(e.stack.split('\n').slice(1).filter((l) => l.includes('box.mjs')).join())?.[0]}`) } }

  for (const where of ['', 'Upgrade to Vite 8']) await test(`@ finds a file ${where ? 'in a chat' : 'for a new task'}`, async () => {
    await open('?full&still&copies', where); await type('Look at @cal'); await shows()
    assert.match(await on(), /calendar/); const n = (await list()).length
    await p.key('ArrowDown'); assert.equal(await on(), (await list())[1]); await p.key('ArrowUp'); await p.key('ArrowUp'); assert.equal(await on(), (await list())[n - 1], 'it goes round')
    await p.key('ArrowDown'); const first = (await on()).split(',')[0]; await p.key('Enter'); await gone()
    assert.equal(await box(), `Look at @${first} `); assert.ok(await inBox())
    // Nothing was sent, and Ctrl Z gives back what you typed.
    await p.run(() => document.execCommand('undo')); assert.match(await box(), /^Look at @cal?/)
  })
  await test('@ begins with what changed, and what a program made comes last', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('@'); await shows(8); const said = await list(), all = said.map((x) => x.split(',')[0]), last = said.findLastIndex((x) => /changed/i.test(x)), other = said.findIndex((x) => !/changed/i.test(x))
    assert.ok(last >= 1 && last < other, said.join(' | ')); assert.ok(all.indexOf('src/') >= 0 && all.indexOf('src/') < all.indexOf('.github/') && all.indexOf('docs/') < all.indexOf('dist/'), all.join(' '))
    await type('dist'); await until(p, `document.querySelector('.pmt-i.on')?.getAttribute('aria-label').startsWith('dist/')`, 'dist, when you type it')
  })
  await test('@ in a chat without a folder has its own files, and a way to a folder', async () => {
    await open('?full&still&folder', 'Autumn newsletter'); await type('@'); await shows(4); const all = await list()
    assert.ok(all.some((x) => x.includes('.docx')) && all.some((x) => x.startsWith('prices.pdf, You added this before')) && all.at(-1).startsWith('Choose a folder'), all.join(' | '))
    await type('pric'); await until(p, `document.querySelector('.pmt-i.on')?.getAttribute('aria-label').startsWith('prices.pdf')`, 'the file'); await p.key('Enter'); await gone()
    assert.equal(await box(), ''); await until(p, `document.querySelector('.box').innerText.includes('prices.pdf')`, 'it goes along again')
    await open('?full&still&copies', '', false); await type('@'); await shows(2); for (let i = 0; i < 4 && !(await on()).startsWith('Choose'); i++) await p.key('ArrowDown')
    await p.key('Enter'); await until(p, `document.querySelector('.menu.projects')`, 'the folders'); assert.equal(await box(), '')
  })
  await test('without a folder, an @ that fits nothing is just a sign', async () => {
    await open('?full&still&copies', '', false); await type('mail jan @cal'); await wait(200); assert.equal(await p.run(() => document.querySelector('.pmt')?.innerText ?? null), null)
    await type(' '); await press('[data-plus]'); await shows(4); assert.ok(!(await list()).some((x) => x.startsWith('Project files')))
  })
  await test('a folder opens with Tab, and a name with a space or an odd sign stays one name', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('@docs'); await shows()
    for (let i = 0; i < 40 && !(await on()).startsWith('docs/, folder'); i++) await p.key('ArrowDown')
    await p.key('Tab'); await wait(80); assert.equal(await box(), '@docs/'); await shows(3)
    await type('notes'); await until(p, `document.querySelector('.pmt-i.on')?.title === 'docs/My notes (old).md'`, 'the notes'); await p.key('Enter'); await gone()
    assert.equal(await box(), '@"docs/My notes (old).md" ')
    await type('and @gnp'); await until(p, `document.querySelector('.pmt-i.on')?.title.includes('gnp')`, 'the odd one')
    assert.match(await on(), /\[U\+202E\]/, 'a sign that turns the text around is shown'); await p.key('Enter'); await gone()
    assert.equal(await box(), '@"docs/My notes (old).md" and @"docs/a\\u202egnp.exe" ')
    await type('@say'); await until(p, `document.querySelector('.pmt-i.on')?.title.includes('"hi"')`, 'the quotes'); await p.key('Enter'); await gone()
    assert.ok((await box()).endsWith('@"docs/say \\"hi\\" now.md" '))
  })
  await test('Esc closes only the list, and it stays closed for that word', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('see @cal'); await shows(); await p.key('Escape'); await gone()
    assert.equal(await box(), 'see @cal'); await type('e'); await wait(150); assert.equal(await p.run(() => document.querySelector('.pmt')), null)
    assert.ok(await p.run(() => !!document.querySelector('.esc')), 'the agent still works')
    await type(' @day'); await wait(100); await type(' '); await gone()
    // An address isn't a file, and neither is what you type with an input method until it's done.
    await type('jan@cal'); await wait(150); assert.equal(await p.run(() => document.querySelector('.pmt')?.innerText ?? null), null)
  })
  await test('an input method keeps its own Enter and arrows', async () => {
    await open('?full&still&copies'); await type('@cal'); await shows(); const was = await on()
    await p.run(() => { for (const key of ['ArrowDown', 'Enter']) document.querySelector('.box textarea').dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, isComposing: true })) })
    await wait(60); assert.equal(await on(), was); assert.equal(await box(), '@cal')
  })
  await test('nothing found and a broken list say so, and Enter still sends', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('ask @zzqqxx'); await until(p, has('No file or folder with “zzqqxx”'), 'the words'); await p.key('Enter'); await until(p, `document.querySelector('.box textarea').value === ''`, 'sent')
    await open('?full&still&copies&refuse', 'Upgrade to Vite 8'); await type('@c'); await until(p, has('can’t read the names'), 'the problem')
  })
  await test('the plus opens everything, and leaves your message as it was', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('Hello there'); await press('[data-plus]'); await shows(8)
    assert.equal(await box(), 'Hello there'); assert.ok(await inBox()); const all = await list()
    for (const t of ['Photos and files', 'Project files', 'Plan first', 'Model and effort', 'What it may do', 'Send later', 'Compact', 'Memory of this chat', 'Review', 'New task', 'Keep this as a prompt', 'release-notes']) assert.ok(all.some((x) => x.startsWith(t)), `${t} in ${all}`)
    await press('[data-plus]'); await gone(); assert.equal(await box(), 'Hello there')
    await press('[data-plus]'); await shows(); await type('plan'); assert.match(await on(), /^Plan first/); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there')
    await press('[data-plus]'); await shows(); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there')
    // What fits nothing are words of your message, and those stay.
    await press('[data-plus]'); await shows(); await type(' zebra'); await gone(); await press('[data-plus]'); await shows(); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there zebra')
    await p.run(() => document.querySelector('.box textarea').select()); await type('/'); await shows(); await press('[data-plus]'); await gone(); await press('[data-plus]'); await shows(8); await press('[data-plus]'); await gone(); assert.equal(await box(), '/', 'never a second slash')
    await p.run(() => document.querySelector('.box textarea').select()); await type('Hello there')
    await press('[data-plus]'); await shows(); await type('proj'); await p.key('Enter'); await until(p, `document.querySelector('.pmt-p')`, 'the files'); assert.equal(await box(), 'Hello there @')
    await p.key('Escape'); await press('[data-plus]'); await shows(); await press('.panel'); await gone(); assert.equal(await box(), 'Hello there @')
  })
  await test('a command runs at once, and text that only looks like one is sent', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/plan'); await shows(); await p.key('Enter'); await gone(); assert.equal(await box(), '')
    await until(p, `[...document.querySelectorAll('.box .pick')].some((b) => b.innerText.includes('Plan first'))`, 'plan first is on')
    await type('/effort'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.menu.models')`, 'the models'); await p.key('Escape'); await wait(80); assert.ok(await inBox())
    await type('/clear'); await shows(); assert.match(await on(), /^New task/)
    await p.run(() => document.querySelector('.box textarea').select()); await type('/usr/bin is missing'); await wait(60); assert.equal(await p.run(() => document.querySelector('.pmt')), null)
    await p.key('Enter'); await until(p, has('/usr/bin is missing'), 'the message')
  })
  await test('a skill goes along in words', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/rel'); await shows(); await p.key('Enter'); await gone(); assert.equal(await box(), 'Use the skill “release-notes”. ')
  })
  await test('Compact is there for Claude and for Codex', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/compact'); await shows(); await p.key('Enter'); await gone(); await until(p, `[...document.querySelectorAll('.q')].some((q) => q.innerText.includes('/compact'))`, 'it waits for the step')
    const codex = await p.run(() => [...document.querySelectorAll('.nav.task')].map((b) => b.title))
    for (const t of codex) { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title === t).click(), t); await wait(150); if (!await p.run(() => /GPT|Codex/i.test(document.querySelector('.box .pick')?.innerText ?? ''))) continue; await p.run(() => document.querySelector('.box textarea').focus()); await type('/com'); await wait(150); assert.ok((await list()).some((x) => x.startsWith('Compact'))); return }
    assert.fail('no chat with Codex')
  })
  await test('a message waits for its time', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'the times')
    await p.key('Enter'); await until(p, has('Goes at'), 'the words'); assert.ok(await inBox())
    await type('Check the links'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.q')].some((q) => q.innerText.includes('Check the links') && q.innerText.includes('Goes at'))`, 'it waits'); assert.equal(await p.run(() => document.querySelector('.pmt-wait')), null)
  })
  await test('your own prompts are kept, found and changed', async () => {
    await open('?full&still&copies'); await type('Write the tests first.'); await press('[data-plus]'); await shows(); await type('keep'); await p.key('Enter'); await until(p, has('Kept as'), 'kept'); await gone(); assert.equal(await box(), 'Write the tests first.')
    // Also when you choose with the mouse and typed nothing: the list closes.
    await press('[data-plus]'); await shows(); await p.run(() => [...document.querySelectorAll('.pmt-i')].find((b) => b.innerText.startsWith('Plan first')).click()); await gone(); assert.equal(await box(), 'Write the tests first.'); assert.ok(await inBox())
    await p.run(() => document.querySelector('.box textarea').select()); await type('/write'); await shows(); assert.match(await on(), /^Write the tests first/); await p.key('Enter'); await gone(); assert.equal(await box(), 'Write the tests first.')
    await p.run(() => document.querySelector('.box textarea').select()); await type('/your'); await p.key('Enter'); await until(p, `document.querySelector('.saved')`, 'your prompts')
    await click('.saved [aria-label^="Delete"]'); await until(p, has('You have none yet'), 'empty'); await p.run(() => [...document.querySelectorAll('.toast button')].findLast((b) => b.innerText.startsWith('Undo')).click()); await until(p, `document.querySelectorAll('.saved-l input').length === 1`, 'back')
    await p.key('Escape'); await until(p, `!document.querySelector('.saved')`, 'closed')
  })
  await test('the ring tells about the memory', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await press('.mem'); await until(p, has('Claude sums up the oldest part'), 'the card'); assert.ok(await p.run(() => document.querySelector('.pmt-mem').innerText.includes('48K')))
    await press('.mem'); await until(p, `!document.querySelector('.pmt-mem')`, 'closed by the ring too')
  })
  await test('the list stays in the window, also a small one, and in the large box', async () => {
    for (const [w, h] of [[1440, 900], [1440, 400], [700, 500], [420, 560]]) for (const t of ['', 'Upgrade to Vite 8']) {
      await p.size(1440, 900); await open('?full&still&copies', t); await p.size(w, h); await wait(150); await type('/'); await shows()
      const r = await p.run(() => { const r = document.querySelector('.pmt').getBoundingClientRect(); return [r.left, r.top, innerWidth - r.right, innerHeight - r.bottom, r.height] })
      assert.ok(r.slice(0, 4).every((x) => x >= -1) && r[4] >= 60, `${w}x${h} ${t}: ${r}`)
    }
    await p.size(1440, 900); await open('?full&still&copies'); await type('line\n'.repeat(14)); await click('[aria-label="Write in a larger box"]'); await wait(200); await type('@cal'); await shows(); await p.key('Enter'); await gone(); assert.match(await box(), /calendar/i)
  })
  await test('a screen reader hears which line is chosen', async () => {
    await open('?full&still&copies'); await type('@cal'); await shows(2)
    const of = () => p.run(() => { const e = document.querySelector('.box textarea'); return [document.getElementById(e.getAttribute('aria-activedescendant'))?.getAttribute('aria-label'), !!document.getElementById(e.getAttribute('aria-controls'))] })
    const a = await of(); await p.key('ArrowDown'); const b = await of(); assert.ok(a[0] && b[0] && a[0] !== b[0] && a[1]); await p.key('Escape'); await gone(); assert.equal(await p.run(() => document.querySelector('.box textarea').hasAttribute('aria-activedescendant')), false)
  })
})
console.log(failed.length ? `${failed.length} went wrong` : 'all good'); process.exit(failed.length ? 1 : 0)
