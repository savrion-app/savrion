// The message box: @ for files, / and the plus for everything else, sending later, your prompts and the memory of the chat.
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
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
    if (t) { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t)
      // A task that just finished opens on its changes, where no message box is. From there this goes to its chat.
      await until(p, `(() => { if (!document.querySelector('h1')?.title.startsWith(${JSON.stringify(t)})) return false; const r = document.querySelector('.review:not(.leaving)'); if (!r) return !document.querySelector('.start') && !!document.querySelector('.chat .box textarea'); [...r.querySelectorAll('.b')].find((b) => b.innerText.trim() === 'Chat')?.click(); return false })()`, `the message box of “${t}”`) }
    else {
      const want = folder ? 'tidepool' : 'No folder', is = `document.querySelector('[aria-label="${folder ? 'Folder: tidepool' : 'Folder: No folder'}"]')`
      if (!(await p.run(`!!${is}`))) { await click('[aria-label^="Folder:"]'); await until(p, `document.querySelector('.menu .mi')`, 'the folders'); await p.run((w) => [...document.querySelectorAll('.menu .mi')].find((b) => b.innerText.startsWith(w)).click(), want); await until(p, is, 'the folder') }
    }
    await p.run(() => document.querySelector('.box textarea').focus())
  }
  // A row is named by what it shows.
  const list = () => p.run(() => [...document.querySelectorAll('.pmt-i')].map((b) => b.innerText.replace(/\s+/g, ' ').trim()))
  const on = () => p.run(() => document.querySelector('.pmt-i.on')?.innerText.replace(/\s+/g, ' ').trim() ?? null), shows = (n = 1) => until(p, `document.querySelectorAll('.pmt-i').length >= ${n}`, 'the list')
  const gone = () => until(p, `!document.querySelector('.pmt')`, 'no list'), type = async (t) => { await p.type(t); await wait(60) }
  const inBox = () => p.run(() => document.activeElement === document.querySelector('.box textarea'))
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}\n${/box.mjs:\d+/.exec(e.stack.split('\n').slice(1).filter((l) => l.includes('box.mjs')).join())?.[0]}`) } }

  for (const [w, where] of [[1440, 'Upgrade to Vite 8'], [520, 'Upgrade to Vite 8'], [1440, '']]) await test(`a file held above words in the box says so ${where ? 'in a chat' : 'for a new task'}, ${w} wide`, async () => {
    await open('?full&still&copies', where); await p.size(w, 900); await type('Look at this and tell me what is wrong'); await wait(300)
    // Where your words stand, and what the row under them says, when all of it fits.
    const now = () => p.run(() => { const r = (s) => { const e = document.querySelector(s).getBoundingClientRect(); return [e.x, e.y, e.width, e.height].map(Math.round).join() }, g = document.querySelector('.box-r > .gap'), t = getComputedStyle(g, '::before').content; return { at: `${r('.box textarea')} ${r('.box-f')} ${r('.box .send')}`, says: t === 'none' ? '' : t.slice(1, -1), fits: g.scrollWidth <= g.clientWidth, hint: document.querySelector('.box textarea').placeholder } })
    const was = await now(); assert.equal(was.says, '')
    await p.run(() => window.holdFiles(300, 300)); await until(p, `document.querySelector('.box.over')`, 'the file above the window'); await wait(200)
    if (process.env.SHOTS) writeFileSync(`${process.env.SHOTS}/hold-${w}${where ? '' : '-new'}.png`, await p.shot())
    assert.deepEqual(await now(), { ...was, says: 'Let go to add the file', hint: 'Let go to add the file' })
    // With an empty box it stands where you type, and only there.
    await p.run(() => window.dropFiles(['C:\\Users\\you\\Desktop\\shot.png'])); await until(p, `!document.querySelector('.box.over') && document.querySelector('.box .chip')`, 'the file in the box'); assert.equal((await now()).says, ''); assert.equal(await box(), 'Look at this and tell me what is wrong')
    await p.run(() => document.querySelector('.box textarea').select()); await p.key('Backspace'); await p.run(() => window.holdFiles(300, 300)); await until(p, `document.querySelector('.box.over')`, 'the file above the window'); assert.equal((await now()).says, '')
  })

  for (const where of ['', 'Upgrade to Vite 8']) await test(`@ finds a file ${where ? 'in a chat' : 'for a new task'}`, async () => {
    await open('?full&still&copies', where); await type('Look at @cal'); await shows()
    assert.match(await on(), /calendar/); const n = (await list()).length
    await p.key('ArrowDown'); assert.equal(await on(), (await list())[1]); await p.key('ArrowUp'); await p.key('ArrowUp'); assert.equal(await on(), (await list())[n - 1], 'it goes round')
    await p.key('ArrowDown'); const first = await p.run(() => document.querySelector('.pmt-i.on').title); await p.key('Enter'); await gone()
    assert.equal(await box(), `Look at @${first} `); assert.ok(await inBox())
    // Nothing was sent, and Ctrl Z gives back what you typed.
    await p.run(() => document.execCommand('undo')); assert.match(await box(), /^Look at @cal?/)
  })
  await test('@ begins with what changed, and what a program made comes last', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('@'); await shows(8); const said = await list(), all = await p.run(() => [...document.querySelectorAll('.pmt-i')].map((b) => b.title)), last = said.findLastIndex((x) => /changed/i.test(x)), other = said.findIndex((x) => !/changed/i.test(x))
    assert.ok(last >= 1 && last < other, said.join(' | ')); assert.ok(all.indexOf('src/') >= 0 && all.indexOf('src/') < all.indexOf('.github/') && all.indexOf('docs/') < all.indexOf('dist/'), all.join(' '))
    await type('dist'); await until(p, `document.querySelector('.pmt-i.on')?.innerText.trim().startsWith('dist/')`, 'dist, when you type it')
  })
  await test('@ in a chat without a folder has its own files, and a way to a folder', async () => {
    await open('?full&still&folder', 'Autumn newsletter'); await type('@'); await shows(4); const all = await list()
    assert.ok(all.some((x) => x.includes('.docx')) && all.some((x) => x.startsWith('prices.pdf You added this before')) && all.at(-1).startsWith('Choose a folder'), all.join(' | '))
    await type('pric'); await until(p, `document.querySelector('.pmt-i.on')?.innerText.trim().startsWith('prices.pdf')`, 'the file'); await p.key('Enter'); await gone()
    assert.equal(await box(), ''); await until(p, `document.querySelector('.box').innerText.includes('prices.pdf')`, 'it goes along again')
    await open('?full&still&copies', '', false); await type('@'); await shows(2); for (let i = 0; i < 4 && !(await on()).startsWith('Choose'); i++) await p.key('ArrowDown')
    await p.key('Enter'); await until(p, `document.querySelector('.menu.projects')`, 'the folders'); assert.equal(await box(), '')
  })
  await test('without a folder, an @ that fits nothing is just a sign', async () => {
    await open('?full&still&copies', '', false); await type('mail jan @cal'); await wait(200); assert.equal(await p.run(() => document.querySelector('.pmt')?.innerText ?? null), null)
    await type(' '); await press('[data-plus]'); await shows(2); assert.ok(!(await list()).some((x) => x.startsWith('Project files')))
  })
  await test('a folder opens with Tab, and a name with a space or an odd sign stays one name', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('@docs'); await shows()
    for (let i = 0; i < 40 && (await p.run(() => document.querySelector('.pmt-i.on')?.title)) !== 'docs/'; i++) await p.key('ArrowDown')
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
  await test('/ opens everything', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/'); await shows(12); const all = await list()
    for (const t of ['Photos and files', 'Project files', 'Plan first', 'Model and effort', 'What it may do', 'Send later', 'Compact', 'Memory of this chat', 'Read the changes', 'New task', 'Your prompts', 'release-notes']) assert.ok(all.some((x) => x.startsWith(t)), `${t} in ${all}`)
    assert.ok(!all.some((x) => x.startsWith('Prompts and skills')), `${all}`)
  })
  await test('the plus opens what you add, and leaves your message as it was', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('Hello there'); await press('[data-plus]'); await shows(5)
    assert.equal(await box(), 'Hello there'); assert.ok(await inBox()); const short = ['Photos and files', 'Project files', 'Plan first', 'Send later', 'Prompts and skills']
    const first = await list(); assert.equal(first.length, 5, `${first}`); short.forEach((t, i) => assert.ok(first[i].startsWith(t), `${t} in ${first}`))
    // The last line has a list of its own, and Esc, its first line and the line itself bring you back.
    const inIt = async () => { await until(p, `document.querySelector('.pmt [role=option], .pmt-i')?.innerText.trim().startsWith('Prompts and skills')`, 'the prompts and skills'); const l = await list(); for (const t of ['Keep this as a prompt', 'release-notes']) assert.ok(l.some((x) => x.startsWith(t)), `${t} in ${l}`); assert.ok(!l.some((x) => x.startsWith('/goal')), 'what cannot work here'); return l }
    await p.key('ArrowUp'); assert.match(await on(), /^Prompts and skills/); await p.key('Enter'); await inIt(); assert.doesNotMatch(await on(), /^Prompts and skills/); assert.ok(await inBox())
    await p.key('Escape'); await until(p, `document.querySelectorAll('.pmt-i').length === 5`, 'back with Esc')
    await p.run(() => [...document.querySelectorAll('.pmt-i')].at(-1).click()); await inIt(); await p.run(() => document.querySelector('.pmt-i').click()); await until(p, `document.querySelectorAll('.pmt-i').length === 5`, 'back with its first line'); assert.ok(await inBox())
    // A letter searches everything, also from in there.
    await p.run(() => [...document.querySelectorAll('.pmt-i')].at(-1).click()); await inIt(); await type('memo'); await until(p, `document.querySelector('.pmt-i')?.innerText.trim().startsWith('Memory of this chat')`, 'everything is searched')
    await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there'); await press('[data-plus]'); await shows(5)
    await press('[data-plus]'); await gone(); assert.equal(await box(), 'Hello there')
    await press('[data-plus]'); await shows(); await type('plan'); assert.match(await on(), /^Plan first/); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there')
    await press('[data-plus]'); await shows(); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there')
    // What fits nothing are words of your message, and those stay.
    await press('[data-plus]'); await shows(); await type(' zebra'); await gone(); await press('[data-plus]'); await shows(); await p.key('Escape'); await gone(); assert.equal(await box(), 'Hello there zebra')
    await p.run(() => document.querySelector('.box textarea').select()); await type('/'); await shows(); await press('[data-plus]'); await gone(); await press('[data-plus]'); await shows(5); await press('[data-plus]'); await gone(); assert.equal(await box(), '/', 'never a second slash')
    await p.run(() => document.querySelector('.box textarea').select()); await type('Hello there')
    await press('[data-plus]'); await shows(); await type('proj'); await p.key('Enter'); await until(p, `document.querySelector('.pmt-p')`, 'the files'); assert.equal(await box(), 'Hello there @')
    await p.key('Escape'); await press('[data-plus]'); await shows(); await press('.panel'); await gone(); assert.equal(await box(), 'Hello there @')
  })
  await test('a command runs at once, and text that only looks like one is sent', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/plan'); await shows(); await p.key('Enter'); await gone(); assert.equal(await box(), '')
    await until(p, `document.querySelector('.box [aria-label$="Setting: Plan first"]')`, 'plan first is on')
    await type('/effort'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.menu.models')`, 'the models'); await p.key('Escape'); await wait(80); assert.ok(await inBox())
    await type('/clear'); await shows(); assert.match(await on(), /^New task/)
    await p.run(() => document.querySelector('.box textarea').select()); await type('/usr/bin is missing'); await wait(60); assert.equal(await p.run(() => document.querySelector('.pmt:not(.leaving)')), null)
    await p.key('Enter'); await until(p, has('/usr/bin is missing'), 'the message')
  })
  await test('a skill goes along in words', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/rel'); await shows(); await p.key('Enter'); await gone(); assert.equal(await box(), 'Use the skill “release-notes”. ')
  })
  await test('the agent’s own commands go first in the message, and some say why they can’t work', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/'); await shows(8); const all = await list()
    assert.ok(all.some((x) => x.startsWith('/init')) && all.some((x) => x.startsWith('/security-review')), `${all}`); assert.equal(all.filter((x) => /^(\/compact|Compact)/.test(x)).length, 1, 'Savrion’s own Compact stands for Claude’s')
    await type('ini'); await shows(); await p.key('Enter'); await gone(); assert.equal(await box(), '/init ')
    await type('for the docs'); await wait(60); assert.equal(await p.run(() => document.querySelector('.pmt')), null, 'its words are no search')
    await p.run(() => document.querySelector('.box textarea').select()); await type('Hello'); await press('[data-plus]'); await shows(); await type('secur'); await p.key('Enter'); await gone(); assert.equal(await box(), '/security-review Hello')
    await p.run(() => document.querySelector('.box textarea').select()); await type('/goal tests pass'); await shows(); assert.match(await on(), /^\/goal Goals need Claude Code’s hooks/); assert.ok(await p.run(() => { const e = document.querySelector('.pmt-i .why'); return e.offsetHeight > 0 && e.scrollWidth <= e.clientWidth }), 'the reason is there in a narrow chat too'); await p.key('Enter'); await gone(); assert.equal(await box(), ''); await until(p, has('Goals need Claude Code’s hooks'), 'the line')
    const codex = await p.run(() => [...document.querySelectorAll('.nav.task')].map((b) => b.title))
    for (const t of codex) { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title === t).click(), t); await wait(150); if (!await p.run(() => /GPT|Codex/i.test(document.querySelector('.box .pick')?.innerText ?? ''))) continue; await p.run(() => document.querySelector('.box textarea').focus()); await type('/vim'); await shows(); assert.match(await on(), /works only in Codex’s own apps/); await p.key('Enter'); await gone(); assert.equal(await box(), ''); await type('/worktree'); await shows(); assert.match(await on(), /In its own copy/); await p.key('Enter'); await gone(); await type('/theme'); await shows(); assert.match(await on(), /^Appearance/, 'what Savrion has itself opens'); return }
    assert.fail('no chat with Codex')
  })
  await test('a command that Savrion does itself does that, and never with a message behind it', async () => {
    // Never waits for the box: in an open chat it is always there, also right after a command.
    const again = async (t) => { try { assert.ok(await p.run(() => { const e = document.querySelector('.box textarea'); e?.focus(); e?.select(); return !!e }), `no message box, on the screen: ${(await p.run(() => document.querySelector('main')?.innerText ?? '')).slice(0, 200)}`); await type(t) } catch (e) { e.message = `before typing “${t}”: ${e.message}`; throw e } }
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/'); await shows(8); assert.ok(!(await list()).some((x) => /^(Rename|Delete|Usage)/.test(x)), 'the whole list stays short')
    await again('/rename'); await shows(); assert.match(await on(), /^Rename/); await p.key('Enter'); await until(p, `document.activeElement?.matches('input.rename')`, 'the name'); await p.key('Escape'); await wait(80)
    await again('/rename Vite, the new one'); await shows(); assert.match(await on(), /Vite, the new one/); await p.key('Enter'); await until(p, `document.querySelector('h1')?.title === 'Vite, the new one'`, 'the new name'); assert.equal(await box(), '')
    await again('/delete the old files'); await wait(150); assert.equal(await p.run(() => document.querySelector('.pmt')), null, 'a message is no command')
    await again(' the old files'); await p.key('Home'); await type('/delete'); await wait(150); assert.ok(!(await p.run(() => document.querySelector('.pmt')?.innerText ?? '')).includes('Delete this chat'), 'with words behind the cursor it is a message too')
    await again('see /delete'); await wait(150); assert.ok(!(await p.run(() => document.querySelector('.pmt')?.innerText ?? '')).includes('Delete this chat'), 'only at the start')
    await again('/review'); await shows(); assert.match(await on(), /changes|^\/review/); assert.ok(!(await list()).some((x) => /^Review/.test(x))); assert.ok((await list()).some((x) => /^Read the changes/.test(x)), `${await list()}`)
    assert.ok(!(await list()).some((x) => /^Get a second opinion/.test(x)), 'no second opinion while the agent still works')
    await open('?full&still&copies', 'Fix double charge')
    await again('/review'); await shows(); assert.ok((await list()).some((x) => /^Read the changes/.test(x)) && (await list()).some((x) => /^Get a second opinion/.test(x)), `once it is done both are found with /review: ${await list()}`)
    for (const [t, says, there] of [['/schedule', /^Automations/, 'Automations'], ['/usage', /^Usage/, 'Usage'], ['/keymap', /^Shortcuts/, 'Shortcuts'], ['/mcp', /^Plugins/, 'Plugins']]) {
      await open('?full&still&copies', 'Upgrade to Vite 8'); await again(t); await shows(); assert.match(await on(), says); await p.key('Enter'); await until(p, `!document.querySelector('.pmt') && [...document.querySelectorAll('h1, h2')].some((e) => e.innerText.startsWith(${JSON.stringify(there)}))`, there)
    }
    await open('?full&still&copies', 'Upgrade to Vite 8'); await again('/archive'); await shows(); assert.match(await on(), /rchive/); await p.key('Enter'); await until(p, has('in the archive'), 'archived')
  })
  await test('Compact is there for Claude and for Codex', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); await type('/compact'); await shows(); await p.key('Enter'); await gone(); await until(p, `[...document.querySelectorAll('.q')].some((q) => q.innerText.includes('/compact'))`, 'it waits for the step')
    const codex = await p.run(() => [...document.querySelectorAll('.nav.task')].map((b) => b.title))
    for (const t of codex) { await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title === t).click(), t); await wait(150); if (!await p.run(() => /GPT|Codex/i.test(document.querySelector('.box .pick')?.innerText ?? ''))) continue; await p.run(() => document.querySelector('.box textarea').focus()); await type('/com'); await wait(150); assert.ok((await list()).some((x) => x.startsWith('Compact'))); return }
    assert.fail('no chat with Codex')
  })
  for (const folder of [true, false]) await test(`schedule a new task ${folder ? 'in a folder' : 'without a folder'}`, async () => {
    await open('?full&still&copies', '', folder)
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r) })
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.key('Enter'); await until(p, `document.querySelector('.pmt-wait')`, 'the chosen time')
    await type('Check the links'); await p.key('Enter')
    await until(p, `document.querySelector('[data-approve-schedule]')`, 'review destination')
    const destination = () => p.run(() => document.querySelector('.schedule-review').innerText)
    assert.match(await destination(), folder ? /tidepool/i : /No folder/)
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.schedule' || r.cmd === 'task.start')), false)
    await click('[data-cancel-schedule]')
    await until(p, `document.querySelector('.start textarea')?.value === 'Check the links' && document.querySelector('.pmt-wait')`, 'cancel keeps the draft')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.schedule' || r.cmd === 'task.start')), false)
    await p.run(() => document.querySelector('.start textarea').focus()); await p.key('Enter')
    await until(p, `document.querySelector('[data-approve-schedule]')`, 'review again')
    assert.match(await destination(), folder ? /tidepool/i : /No folder/)
    await click('[data-approve-schedule]')
    await until(p, `[...document.querySelectorAll('.q.held')].some((q) => q.innerText.includes('Check the links') && q.innerText.includes('Review at'))`, 'the first message waits')
    const sent = await p.run(() => window.sent.filter((r) => ['task.start', 'task.schedule', 'task.send'].includes(r.cmd)))
    assert.deepEqual(sent.map((r) => r.cmd), ['task.schedule'])
    assert.equal(!!sent[0].args.project, folder)
    assert.equal(typeof sent[0].args.account, 'string', 'an explicit account travels with the message')
    assert.equal(sent[0].args.text, 'Check the links')
    assert.ok(sent[0].args.at > Date.now())
    await click('.q.held [aria-label="Cancel"]'); await until(p, `!document.querySelector('.q.held')`, 'the schedule is cancelled')
    assert.equal(await p.run(() => window.sent.filter((r) => r.cmd === 'task.unqueue').length), 1)
    const task = await p.run(() => window.sent.find(r => r.cmd === 'task.unqueue').args.task)
    await click('.side > .nav', 2)
    await until(p, `document.querySelector('[data-part="done"]')`, 'Overview')
    assert.equal(await p.run(id => [...document.querySelectorAll('[data-part="done"] [data-row]')].some(row => row.dataset.row === id), task), false)
  })
  await test('schedule a first message, review it in Overview and send it now', async () => {
    await open('?full&still&copies', '', false)
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r) })
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.key('Enter'); await until(p, `document.querySelector('.pmt-wait')`, 'time')
    await type('Review my article'); await p.key('Enter')
    await until(p, `document.activeElement?.matches('[data-cancel-schedule]')`, 'Cancel has focus')
    await click('[data-approve-schedule]')
    await until(p, `document.querySelector('.q.held')?.innerText.includes('Review my article')`, 'queued')
    await click('.side > .nav', 2)
    await until(p, `document.querySelector('[data-part="scheduled"]')?.innerText.includes('Review my article')`, 'listed under Scheduled')
    await click('[data-part="scheduled"] .ov-more button')
    await until(p, `document.querySelector('.q.held')?.innerText.includes('Review my article')`, 'the same queued message')
    const review = async () => {
      await until(p, `[...document.querySelectorAll('.q.held button:not([aria-disabled])')].some(b => b.innerText === 'Review')`, 'review available')
      await p.run(() => [...document.querySelectorAll('.q.held button')].find((b) => b.innerText === 'Review').click())
      await until(p, `document.activeElement?.matches('[data-cancel-schedule]')`, 'Cancel has focus again')
      assert.equal(await p.run(() => document.querySelector('[data-approve-schedule]').innerText), 'Send now')
      assert.match(await p.run(() => document.querySelector('.schedule-review').innerText), /Review my article/)
    }
    await review()
    await click('[data-cancel-schedule]')
    await until(p, `!document.querySelector('[data-approve-schedule]') && document.querySelector('.q.held')`, 'cancel review keeps the message')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'queue.approve')), false)
    await review()
    await click('[data-approve-schedule]')
    await until(p, `!document.querySelector('.q.held') && [...document.querySelectorAll('.r-me')].some((b) => b.innerText.includes('Review my article'))`, 'sent as the first message')
    const calls = await p.run(() => window.sent.filter(r => ['task.schedule', 'queue.approve', 'queue.hold', 'task.start', 'task.send'].includes(r.cmd)))
    assert.deepEqual(calls.map(r => r.cmd), ['task.schedule', 'queue.approve'])
    assert.ok(calls[1].args.revision)
  })
  await test('a second idle window leaving New task cannot erase a newer scheduled draft', async () => {
    await open('?full&still&copies')
    await p.run(() => {
      const peer = document.createElement('iframe')
      peer.width = '1200'; peer.height = '800'; peer.src = location.href
      document.body.append(peer)
      window.other = peer.contentWindow
    })
    await until(p, `other.document.querySelector('.side > .nav')`, 'another window')
    await p.run(() => other.document.querySelector('.side > .nav').click())
    await until(p, `other.document.querySelector('.start textarea')`, 'another untouched draft')
    await p.run(() => document.querySelector('.start textarea').focus())
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.key('Enter'); await until(p, `document.querySelector('.pmt-wait')`, 'time')
    await type('Keep these words')
    await until(p, `JSON.parse(localStorage['draft:scheduled-new'])?.draft.text === 'Keep these words'`, 'schedule saved')
    const saved = await p.run(() => localStorage['draft:scheduled-new'])
    await p.run(() => other.document.querySelectorAll('.side > .nav')[2].click())
    await until(p, `other.document.querySelector('.ov-line')`, 'the idle window has left the box')
    assert.equal(await p.run(() => localStorage['draft:scheduled-new']), saved)
    await p.run(() => document.querySelector('iframe').remove())
  })
  await test('schedule a new task and keep the draft on failure', async () => {
    await open('?full&still&refuse', '', false)
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.key('Enter'); await until(p, `document.querySelector('.pmt-wait')`, 'time')
    const time = await p.run(() => document.querySelector('.pmt-wait').innerText)
    await type('Write a short summary'); await p.key('Enter')
    await until(p, `document.querySelector('[data-approve-schedule]')`, 'review destination')
    await click('[data-approve-schedule]')
    await until(p, has('The disk is full'), 'save failure')
    await until(p, `document.querySelector('.start textarea')?.value === 'Write a short summary' && document.querySelector('.pmt-wait')`, 'draft and time restored')
    assert.equal(await p.run(() => document.querySelector('.pmt-wait').innerText), time)
    await click('.pmt-wait button'); await until(p, `!document.querySelector('.pmt-wait')`, 'the time can be cleared')
    assert.equal(await box(), 'Write a short summary')
  })
  // Only the demo page sees the clock jump. Its queued message is still waiting for the engine.
  const jump = async (ms) => {
    await p.run((ms) => {
      const now = Date.now() + ms
      window.Date = class extends Date {
        constructor(...args) { super(...(args.length ? args : [now])) }
        static now() { return now }
      }
      window.dispatchEvent(new Event('focus'))
    }, ms)
    await wait(100)
  }
  const clockDraft = async (scene = '?full&still&copies') => {
    await open(scene, '', false)
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r) })
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.key('Enter'); await until(p, `document.querySelector('.pmt-wait')`, 'time')
    await type('Check the clock')
  }
  await test('schedule a draft in a different folder only after reviewing the new destination', async () => {
    await clockDraft()
    await p.key('Enter')
    await until(p, `document.querySelector('.schedule-review')?.innerText.includes('No folder')`, 'first destination')
    await click('[data-cancel-schedule]')
    await until(p, `!document.querySelector('.schedule-review')`, 'review closed')
    await click('[aria-label^="Folder:"]')
    await until(p, `document.querySelector('.menu .mi')`, 'folder menu')
    await p.run(() => [...document.querySelectorAll('.menu .mi')].find(b => b.innerText.startsWith('tidepool')).click())
    await until(p, `document.querySelector('[aria-label="Folder: tidepool"]')`, 'changed folder')
    assert.equal(await box(), 'Check the clock')
    await p.run(() => document.querySelector('.start textarea').focus()); await p.key('Enter')
    await until(p, `/tidepool/i.test(document.querySelector('.schedule-review')?.innerText ?? '')`, 'new destination')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.start' || r.cmd === 'task.schedule')), false)
    await click('[data-approve-schedule]')
    await until(p, `document.querySelector('.q.held')?.innerText.includes('Check the clock')`, 'kept original message')
    const calls = await p.run(() => window.sent.filter(r => ['task.schedule', 'task.start', 'task.send'].includes(r.cmd)))
    assert.deepEqual(calls.map(r => r.cmd), ['task.schedule'])
    assert.ok(calls[0].args.project && calls[0].args.at > Date.now())
  })
  await test('schedule approval cannot send an old draft over newer saved words', async () => {
    await clockDraft()
    await p.key('Enter')
    await until(p, `document.activeElement?.matches('[data-cancel-schedule]')`, 'schedule approval')
    await p.run(() => {
      const saved = JSON.parse(localStorage['draft:scheduled-new'])
      saved.draft.text = 'Another window changed this'
      localStorage['draft:scheduled-new'] = JSON.stringify(saved)
    })
    await click('[data-approve-schedule]')
    await until(p, has('Another window changed this draft. Copy your words before leaving'), 'outdated approval rejected')
    assert.equal(await box(), 'Check the clock')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.start' || r.cmd === 'task.schedule')), false)
    assert.equal(await p.run(() => JSON.parse(localStorage['draft:scheduled-new']).draft.text), 'Another window changed this')
  })
  await test('schedule clock jump leaves an expired draft unsent and asks for a new time', async () => {
    await clockDraft()
    await jump(3_600_001)
    assert.match(await p.run(() => document.querySelector('.pmt-wait').innerText), /time has passed/i)
    await p.key('Enter'); await until(p, has('Choose a new time'), 'no dispatch')
    assert.equal(await box(), 'Check the clock')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.start' || r.cmd === 'task.schedule')), false)
  })
  await test('schedule clock expires during approval and Cancel keeps the draft', async () => {
    await clockDraft()
    await p.key('Enter'); await until(p, `document.activeElement?.matches('[data-cancel-schedule]')`, 'approval')
    await jump(3_600_001)
    assert.match(await p.run(() => document.querySelector('.schedule-review').innerText), /time has passed/i)
    assert.equal(await p.run(() => document.querySelector('[data-approve-schedule]').ariaDisabled), 'true')
    await click('[data-approve-schedule]')
    await click('[data-cancel-schedule]')
    await until(p, `document.querySelector('.start textarea')?.value === 'Check the clock'`, 'saved words')
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.start' || r.cmd === 'task.schedule')), false)
  })
  await test('schedule clock expiry survives reopening a chat instead of silently clearing its time', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8')
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r) })
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.run(() => [...document.querySelectorAll('.pmt-hold .mi')].find(x => x.innerText.includes('In an hour')).click())
    await until(p, `document.querySelector('.pmt-wait')`, 'time')
    await type('Keep the scheduled draft')
    await click('.side > .nav')
    await until(p, `document.querySelector('.start textarea')`, 'chat closed')
    await jump(3_600_001)
    await p.run(() => [...document.querySelectorAll('.nav.task')].find(b => b.title.startsWith('Upgrade to Vite 8')).click())
    await until(p, `document.querySelector('.box textarea')?.value === 'Keep the scheduled draft'`, 'restored draft')
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.key('Enter')
    await wait(150)
    assert.equal(await p.run(() => window.sent.some(r => r.cmd === 'task.send')), false)
    assert.match(await p.run(() => document.querySelector('.pmt-wait')?.innerText ?? ''), /time has passed/i)
    assert.equal(await box(), 'Keep the scheduled draft')
  })
  for (const auto of [false, true]) await test('schedule Overview follows the deadline ' + (auto ? 'automatic' : 'review'), async () => {
    await clockDraft('?empty&still' + (auto ? '&automaticSchedule' : ''))
    await p.key('Enter')
    await until(p, () => document.querySelector('[data-approve-schedule]'), 'confirmation')
    await click('[data-approve-schedule]')
    await until(p, () => document.querySelector('.q.held'), 'queued')
    await click('.side > .nav', 2)
    await until(p, () => document.querySelector('[data-part="scheduled"] .ov-s'), 'scheduled')
    const status = () => p.run(() => {
      const row = document.querySelector('[data-part="scheduled"]')
      return [row.querySelector('.ov-s').innerText, row.querySelector('.ov-mark [aria-label]')?.getAttribute('aria-label'), !!document.querySelector('.ov-calm:not(.leaving)')]
    })
    const before = await status()
    assert.match(before[0], auto ? /^Goes at/ : /^Review at/)
    assert.equal(before[1], 'Scheduled')
    await jump(3_600_001)
    const due = await status()
    assert.match(due[0], auto ? /^Still waiting/ : /^Review needed/)
    assert.equal(due[1], auto ? 'Scheduled' : 'Asks you')
    assert.equal(due[2], auto)
    await jump(-3_600_001)
    assert.deepEqual(await status(), before)
    assert.deepEqual(await p.run(() => window.sent.filter(r => ['task.schedule', 'queue.approve', 'task.start'].includes(r.cmd)).map(r => r.cmd)), ['task.schedule'])
  })
  await test('schedule clock jump shows a due message still waiting in chat and Overview', async () => {
    await clockDraft()
    await p.key('Enter'); await until(p, `document.querySelector('[data-approve-schedule]')`, 'approval')
    await click('[data-approve-schedule]')
    await until(p, `document.querySelector('.q.held .q-when')?.innerText.includes('Review at')`, 'a future time')
    await jump(3_600_001)
    const line = () => p.run(() => document.querySelector('.q.held .q-when').innerText)
    assert.match(await line(), /Review needed/)
    await p.run(() => window.restart())
    await until(p, `document.querySelector('.q.held .q-when')?.innerText.includes('Review needed')`, 'restored queue after reconnect')
    await jump(-3_600_001)
    assert.match(await line(), /Review at/)
    await click('.side > .nav', 2)
    await until(p, `document.querySelector('[data-part="scheduled"] .ov-s')`, 'scheduled')
    await p.run(() => document.querySelector('[data-part="prog"] .ov-n').focus())
    await jump(3_600_001)
    assert.ok(await p.run(() => document.activeElement.matches('[data-part="prog"] .ov-n')), 'deadline keeps keyboard focus on the active task')
    assert.ok(await p.run(() => document.querySelector('[data-part="scheduled"] ~ [data-part="prog"]') !== null), 'review before work in progress')
    assert.match(await p.run(() => document.querySelector('[data-part="scheduled"] .ov-s').innerText), /Review needed/)
    assert.equal(await p.run(() => window.sent.filter(r => ['task.start', 'task.schedule', 'queue.approve', 'queue.hold'].includes(r.cmd)).length), 1)
  })
  await test('an explicit clock time in the same queue survives bulk Send now for a usage limit', async () => {
    await open('?full&still&copies', 'Rewrite the hosting guide')
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r) })
    await type('/later'); await shows(); await p.key('Enter'); await until(p, `document.querySelector('.pmt-hold')`, 'schedule choices')
    await p.run(() => [...document.querySelectorAll('.pmt-hold .mi')].find(x => x.innerText.includes('In an hour')).click())
    await until(p, `document.querySelector('.pmt-wait')`, 'time')
    await type('My personal time'); await p.key('Enter')
    await until(p, `document.querySelector('.q.held')?.innerText.includes('My personal time')`, 'held by personal time')
    const queued = await p.run(() => document.querySelector('.q.held').dataset.q)
    await click('.side > .nav', 2)
    await until(p, `document.querySelector('.ov-hold')`, 'usage line')
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find(b => b.innerText.startsWith('Wait until')).click())
    await until(p, has('2 messages wait'), 'the two ordinary messages wait')
    await until(p, `[...document.querySelectorAll('.ov-hold .b:not([aria-disabled])')].some(b => b.innerText === 'Send them now')`, 'hold was acknowledged')
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find(b => b.innerText === 'Send them now').click())
    await until(p, `window.sent.filter(r => r.cmd === 'queue.hold').length >= 4`, 'release')
    const calls = await p.run(() => window.sent.filter(r => r.cmd === 'queue.hold').map(r => r.args))
    assert.equal(calls.length, 4)
    assert.ok(calls.every(r => r.queued !== queued))
    assert.deepEqual(calls.map(r => r.limit), ['5 hours', '5 hours', null, null])
    assert.deepEqual(calls.slice(2).map(r => r.queued), calls.slice(0, 2).map(r => r.queued))
  })
  await test('bulk hold and release respect the current project filter', async () => {
    await open('?full&still&copies', 'Rewrite the hosting guide')
    await click('.side > .nav', 2)
    const filter = async (name) => {
      await click('.ov-filter .only')
      await until(p, `document.querySelector('.projects .mi')`, 'project menu')
      await p.run((name) => [...document.querySelectorAll('.projects .mi')].find((b) => b.innerText.startsWith(name)).click(), name)
      await until(p, `!document.querySelector('.projects .mi')`, 'filter applied')
    }
    const line = () => p.run(() => document.querySelector('.ov-hold').innerText)
    await until(p, `document.querySelector('.ov-hold .drop')`, 'both projects')
    await filter('tidepool')
    assert.doesNotMatch(await line(), /Wait until/)
    assert.equal(await p.run(() => !!document.querySelector('.ov-hold .drop')), false)
    await filter('docs-site')
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((b) => b.innerText.startsWith('Wait until')).click())
    await until(p, has('Send them now'), 'held in docs')
    await filter('tidepool')
    assert.doesNotMatch(await line(), /Send them now/)
    await filter('docs-site')
    assert.match(await line(), /Send them now/)
  })
  for (const action of ['Send only this', 'Interrupt and send']) await test(`promote a queued message by ID with ${action}`, async () => {
    await open('?full&still&copies', 'Rewrite the hosting guide')
    // The chat still shows an old version. The engine has the edited words.
    await p.run((action) => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t === 'snapshot') {
          window.structuredClone = copy
          const task = result.snapshot.tasks.find(t => t.queue.some(q => q.text.startsWith('Use port 8080')))
          if (action === 'Interrupt and send') task.state = 'working'
          task.queue[0].text = 'Outdated words'
          window.expected = { task: task.id, queued: task.queue[0].id }
        }
        return result
      }
      window.sent = []
      window.heard = r => { if (['task.send', 'task.unqueue', 'queue.promote'].includes(r.cmd)) window.sent.push({ cmd: r.cmd, args: r.args }) }
      window.restart()
    }, action)
    await until(p, has('Outdated words'), 'stale queue')
    const queued = await p.run(() => window.expected.queued)
    await until(p, `document.querySelectorAll('.q[data-q]').length === 2`, 'the queue open')
    await p.run((action) => [...document.querySelectorAll('.q .b')].find(b => b.getAttribute('aria-label') === action).click(), action)
    await until(p, `!document.querySelector('[data-q="${queued}"]')`, 'message left the queue')
    assert.deepEqual(await p.run(() => window.sent), [{ cmd: 'queue.promote', args: await p.run(() => window.expected) }])
    await until(p, `[...document.querySelectorAll('.bubble')].some(b => b.innerText.startsWith('Use port 8080'))`, 'current words sent')
    assert.match(await p.run(() => document.querySelector('.q').innerText), /Then check every link/)
  })
  await test('refusing to promote a message leaves it queued', async () => {
    await open('?full&still&copies&refuse', 'Rewrite the hosting guide')
    const rows = () => p.run(() => [...document.querySelectorAll('.q[data-q]')].map(q => [q.dataset.q, q.innerText]))
    await until(p, `document.querySelectorAll('.q[data-q]').length === 2`, 'the queue open')
    const before = await rows()
    await p.run(() => [...document.querySelectorAll('.q .b')].find(b => b.getAttribute('aria-label') === 'Send only this').click())
    await until(p, has('The disk is full'), 'save failed')
    assert.deepEqual(await rows(), before)
  })
  await test('invalid saved times stay held for individual release', async () => {
    await open('?full&still&copies', 'Rewrite the hosting guide')
    // The styles of Settings come with it, and leave these alone.
    await click('.side-b .nav', -1); await until(p, () => document.querySelector('.set-page'), 'Settings'); await p.key('Escape'); await until(p, () => !document.querySelector('.set-page') && document.querySelector('.q[data-q]'), 'the chat again')
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const result = copy(value, options)
        if (result.t === 'snapshot') {
          window.structuredClone = copy
          const task = result.snapshot.tasks.find(t => t.queue.some(q => q.text.startsWith('Use port 8080')))
          const invalid = ['', 'invalid', '2030-02-31T12:00:00Z', '2030-03-01', '2030-03-01T12:00:00+01:00']
          const valid = ['2030-03-01T12:00:00Z', '2030-03-01T12:00:00.1+00:00', '2030-03-01T12:00:00.123456Z']
          task.queue = [...invalid, ...valid].map((until, i) =>
            ({ ...task.queue[0], id: 'check-' + i, text: 'Message ' + i, until, limit: i <= invalid.length ? '5 hours' : null }))
        }
        return result
      }
      window.restart()
    })
    await until(p, `document.querySelector('[data-q="check-7"]')`, 'restored queue')
    // Many of them fold, so that what the agent says stays in view.
    assert.equal(await p.run(() => [...document.querySelectorAll('.q[data-q]')].filter((q) => !q.closest('.leaving')).length), 3); await click('.q-more'); await until(p, `document.querySelectorAll('.q[data-q]').length === 8`, 'all of them')
    const labels = await p.run(() => [...document.querySelectorAll('.q[data-q]')].map(q => q.querySelector('.q-when')?.innerText))
    assert.deepEqual(labels.slice(0, 5), Array(5).fill('Held · Invalid time'))
    for (const label of labels.slice(5)) assert.match(label, /^Goes at /)
    assert.ok(await p.run(() => !!document.querySelector('[data-q="check-0"] .b[aria-label="Send now"]')), 'Send now on the held message')
    await click('.side > .nav', 2)
    await until(p, `document.querySelector('.ov-hold')`, 'usage line')
    assert.match(await p.run(() => document.querySelector('.ov-hold').innerText), /Send it now/)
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
  await test('the memory: a quiet ring while there is room, and in the / menu', async () => {
    await open('?full&still&copies', 'Upgrade to Vite 8'); assert.equal(await p.run(() => document.querySelector('.mem')?.innerText), '', 'a ring without a number at 24%')
    await press('.box textarea'); await p.type('/memory'); await until(p, has('Memory of this chat'), 'the / menu'); await p.key('Enter'); await until(p, has('Claude sums up the oldest part'), 'the card'); assert.ok(await p.run(() => document.querySelector('.pmt-mem').innerText.includes('48K')))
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
    const of = () => p.run(() => { const e = document.querySelector('.box textarea'); return [document.getElementById(e.getAttribute('aria-activedescendant'))?.innerText, !!document.getElementById(e.getAttribute('aria-controls'))] })
    const a = await of(); await p.key('ArrowDown'); const b = await of(); assert.ok(a[0] && b[0] && a[0] !== b[0] && a[1]); await p.key('Escape'); await gone(); assert.equal(await p.run(() => document.querySelector('.box textarea').hasAttribute('aria-activedescendant')), false)
  })
})
console.log(failed.length ? `${failed.length} went wrong` : 'all good'); process.exit(failed.length ? 1 : 0)
