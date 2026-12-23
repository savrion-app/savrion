// Chats from other programs, what was said in all of them, and Pin, Archive and Later. Needs `npm run demo` first.
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  const text = () => p.run(() => document.body.innerText), has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const by = (s, t) => p.run((s, t) => { const b = [...document.querySelectorAll(s)].find((x) => x.innerText.trim().startsWith(t) || x.getAttribute('aria-label')?.startsWith(t) || x.title?.startsWith(t)); if (!b) throw new Error(`no ${t}`); b.click() }, s, t)
  const side = () => p.run(() => [...document.querySelectorAll('.side-l [data-line]')].map((x) => x.innerText.trim().split('\n')[0]))
  const menu = (t) => p.run((t) => { const b = [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(t)), r = b.getBoundingClientRect(); b.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: r.left + 20, clientY: r.top + 10 })) }, t)
  const open = async (q) => { await p.open('?' + q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the window') }
  const asks = () => p.run(() => { window.asked = []; window.heard = (r) => window.asked.push(r) }), asked = (cmd) => p.run((cmd) => window.asked.filter((r) => r.cmd === cmd).map((r) => r.args), cmd)
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 700)}`) } }

  await test('Send with no agent shows the message as a chat, keeps it, and explains why', async () => {
    await open('empty&noagent'); await until(p, has('isn’t installed yet'), 'no agent')
    await asks(); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('keep this'); await p.key('Enter'); await wait(300)
    await until(p, () => document.querySelector('.chat .r-me .bubble'), 'the waiting chat')
    assert.deepEqual(await asked('task.start'), [])
    assert.equal(await p.run(() => document.querySelector('.chat .r-me .bubble')?.innerText), 'keep this')
    assert.match(await text(), /Your message goes once Claude Code is installed/)
    // It is a chat of its own: New task is empty, and the words are there again when you come back, to read and to change.
    assert.deepEqual(await side(), ['Chats', 'keep this'])
    await p.key('n', { ctrl: true }); await until(p, () => document.querySelector('.start .box textarea'), 'New task'); assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), '')
    await by('.side-l .nav.task', 'keep this'); await until(p, () => document.querySelector('.chat .r-me .bubble')?.innerText === 'keep this', 'the waiting chat again')
    await by('.fr-e button', 'Edit message'); await until(p, () => document.activeElement?.matches('.fr-ed textarea'), 'the editor'); assert.equal(await p.run(() => document.activeElement.value), 'keep this')
    await p.type(' too'); await p.key('Enter'); await until(p, () => document.querySelector('.chat .r-me .bubble:not(.fr-ed)')?.innerText === 'keep this too', 'changed')
    assert.deepEqual(await asked('task.start'), [], 'still nothing went')
  })
  await test('a new user can find the Codex CLI setup from the first screen', async () => {
    await p.size(480, 400)
    await open('empty&noagent'); await until(p, has('isn’t installed yet'), 'no agent')
    await by('.fr-x button', 'Other agents'); await until(p, () => document.querySelector('.fr-d'), 'Other agents')
    assert.match(await text(), /choose Windows/i)
    await by('.fr-d .fr-a button', 'Get Codex')
    assert.deepEqual(await p.run(() => window.opened), ['https://learn.chatgpt.com/docs/codex/cli#getting-started'])
  })
  await test('long project names still leave the first warning in view before import', async () => {
    await p.size(480, 400)
    await open('empty&old&long'); await until(p, has('We found 14 projects'), 'what was found'); await until(p, `document.querySelector('.first-m p')`, 'the choice, a piece of its own (firstrun)')
    assert.ok(await p.run(() => {
      const r = document.querySelector('.first-m p').getBoundingClientRect()
      return r.height > 0 && r.top >= 0 && r.bottom <= innerHeight
    }), 'the warning is in view before Enter can bring chats over')
  })
  await test('the first start says what is there, and one press brings all of it', async () => {
    await open('empty&old'); await until(p, has('We found 14 projects'), 'what was found'); await until(p, `document.querySelector('.first-m p')`, 'the choice')
    assert.match(await text(), /tidepool, coach-app, docs-site and 11 more, with 642 chats[\s\S]*Claude Code[\s\S]*Codex[\s\S]*Savrion only copies/)
    assert.equal(await p.run(() => document.activeElement.innerText), 'Bring them over')
    assert.match(await text(), /Agents can run anything on this computer without asking/)
    await asks(); await p.key('Enter'); await until(p, `document.querySelector('.box textarea')`, 'the box'); await until(p, has('642 chats are here'), 'what came')
    assert.equal((await asked('old.bring')).length, 1); assert.equal((await asked('old.bring'))[0].keys.length, 14)
    assert.equal(await p.run(() => document.querySelector('[aria-label^="Folder:"]').innerText.trim()), 'tidepool', 'the last used project is chosen')
    // They were read over there, so nothing is new, and what is old stands in Earlier.
    assert.equal(await p.run(() => document.querySelectorAll('.nav.task .new').length), 0); await until(p, `!!document.querySelector('[data-line=fold]')`, 'Earlier')
    await p.open('?empty&old&keep', true); await until(p, `document.querySelector('.box textarea')`, 'the box'); assert.ok(!(await text()).includes('We found'), 'it asks once')
  })
  await test('choose with the keyboard, and start empty', async () => {
    await open('empty&old'); await until(p, has('We found 14'), 'found'); await by('.b', 'Choose what'); await until(p, has('14 of 14 chosen'), 'the list')
    await asks(); await p.run(() => document.querySelector('.old-all').focus()); await p.key(' '); await until(p, has('0 of 14 chosen'), 'none'); assert.ok((await text()).includes('Nothing chosen'))
    await p.run(() => [...document.querySelectorAll('.old-p')].find((x) => x.innerText.includes('docs-site')).focus()); await p.key(' '); await until(p, has('Bring 1 project over'), 'one')
    // Choosing a safer setting still works when the window can't save preferences.
    await p.run(() => { Storage.prototype.setItem = () => { throw new DOMException('Full', 'QuotaExceededError') } })
    await by('.first-m button', 'Ask me')
    await by('.b', 'Bring 1 project'); await until(p, has('61 chats are here'), 'they came'); assert.deepEqual((await asked('old.bring')).map((a) => a.keys), [['docs-site']])
    assert.equal((await asked('old.bring'))[0].setting, 'ask_me')
    await until(p, `document.querySelector('.box [aria-label$="Setting: Ask me"]')`, 'the first task respects the choice too')
    await open('empty&old'); await until(p, has('We found 14'), 'found'); await by('.b', 'Start empty'); await until(p, has('What do you want to work on?'), 'the first task')
    for (const q of ['empty', 'empty&oldbad']) { await open(q); await until(p, has('What do you want to work on?'), 'nothing to bring, so no such screen') }
  })
  await test('looking takes long: it says so, and you can go on without it', async () => {
    await open('empty&old&oldslow&speed=0.5'); await until(p, has('Looking for your projects'), 'what it does'); await by('.b', 'Start empty'); await until(p, `document.querySelector('.box textarea')`, 'the box')
    await wait(5500); assert.ok(!(await text()).includes('We found'), 'it doesn’t come back')
  })
  await test('in the settings: numbers, twice brings nothing twice, and a problem in words', async () => {
    await open('full&old&oldslow'); await p.key(',', { ctrl: true }); await until(p, `document.querySelector('.set-page')`, 'the settings'); await by('.side-l .nav', 'General'); await until(p, `document.querySelector('[data-into=old]')`, 'its line'); await p.run(() => document.querySelector('[data-into=old]').click()); await until(p, has('Looking for chats'), 'it looks'); await until(p, has('14 of 14 chosen'), 'the list')
    await p.run(() => document.querySelector('.set-in .set-more summary').click()) // what was left out is one click away
    assert.match(await text(), /Left out: 12 chats where nothing was said, 340 files of subagents, 3 copies of the same chat and 1 file that can’t be read/)
    assert.match(await text(), /Agents can run anything on this computer without asking/)
    await asks(); await p.run(() => { const b = [...document.querySelectorAll('.b.pri')].find((x) => x.innerText.startsWith('Bring 14')); b.click(); b.click() }); await until(p, has('still to copy'), 'the rest comes'); await until(p, `!${has('still to copy')}`, 'done', 15000); await until(p, has('642 already here'), 'all here', 15000)
    assert.equal((await asked('old.bring')).length, 1, 'a second click does nothing'); assert.ok(!await p.run(() => [...document.querySelectorAll('.b.pri')].some((x) => x.innerText.startsWith('Bring'))))
    await open('full&oldbad'); await p.key(',', { ctrl: true }); await until(p, `document.querySelector('.set-page')`, 'the settings'); await by('.side-l .nav', 'General'); await until(p, `document.querySelector('[data-into=old]')`, 'its line'); await p.run(() => document.querySelector('[data-into=old]').click()); await until(p, has('can’t open the folder of Claude Code'), 'why'); await until(p, has('Try again'), 'and a way on')
  })
  await test('a chat that was brought over opens, says where it is from, and goes on', async () => {
    await open('empty&old&speed=20'); await until(p, has('We found 14'), 'found'); await by('.b', 'Bring them over'); await until(p, has('642 chats'), 'here')
    await p.key('k', { ctrl: true }); await until(p, `document.querySelector('.find input')`, 'search'); await p.type('two old plugins'); await until(p, has('Most of the time goes to two old plugins.'), 'the sentence'); await p.key('Enter')
    await until(p, has('You can go on here. The chat in Claude Code stays as it is.'), 'where it is from'); assert.match(await text(), /Why does the build take so long\?/)
    await p.run(() => document.querySelector('.box textarea').focus()); await p.type('And now?'); await p.key('Enter'); await until(p, `!${has('You can go on here.')}`, 'it’s ours now')
  })
  await test('what was said is found, and opens at that place in a long chat', async () => {
    await open('full&many'); await p.key('k', { ctrl: true }); await until(p, `document.querySelector('.find input')`, 'search')
    await p.type('zebra'); await until(p, has('Nothing found for “zebra”'), 'nothing'); assert.ok((await text()).includes('settings and chats')); await p.key('Escape')
    const said = { word: 'question 700', text: 'Question 700: what does part 700 do?' }; await p.key('k', { ctrl: true }); await until(p, `document.querySelector('.find input')`, 'search'); await p.type(said.word); await until(p, `!!document.querySelector('.hit.said')`, 'the sentence'); await p.key('Enter')
    await until(p, `[...document.querySelectorAll('.row')].some((r) => r.innerText.includes(${JSON.stringify(said.text)}) && r.getBoundingClientRect().top > 40 && r.getBoundingClientRect().top < innerHeight - 200)`, 'the message is in view'); assert.ok(await p.run(() => !!document.querySelector('.latest')), 'far from the end')
    await wait(500); assert.ok(await p.run((t) => [...document.querySelectorAll('.row')].some((r) => r.innerText.includes(t) && r.getBoundingClientRect().top > 0 && r.getBoundingClientRect().bottom < innerHeight), said.text), 'and it stays there')
  })
  await test('pin: on top, with the keyboard, and Undo', async () => {
    await open('full'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); assert.ok(!(await side()).includes('Pinned'))
    await menu('Fix broken anchors'); await until(p, `document.querySelector('.menu .mi')`, 'the menu'); await by('.menu .mi', 'Pin'); await until(p, has('“Fix broken anchors” is pinned'), 'said'); await until(p, has('Pinned'), 'on top'); assert.deepEqual((await side()).slice(0, 2), ['Pinned', 'Fix broken anchors'])
    await p.key('z', { ctrl: true }); await until(p, `!${has('Pinned')}`, 'back'); assert.equal((await side()).filter((x) => x === 'Fix broken anchors').length, 1)
    await p.run(() => [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith('Upgrade')).focus()); await p.key('P', { ctrl: true, shift: true }); await until(p, `document.querySelector('[data-line=pins]')`, 'pinned'); assert.equal((await side())[1], 'Upgrade to Vite 8')
    await p.key('P', { ctrl: true, shift: true }); await until(p, `!document.querySelector('[data-line=pins]')`, 'off again')
  })
  await test('task menu: only what a task has, in groups, each item with an icon', async () => {
    await open('full'); await until(p, `document.querySelector('.nav.task')`, 'the tasks')
    const items = () => p.run(() => [...document.querySelector('.menu').children].map((x) => x.tagName === 'HR' ? '|' : x.querySelector('b').innerText))
    await menu('Fix double charge'); await until(p, `document.querySelector('.menu .mi')`, 'the menu'); const changed = await items(); await p.key('Escape')
    assert.ok(changed.includes('Read the changes'), changed.join())
    await menu('Where do we'); await until(p, `document.querySelector('.menu .mi')`, 'the menu'); const plain = await items()
    assert.ok(!plain.includes('Read the changes') && !plain.includes('Make a pull request') && !plain.some((x) => x.startsWith('Open pull request')), plain.join())
    assert.ok(!plain.join().includes('|,|') && plain[0] !== '|' && plain.at(-1) !== '|', 'no empty group')
    assert.deepEqual(plain.slice(-2), ['|', 'Delete'], 'delete alone, last (menus)'); assert.ok(plain.includes('Archive')); assert.ok(plain.includes('Continue in a new chat'))
    assert.equal(await p.run(() => [...document.querySelectorAll('.menu .mi')].filter((b) => !b.querySelector('.i')).length), 0, 'every item has an icon')
    await p.key('Escape')
  })
  // Give the usual and the Work account different limits in the demo snapshot.
  const plans = async () => {
    await open('full&still&accounts')
    await until(p, "document.querySelector('.nav.task')", 'tasks')
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const reply = copy(value, options)
        if (reply.t !== 'snapshot') return reply
        window.structuredClone = copy
        const a = reply.snapshot.agents.find((x) => x.kind === 'claude')
        const reset = (days) => new Date(Date.now() + days * 86_400_000).toISOString()
        a.limits = [{ name: '5 hours', used: 92, resets: reset(1) }]
        a.accounts[0].limits = [{ name: 'Week', used: 83, resets: reset(3) }]
        const labels = ['Work one', 'Work two', 'Personal one', 'Personal two', 'Removed']
        for (const [i, t] of reply.snapshot.tasks.filter((x) => x.agent === 'claude' && !x.deleted && !x.put.archived && !x.put.later).slice(0, labels.length).entries()) {
          t.title = labels[i]
          t.account = i < 2 ? a.accounts[0].id : i === 4 ? 'gone' : ''
        }
        return reply
      }
      window.restart()
    })
    await until(p, has('Work one'), 'tasks with separate plans')
    await asks()
  }
  await test('account reset for a scheduled message', async () => {
    await plans()
    await by('.nav.task', 'Work one')
    await until(p, "document.querySelector('.box textarea') && !document.querySelector('.start .box')", 'open chat')
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type('/later')
    await until(p, "document.querySelector('.pmt-i')?.innerText.includes('Send later')", 'send later')
    await p.key('Enter')
    await until(p, "document.querySelector('.pmt-hold')", 'times')
    const times = await p.run(() => document.querySelector('.pmt-hold').innerText)
    assert.match(times, /When the week limit starts again/)
    assert.doesNotMatch(times, /5 hours/)
    await by('.pmt-hold .mi', 'When the week')
    await until(p, "document.querySelector('.pmt-wait')?.innerText.includes('week limit')", 'held until Work resets')
    await p.type('Check links')
    await p.key('Enter')
    await until(p, 'window.asked.some(r => r.cmd === "task.send")', 'scheduled message')
    assert.equal((await asked('task.send'))[0].limit, 'Week')
  })
  await test('account reset for grouped tasks only applies to one known account', async () => {
    for (const [names, limit] of [
      [['Work one', 'Personal one'], null], [['Removed'], null],
      [['Work one', 'Work two'], 'Week'], [['Personal one', 'Personal two'], '5 hours'],
    ]) {
      await plans()
      await p.run((names) => {
        for (const name of names) [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith(name)).dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true }))
      }, names)
      await until(p, has(names.length + ' selected'), 'selection')
      await p.key('L', { ctrl: true, shift: true })
      await until(p, "document.querySelector('.later-w')", 'put away until')
      assert.equal(await p.run(() => document.querySelector('.dialog.later').innerText.includes('Until Claude starts again')), !!limit, names.join(', '))
      if (limit) {
        await by('.later-w', 'Until Claude')
        await until(p, 'window.asked.filter(r => r.cmd === "task.later").length === 2', 'both requests')
        assert.deepEqual((await asked('task.later')).map((x) => x.later.limit), [limit, limit])
      }
    }
  })
  await test('put away until tomorrow: it leaves every list, and Undo brings it back', async () => {
    await open('full&calm'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); const t = 'Upgrade to Vite 8'
    await menu(t); await by('.menu .mi', 'Put away until'); await until(p, `document.querySelector('.dialog.later')`, 'the window'); assert.equal(await p.run(() => document.activeElement.querySelector('b')?.innerText), 'Until tomorrow')
    await asks(); await p.key('1'); await until(p, `!document.querySelector('.dialog.later')`, 'closed'); await until(p, has(`“${t}” is put away until tomorrow`), 'said')
    // The confirmation can precede the next sidebar render.
    await until(p, `document.querySelector('[data-line=later]')`, 'the Later row'); assert.ok(!(await side()).includes(t)); assert.ok((await side()).includes('Later'))
    const [{ later }] = await asked('task.later'), at = new Date(later.until), d = new Date(); d.setDate(d.getDate() + 1); assert.equal(at.toDateString(), d.toDateString()); assert.equal(at.getHours(), 9)
    await by('.side .nav', 'Overview'); await until(p, has('The next one is back tomorrow at'), 'the overview says it'); assert.ok(!await p.run((t) => [...document.querySelectorAll('.ov-t')].some((x) => x.title === t), t)); await p.key('z', { ctrl: true }); await until(p, `[...document.querySelectorAll('.ov-t')].some((x) => x.title === ${JSON.stringify(t)})`, 'it’s back')
  })
  await test('a day you pick, with only the keyboard', async () => {
    await open('full'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(() => [...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith('Fix double')).focus()); await p.key('L', { ctrl: true, shift: true }); await until(p, `document.querySelector('.dialog.later')`, 'the window')
    await by('.later-w', 'Until a day you pick'); await until(p, `document.activeElement.getAttribute('role') === 'option'`, 'the calendar has the focus'); await asks()
    await p.key('ArrowDown'); await p.key('ArrowRight'); await p.key('PageDown'); const d = new Date(); d.setDate(d.getDate() + 9); const day = d.getDate(); d.setDate(1); d.setMonth(d.getMonth() + 1); d.setDate(Math.min(day, new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate()))
    await p.key('Enter'); await until(p, `!document.querySelector('.dialog.later')`, 'closed'); assert.equal(new Date((await asked('task.later'))[0].later.until).toDateString(), d.toDateString())
  })
  await test('archive stops it, Later shows it, and a message brings it back', async () => {
    await open('full&later&speed=20'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await by('.nav.task', 'Upgrade to Vite 8'); await until(p, `document.querySelector('.box textarea')`, 'the chat')
    await p.key('A', { ctrl: true, shift: true }); await until(p, has('“Upgrade to Vite 8” is in the archive'), 'said'); await until(p, has('Write something and it’s back'), 'above the box'); assert.ok(!(await side()).includes('Upgrade to Vite 8'))
    await by('.side-l .nav', 'Later'); await until(p, `document.querySelector('.dialog.later')`, 'Later'); const rows = await p.run(() => [...document.querySelectorAll('.later-t')].map((x) => x.innerText.replace(/\s+/g, ' ')))
    assert.equal(rows.length, 8); assert.match(rows[0], /Clearer error texts.*When Codex starts again/); assert.ok(rows.findIndex((x) => x.includes('Archived')) > rows.findIndex((x) => x.includes('No date')), 'the archive stands last')
    // The focus goes to the next one, so several can come back after each other.
    await p.run(() => document.querySelector('.later-t .b').focus()); await p.key('Enter'); await until(p, `document.querySelectorAll('.later-t').length === 7`, 'one less'); assert.match(await p.run(() => document.activeElement.getAttribute('aria-label') ?? ''), /^Bring back/)
    await p.key('Escape'); await p.run(() => document.querySelector('.box textarea').focus()); await p.type('Go on'); await p.key('Enter'); await until(p, `[...document.querySelectorAll('.nav.task')].some((x) => x.title.startsWith('Upgrade to Vite 8'))`, 'it’s back')
  })
  await test('several at once, and the palette knows the same words', async () => {
    await open('full'); await until(p, `document.querySelector('.nav.task')`, 'the tasks'); await p.run(() => { const b = [...document.querySelectorAll('.nav.task')]; for (const x of b.slice(0, 3)) x.dispatchEvent(new MouseEvent('click', { bubbles: true, ctrlKey: true })) })
    await until(p, has('3 selected'), 'selected'); await p.key('L', { ctrl: true, shift: true }); await until(p, has('Put away 3 tasks'), 'the window'); await by('.later-w', 'Until you bring it back'); await until(p, has('3 tasks are put away'), 'said'); await until(p, `document.querySelector('[data-line=later]')?.innerText.includes('3')`, 'three of them')
    await p.key('z', { ctrl: true }); await until(p, `!document.querySelector('[data-line=later]')`, 'all back')
    await p.key('k', { ctrl: true }); await until(p, `document.querySelector('.find input')`, 'search'); await p.type('archive'); await until(p, `[...document.querySelectorAll('.hit')].some((x) => x.innerText.includes('Later'))`, 'Later is found')
  })
}).catch((e) => { failed.push(e.message); console.log(e) })
if (failed.length) { console.log(`${failed.length} failed`); process.exit(1) }
