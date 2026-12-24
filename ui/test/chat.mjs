// What people do all day in a chat and what may never go wrong there. Every block is a mistake somebody found once.
import assert from 'node:assert/strict'
import { late, till, until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], failed = []
await withEdge(async (p) => {
  // SLOW=4 runs it on a CPU four times slower, to find tests that wait on time instead of on what they expect.
  if (process.env.SLOW) await p.cdp('Emulation.setCPUThrottlingRate', { rate: +process.env.SLOW })
  const text = () => p.run(() => document.body.innerText), has = (t) => `document.body.innerText.includes(${JSON.stringify(t)})`
  const box = () => p.run(() => document.querySelector('.box textarea').value), inBox = () => p.run(() => document.activeElement === document.querySelector('.box textarea'))
  const click = (s, n = 0) => p.run((s, n) => [...document.querySelectorAll(s)].at(n).click(), s, n)
  /// A real press with the mouse, because that also moves the focus.
  const press = async (s, n = 0) => {
    // Some menus load when they open.
    await until(p, `[...document.querySelectorAll(${JSON.stringify(s)})].at(${n})`, s)
    const [x, y] = await p.run((s, n) => { const r = [...document.querySelectorAll(s)].at(n).getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] }, s, n)
    for (const type of ['mouseMoved', 'mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1 })
    await wait(80)
  }
  const task = async (t) => { await until(p, `document.querySelector('.nav.task')`, 'the sidebar'); await p.run((t) => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith(t)).click(), t)
    // On a busy computer the chat comes later than any fixed wait. A card only takes a press after 600 ms.
    await until(p, `document.documentElement.dataset.parts !== undefined && document.querySelector('.row[data-i], .review, .dock')`, 'the chat', 20_000); await wait(250) }
  // Until the sidebar and the box are there: a fixed wait alone was once too short.
  const open = async (q, t) => { const from = Date.now(); await p.open(q); await until(p, `document.documentElement.dataset.parts !== undefined`, 'the window'); late(from, `the load of ${q}`); await wait(250); if (t) { await task(t); await wait(450) } }
  const paste = (o) => p.run(({ text, picture }) => {
    const d = new DataTransfer()
    if (text) d.setData('text/plain', text)
    if (picture) d.items.add(new File([Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAoAAAAKCAYAAACNMs+9AAAAFUlEQVR42mNk+M9Qz0AEYBxVSF+FAAhKDveksOjmAAAAAElFTkSuQmCC'), (c) => c.charCodeAt(0))], 'image.png', { type: 'image/png' }))
    document.querySelector('.box textarea').dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))
  }, o)
  const copied = () => p.run(() => { const d = new DataTransfer(); document.activeElement.dispatchEvent(new ClipboardEvent('copy', { clipboardData: d, bubbles: true, cancelable: true })); return d.getData('text/plain') })
  const test = async (name, f) => { if (only && !name.includes(only)) return; await p.size(1440, 900); p.errors.length = 0; try { await f(); assert.deepEqual(p.errors, []); console.log('ok   ' + name) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.message.slice(0, 500)}\n${/chat.mjs:\d+/.exec(e.stack.split('\n').slice(1).filter((l) => l.includes('chat.mjs')).join())?.[0]}`) } }

  await test('the chat stays open when a follow-up reaches the top of the drawn rows', async () => {
    await p.size(1440, 1600); await open('?many&still')
    // The next messages arrived while the agent was still working. No end-of-turn line before them.
    await p.run(() => {
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const reply = copy(value, options), ok = reply?.result?.ok
        if (ok?.is === 'events') ok.events = ok.events.filter((e) => e.type !== 'turn.done')
        return reply
      }
    })
    await task('Ten thousand'); await until(p, "document.querySelector('.row.after-say.r-me')", 'a follow-up')
    // Keep the 600 px above the view just inside a message. The old first-child padding
    // shortened it by 12 px, mounting and unmounting the previous row until React stopped.
    const [height, index] = await p.run(() => {
      const b = document.querySelector('[data-chat]'), bottom = b.getBoundingClientRect().bottom
      const [distance, index] = [...b.querySelectorAll('.r-me:not(:first-child)')].map((e) => [bottom - e.getBoundingClientRect().top, e.dataset.i]).find(([d]) => d > 980 && d < b.clientHeight + 585)
      return [Math.round(innerHeight - b.clientHeight + distance - 606), index]
    })
    assert.ok(height > 0); await p.size(1440, height)
    await until(p, `document.querySelector('.rows > .r-me:first-child[data-i="${index}"], .broke')`, 'the new top row')
    assert.ok(await p.run(() => !!document.querySelector('.chat .box textarea')), await text())
  })

  await test('you see a whole change before you can allow it', async () => {
    const card = () => p.run(() => ({ text: document.querySelector('.cmd').textContent, more: document.querySelector('.unseen')?.innerText, off: document.querySelector('.card > .acts .b').innerText.startsWith('Read the rest first') }))
    await open('?full&still', 'Change the rules'); let a = await card(); assert.match(a.text, /payments\/rules.ts[\s\S]*"payments\/tests"/); assert.equal(a.off, false); assert.ok(!a.text.includes('Outside'))
    for (const [w, h] of [[1440, 900], [480, 400]]) {
      await p.size(w, h); await open('?odd&still');
      if (w === 480) {
        await until(p, "document.querySelector('.show-side')", 'the sidebar button')
        await click('.show-side')
      }
      await task('Change the rules'); await wait(500)
      a = await card(); assert.match(a.text, /^Outside the project\s*C:\\Users\\you\\other-project\\start.ts[\s\S]*?Goes on in the background\./); assert.match(a.more, /^\d{3} more lines$/); assert.equal(a.off, true)
      await p.key('1', { alt: true }); await wait(700); await p.key('1', { alt: true }); await wait(200); assert.ok((await card()).more, 'not allowed halfway')
      await p.run(() => { for (const e of document.querySelectorAll('.card-b, .dock')) e.scrollTop = 1e6 }); await wait(250); await p.run(() => { for (const e of document.querySelectorAll('.card-b, .dock')) e.scrollTop = 1e6 }); await wait(250)
      a = await card(); assert.equal(a.more, undefined); assert.equal(a.off, false); assert.match(a.text, /rmSync/)
      await wait(600); await p.key('1', { alt: true }); await until(p, `!document.querySelector('.cmd')`, 'allowed after all')
    }
  })
  await test('an edit of several files is one question, and one answer after you saw them all', async () => {
    const card = () => p.run(() => ({ text: document.querySelector('.cmd').textContent, names: [...document.querySelectorAll('.wfs button')].map((b) => b.innerText.replace(/\s+/g, ' ')), more: document.querySelector('.unseen')?.innerText, cards: document.querySelectorAll('.card').length, title: document.querySelector('.card h2').innerText }))
    for (const [w, h] of [[1440, 900], [480, 400]]) {
      await p.size(w, h); await open('?full&still&edits&far');
      if (w === 480) {
        await until(p, "document.querySelector('.show-side')", 'the sidebar button')
        await click('.show-side')
      }
      await task('Make a small'); await wait(500)
      let a = await card(); assert.equal(a.cards, 1); assert.match(a.title, /4 files/); assert.deepEqual(a.names.map((n) => n.split(' ')[0]), ['index.html', 'style.css', 'clock.js', 'C:\\Users\\you\\other-project\\start.ts']); assert.match(a.more, /more line/)
      await p.key('1', { alt: true }); await wait(700); assert.ok((await card()).title, 'not allowed before the end')
      // A name goes to its file. That alone isn't all of it yet.
      await p.run(() => [...document.querySelectorAll('.wfs button')].at(1).click()); await wait(200); assert.match((await card()).text, /nth-child\(39\)[\s\S]*setInterval\(tick, 1000\)[\s\S]*Outside the project[\s\S]*new/)
      for (let i = 0; i < 20 && (i < 2 || (await card()).more); i++) { await p.run(() => { for (const e of document.querySelectorAll('.cmd, .card-b, .dock')) e.scrollTop = 1e6 }); await wait(250) }
      assert.equal((await card()).more, undefined); await wait(600); await p.key('1', { alt: true }); await until(p, `!document.querySelector('.cmd')`, 'allowed'); await until(p, has('Allow: '), 'the line in the chat')
    }
    const t = await text(); assert.match(t, /Allow: .*index\.html, .*style\.css, clock\/clock\.js and/)
  })
  await test('a command that writes files is named in plain words, and what was given up never looks done', async () => {
    await open('?full&still&edits', 'Make a small'); await p.run(() => document.querySelector('.sum').click()); await wait(250)
    const t = await text(); assert.match(t, /Writes index\.html and style\.css/); assert.match(t, /Runs 3 lines: \$a = Get-ChildItem/); assert.match(t, /Didn’t change old\/clock\.html/); assert.match(t, /1 not done/); assert.ok(!/<!doctype html>/.test(t) && !/Changed old/.test(t), t)
    await p.run(() => [...document.querySelectorAll('.step > .line')].find((b) => b.innerText.includes('Writes index.html')).click()); await wait(200); assert.match(await text(), /<!doctype html>[\s\S]*font-size: 4rem/)
    await p.run(() => [...document.querySelectorAll('.step > .line')].find((b) => b.innerText.includes('Didn’t change')).click()); await wait(200); assert.match(await text(), /Codex gave this up before there was an answer/)
  })
  await test('what Claude says it does stands above the box while it works', async () => {
    const said = () => p.run(() => document.querySelector('.busy')?.innerText ?? '')
    await open('?full&still&notes', 'Upgrade to Vite'); await wait(300); assert.match(await said(), /^The config now has the new target\. Building the page/)
    // Once, and not in the chat itself: there it stays folded.
    assert.equal(((await text()).match(/Building the page to see/g) ?? []).length, 1)
    await open('?full&still', 'Upgrade to Vite'); await wait(300); assert.ok(!/Building the page/.test(await said()))
  })
  await test('a form of a tool asks its parts one by one, and no is no to all of it', async () => {
    const pick = (said) => p.run((s) => [...document.querySelectorAll('.card .answer, .card .acts .b')].find((b) => b.innerText.startsWith(s)).click(), said), left = () => p.run(() => document.querySelector('.card')?.innerText ?? '')
    await open('?full&still&form', 'Report the broken'); await until(p, `document.querySelector('.card .answers')`, 'the card'); await wait(700); let a = await left(); assert.match(a, /Which list\?[\s\S]*1 of 3[\s\S]*The tool “bug-tracker” asks this/)
    await pick('App'); await wait(700); assert.match(await left(), /Labels[\s\S]*2 of 3/)
    await pick('bug'); await wait(100); assert.match(await left(), /Choose this one/)
    // Empty goes on at once, also where more than one can be chosen.
    await pick('Leave this empty'); await wait(700); assert.match(await left(), /How many people[\s\S]*3 of 3/)
    await p.type('12'); await p.key('Enter'); await until(p, has('App. Leave this empty. 12'), 'the answers in the chat')
    assert.ok(!(await p.run(() => [...document.querySelectorAll('.b')].some((b) => b.innerText.startsWith('Undo')))), 'the tool has the answer already')
    await open('?full&still&form', 'Report the broken'); await until(p, `document.querySelector('.card .answers')`, 'the card'); await wait(700); await pick('Don’t answer'); await until(p, `!document.querySelector('.card .answers')`, 'all parts closed')
    assert.equal(((await text()).match(/Don’t answer/g) ?? []).length, 1)
    // Nothing opens before you said so, and you saw the whole address.
    await open('?full&still&form&page', 'Report the broken'); await until(p, `document.querySelector('.card .answers')`, 'the card'); await wait(700); assert.match(await left(), /https:\/\/tracker\.example\.com\/sign-in\?from=savrion&next=%2Fprojects%2Fcoach%2Fnew/)
    assert.equal(await p.run(() => (window.opened ?? []).length), 0); await pick('Open the page'); await until(p, has('Open the page'), 'the line')
    assert.deepEqual(await p.run(() => window.opened), ['https://tracker.example.com/sign-in?from=savrion&next=%2Fprojects%2Fcoach%2Fnew'])
  })
  await test('progress and activity stay separate and the composer stays anchored after answering', async () => {
    await p.size(1030, 660)
    await p.open('?empty&copies&speed=2')
    await until(p, 'document.documentElement.dataset.parts !== undefined && document.querySelector(".box textarea")', 'start')
    await p.run(() => dropFolder('C:\\Projects\\tidepool'))
    await until(p, 'document.querySelector(\'[aria-label="Folder: tidepool"]\')', 'folder')
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type('Fix double charges on retry.')
    await p.key('Enter')
    await until(p, 'document.querySelector(".card .answer")', 'question')
    await wait(750)
    await p.key('2', { alt: true })
    await until(p, has('2 of 2'), 'second part')
    await wait(750)
    await p.key('1', { alt: true })
    await until(p, has('Choose this one'), 'answer selected')
    await p.key('Enter')
    await until(p, 'document.querySelector(".dock .todo + .busy:not(:empty)") && !document.querySelector(".dock .card")', 'work resumes')
    const gaps = await p.run(() => {
      const bounds = (s) => document.querySelector('.dock ' + s).getBoundingClientRect()
      return {
        activity: bounds('.busy').top - bounds('.todo').bottom,
        // The box, and the quiet line under it, stand at the bottom.
        bottom: document.querySelector('.dock').getBoundingClientRect().bottom - (document.querySelector('.dock .box-u') ?? document.querySelector('.dock .box')).getBoundingClientRect().bottom,
      }
    })
    assert.ok(gaps.activity >= 0 && gaps.bottom <= 24, JSON.stringify(gaps))
  })
  await test('small chat keeps Send in reach with two queued messages, a long draft and files', async () => {
    await open('?full&still&notes&long', 'Upgrade to Vite')
    await p.size(480, 400)
    await until(p, "document.documentElement.dataset.w === 'narrow' && !document.querySelector('.side .nav.task')", 'the narrow chat layout')
    await until(p, 'document.querySelectorAll("[data-chat] .q[data-q]").length === 2 && document.querySelector(".busy.said")', 'both waiting messages, and activity')
    await p.run(() => document.querySelector('.box textarea').focus())
    await p.type('Line of the draft.\n'.repeat(10))
    await p.run(() => dropFiles(['C:\\Users\\sam\\a.docx', 'C:\\Users\\sam\\b.pdf']))
    await until(p, 'document.querySelectorAll(".box .chip").length === 2', 'attachments')
    const layout = await p.run(() => {
      const rect = (s) => document.querySelector(s).getBoundingClientRect()
      const send = rect('.box .send')
      return { bottom: innerHeight - send.bottom, history: rect('[data-chat]').height, hit: !!document.elementFromPoint(send.x + send.width / 2, send.y + send.height / 2)?.closest('.send') }
    })
    assert.ok(layout.bottom >= 0 && layout.hit && layout.history > 0, JSON.stringify(layout))
  })
  await test('small chat shows Undo as soon as the question goes away', async () => {
    await open('?full&still&long', 'Try the mig')
    await p.size(480, 400)
    await until(p, 'document.querySelector(".card .acts")?.innerText.includes("Allow")', 'permission'); await wait(800)
    await p.key('1', { alt: true })
    await until(p, '[...document.querySelectorAll(".b")].some((b) => b.innerText.startsWith("Undo"))', 'the answer')
    const visible = await p.run(async () => {
      // Check the space immediately, then hit-test after the answer glides into place.
      if (!document.querySelector('[data-chat]').clientHeight) return false
      await new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve)))
      const undo = [...document.querySelectorAll('.b')].find((b) => b.innerText.startsWith('Undo'))
      await Promise.allSettled(undo.closest('.rows').getAnimations().map((a) => a.finished))
      const r = undo.getBoundingClientRect()
      return undo.contains(document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2))
    })
    assert.ok(visible, 'Undo is visible and can be clicked')
  })
  await test('text from before a question is never its answer', async () => {
    await p.open('?empty&copies&speed=3'); await until(p, has('What do you want to work on?'), 'the start'); await p.run(() => dropFolder('C:\\Projects\\tidepool')); await until(p, `document.querySelector('[aria-label="Folder: tidepool"]')`, 'the box')
    await wait(150); await p.type('Fix the double charge'); await p.key('Enter'); await until(p, has('1m 0s').replace('1m 0s', 'Claude'), 'the chat'); await wait(400)
    await p.type('Also use port 8080'); assert.ok(!(await text()).includes('1 of 2'), 'typed too late for this test')
    await until(p, has('1 of 2'), 'the question'); await wait(700); await until(p, has('Enter sends it after'), 'the line that says what Enter does')
    await p.key('Enter'); await wait(250)
    assert.match(await text(), /1 of 2/, 'the question is still open'); assert.match(await text(), /After the question\s+Also use port 8080/); assert.equal(await box(), '')
    await p.type('Only the new ones'); await p.key('Enter'); await until(p, has('2 of 2'), 'words from after the question are the answer')
  })
  await test('a stop word always stops', async () => {
    for (const [words, then] of [['Stop', ''], ['wait a moment', ''], ['Stop! Never touch the refund flow again', 'Stop! Never touch the refund flow again']]) {
      await open('?full&speed=3', 'Upgrade'); await p.type(words); await p.key('Enter'); await wait(500)
      const t = await text(); assert.ok(!new RegExp(`(After this step|When it’s done)[\\s\\S]*${words.replace(/[!?]/g, '.')}`).test(t), `“${words}” is in the queue`)
      if (then) assert.ok(await p.run((x) => [...document.querySelectorAll('.bubble')].some((b) => b.textContent === x), then)); else assert.match(t, /You stopped Claude/)
    }
    await open('?full&still', 'Where do'); await p.type('stop'); await p.key('Enter'); await wait(150); assert.match(await text(), /Nothing is running/)
    // A sentence that only begins with such a word is a message like any other, and the agent goes on.
    await open('?full&speed=3', 'Upgrade'); await p.type('cancel button broken'); await p.key('Enter'); await until(p, has('cancel button broken'), 'the message waits or is sent')
    assert.equal(await box(), ''); assert.doesNotMatch(await text(), /You stopped Claude/)
  })
  await test('pasted pictures and long texts', async () => {
    await open('?full&still', 'Where do'); await paste({ picture: true }); await until(p, `document.querySelector('.box .chip img')?.complete && document.querySelector('.box .chip img').naturalWidth === 10`, 'the small picture')
    await press('.box .chip-m'); await until(p, `document.querySelector('.pic img')`, 'it opens'); await p.key('Escape'); await wait(100)
    const long = Array.from({ length: 60 }, (_, i) => `line ${i}`).join('\n')
    await p.type('Look at this'); await paste({ text: long }); await until(p, has('Pasted text, 60 lines'), 'the chip'); assert.equal(await box(), 'Look at this')
    await press('.box .chip:not(.leaving) .chip-m', -1); assert.equal(await box(), 'Look at this\n' + long); assert.equal(await p.run(() => document.querySelectorAll('.box .chip:not(.leaving)').length), 1)
    await paste({ text: 'short\ntext' }); assert.equal(await p.run(() => document.querySelectorAll('.box .chip:not(.leaving)').length), 1)
  })
  await test('pictures show small, open large, and are never broken', async () => {
    await open('?full&still&pictures', 'A picture for')
    const pics = () => p.run(() => ({ head: [...document.querySelectorAll('.pic header > span, .pic header .pic-n')].filter((e) => !e.closest('.leaving')).map((e) => e.innerText.trim()).join(' ') || undefined, notes: [...document.querySelectorAll('.pic-no, .chip')].map((e) => e.innerText.replace(/\s+/g, ' ').trim()), broken: [...document.images].filter((i) => i.complete && !i.naturalWidth).length, srcs: [...document.images].map((i) => i.src) }))
    await until(p, `[...document.querySelectorAll('.pic-t img')].filter((i) => i.complete && i.naturalWidth > 0).length === 4`, 'the small pictures')
    // Gone, outside the copy and out of it with ..: a name and a quiet note. Never a broken picture, never an address of something else.
    // Each note comes when its own picture is given up.
    for (const n of ['moved-away.png can’t be loaded', 'private.png not shown here', 'reference.png not shown here', 'logo.svg can’t be loaded']) await till(async () => (await pics()).notes.includes(n), n)
    let a = await pics()
    assert.ok(a.notes.includes('old-guide.png'), 'a picture from elsewhere on the computer is a plain file'); assert.equal(a.broken, 0)
    assert.ok(a.srcs.filter((s) => !s.startsWith('data:')).every((s) => !/sam|\.\.|%2e/i.test(s)), a.srcs.join(' ').slice(0, 300))
    await press('.pic-t'); await until(p, `document.querySelector('.pic img')?.naturalWidth > 0`, 'the large picture'); assert.equal((await pics()).head, 'start-night.png 2 of 5')
    await p.key('ArrowRight'); assert.equal((await pics()).head, 'start-morning.png 3 of 5')
    await p.key('ArrowLeft'); await p.key('ArrowLeft'); await p.key('ArrowLeft'); assert.equal((await pics()).head, 'reference.png 1 of 5')
    await p.key('Escape'); await wait(100); assert.equal((await pics()).head, undefined); assert.ok(await p.run(() => document.activeElement?.classList.contains('pic-t')), 'back where you were')
    // Attached and dropped: a small picture when the window may show it, otherwise only the name.
    await p.run(() => window.dropFiles(['C:\\Savrion\\files\\K9\\reference.png', 'C:\\Users\\sam\\Pictures\\screenshot.png'])); await wait(100)
    await until(p, `document.querySelector('.box .chip img')?.naturalWidth > 0`, 'the dropped picture'); assert.equal(await p.run(() => document.querySelectorAll('.box .chip img').length), 1)
    await press('.box .chip-m'); await until(p, `document.querySelector('.pic img')?.naturalWidth > 0`, 'it opens'); assert.equal((await pics()).head, 'reference.png'); await p.key('Escape')
  })
  await test('the list of steps and pictures from tools stand in the chat, before any file changed', async () => {
    await open('?full&still&toolpics', 'Look at the start')
    await until(p, `document.querySelectorAll('.shots img').length === 5 && [...document.querySelectorAll('.shots img')].every((i) => i.naturalWidth > 0)`, 'the pictures')
    assert.match(await p.run(() => document.querySelector('.dock .todo')?.innerText ?? ''), /Compare the title\s*1 of 3 done/)
    const said = await text(); assert.ok(said.includes('1 picture isn’t shown: too large.')); assert.ok(!said.includes('[image]'))
    await press('.shots .pic-t', -1); await until(p, `document.querySelector('.pic img')?.naturalWidth > 0`, 'the large picture'); assert.match(await p.run(() => document.querySelector('.pic header').innerText.replace(/\s+/g, ' ')), /start-above.png 4 of 4/); await p.key('Escape')
  })
  await test('an answer can be taken back for 6 seconds', async () => {
    await open('?full', 'Show canc'); await wait(700); await p.key('1', { alt: true }); await until(p, has('You chose Crossed out'), 'the answer'); assert.match(await text(), /Undo\s*Ctrl Z/)
    await p.key('z', { ctrl: true }); await until(p, `document.querySelector('.box textarea').placeholder === 'Or type your own answer'`, 'the question again in the box'); await wait(150)
    assert.ok(!(await text()).includes('You chose Crossed out')); await wait(700)
    await p.type('Make them grey'); await p.key('Enter'); await until(p, has('You said Make them grey'), 'the words'); await p.key('z', { ctrl: true }); await wait(400); assert.equal(await box(), 'Make them grey', 'the words come back')
    await p.run(() => document.querySelector('.box textarea').select()); await p.key('Backspace'); await wait(500); await p.key('2', { alt: true }); await until(p, has('You chose Hidden'), 'the new answer')
    await wait(6300); assert.ok(!/Undo\s*Ctrl Z/.test(await text())); await click('.change'); await wait(50); assert.equal(await box(), 'Instead of “Hidden”: ')
  })
  await test('edit your own message and quote', async () => {
    await open('?full&still', 'Where do'); await click('.me [aria-label^="Go back to this message"]'); await until(p, has('Go back to this message'), 'the question first'); await p.key('Escape')
    await open('?full&still', 'Upgrade'); await p.run(() => { const n = [...document.querySelectorAll('.say p')].at(-1).firstChild, r = document.createRange(); r.selectNodeContents(n); getSelection().removeAllRanges(); getSelection().addRange(r) })
    await until(p, `document.querySelector('.quote')`, 'the button'); await press('.quote .b')
    // The quote is a card above the box; the box keeps only your own words.
    await until(p, `document.querySelector('.dock .qc')`, 'a quote card'); assert.equal(await box(), ''); assert.ok(await inBox())
  })
  await test('after a choice in a menu you can go on typing', async () => {
    for (const q of ['new', 'chat']) {
      await open('?full&still', q === 'chat' ? 'Where do' : null)
      await press('[aria-label^=Model]'); await press('.mode-r'); await press('.mode', 1); assert.ok(await inBox(), 'after the setting')
      await press('[aria-label^=Model]'); await press('.pk-list > .pk-g:first-child .model[role=option]', -1); assert.ok(await inBox(), 'after the model'); await p.type('x'); await wait(50); assert.equal(await p.run(() => !!document.querySelector('.models')), false); assert.equal(await box(), 'x')
      await press('[aria-label^=Model]'); await p.key('Escape'); await wait(50); assert.ok(await inBox(), 'after Esc')
      if (q === 'new') { await press('[aria-label^=Folder]'); await press('.mi', 1); await wait(50); assert.ok(await inBox(), 'after the project') }
    }
  })
  await test('the larger box', async () => {
    await open('?full&still', 'Where do'); await p.type('word '.repeat(400)); await press('[aria-label^="Write in a larger"]'); await until(p, `document.activeElement === document.querySelector('.box textarea')`, 'the cursor in the text', 1000)
    await p.type('END'); assert.match(await box(), /word END$/); await p.key('End', { ctrl: true }); assert.equal(await p.run(() => { const e = document.querySelector('.box textarea'); return e.selectionStart === e.value.length }), true)
    await p.key('Enter'); await wait(200); assert.equal(await p.run(() => !!document.querySelector('.write')), false); assert.equal(await box(), '')
  })
  await test('Ctrl End moves the cursor', async () => {
    // With nothing in the box Ctrl End goes to the end of the chat, and the cursor stays in the box.
    await open('?many&still', 'Ten thousand'); const low = () => p.run(() => { const b = document.querySelector('.scroll[data-chat], [data-chat]'); return b.scrollHeight - b.scrollTop - b.clientHeight })
    await p.run(() => document.querySelector('.box textarea').focus()); for (let i = 0; i < 4; i++) { await p.key('PageUp'); await wait(150) }
    assert.ok(await low() > 500, 'scrolled up'); await p.key('End', { ctrl: true }); await until(p, () => { const b = document.querySelector('[data-chat]'); return b.scrollHeight - b.scrollTop - b.clientHeight < 40 }, 'the end of the chat', 5000); assert.ok(await inBox())
    await open('?full&still', 'Where do'); await p.type('one\ntwo\nthree'); await p.run(() => document.querySelector('.box textarea').setSelectionRange(0, 0)); await p.key('End', { ctrl: true }); await wait(50)
    assert.equal(await p.run(() => document.querySelector('.box textarea').selectionStart), 13)
  })
  await test('files dropped right after the start', async () => {
    await p.open('?full&still'); await until(p, `document.querySelector('.start .box')`, 'new task')
    await p.run(() => { const d = new DataTransfer(); d.items.add(new File(['x'], 'notes.txt')); dispatchEvent(new DragEvent('drop', { dataTransfer: d, bubbles: true, cancelable: true })) }); await until(p, has('notes.txt'), 'the file')
    await p.run(() => window.dropFiles(['C:\\a\\plan.md'])); await until(p, has('plan.md'), 'a file with a path')
  })
  await test('what is refused comes back with the reason', async () => {
    await open('?full&refuse', 'Where do'); await p.type('Please look again'); await p.key('Enter')
    await until(p, () => [...document.querySelectorAll('.bubble')].at(-1).textContent === 'Please look again', 'it shows at once', 450); assert.equal(await box(), '')
    // It stays in place with the reason, Retry and Copy, and the box stays free. No note lies over the chat.
    await until(p, `document.querySelector('.me.unsent .ns')?.innerText.includes('The disk is full')`, 'the reason in place'); assert.equal(await box(), ''); assert.ok(!(await p.run(() => document.querySelector('.toast')?.innerText ?? '')).includes('disk is full'), 'no note')
    assert.equal(await p.run(() => document.querySelector('.me.unsent .bubble').textContent), 'Please look again')
    await p.run(() => [...document.querySelectorAll('.ns .b')].find((b) => b.innerText === 'Retry').click()); await until(p, `document.querySelector('.ns')?.innerText.includes('Tried 2 times')`, 'tried again, said in place')
    assert.ok(await p.run(() => Object.keys(localStorage).some((k) => k.startsWith('notsent:'))), 'kept for a restart')
    await p.run(() => [...document.querySelectorAll('.ns .b')].find((b) => b.innerText === 'Edit').click()); await until(p, `!document.querySelector('.me.unsent')`, 'out of the chat'); assert.equal(await box(), 'Please look again')
    assert.ok(!(await p.run(() => Object.keys(localStorage).some((k) => k.startsWith('notsent:') && localStorage.getItem(k) !== '[]'))), 'nothing left to keep')
    await p.run(() => { const t = document.querySelector('.box textarea'); t.focus(); t.select() }); await p.key('Backspace'); await until(p, `!document.querySelector('.box textarea').value`, 'box empty again')
    const mode = () => p.run(() => document.querySelector('.box [data-shot=pick]').getAttribute('aria-label').split('Setting: ')[1]); const was = await mode()
    await press('[aria-label^=Model]'); await press('.mode-r'); await press('.mode', 2); assert.equal(await mode(), 'Ask me'); await wait(900); assert.equal(await mode(), was)
    await open('?full&refuse'); await p.type('A new one'); await p.key('Enter'); await wait(150); assert.equal(await p.run(() => document.querySelector('.bubble')?.textContent), 'A new one'); await until(p, `document.querySelector('.start .box textarea')?.value === 'A new one'`, 'back, with your words')
  })
  await test('one press is one press', async () => {
    await open('?full&speed=1', 'Rewrite'); await wait(700)
    await p.run(() => { window.sent = []; window.heard = (r) => window.sent.push(r.cmd) }); for (let i = 0; i < 3; i++) await p.key('1', { alt: true }); await wait(300)
    assert.deepEqual(await p.run(() => window.sent.filter((x) => x === 'task.continue')), ['task.continue'])
    await task('Show canc'); await wait(700); await p.run(() => { window.sent = [] }); for (let i = 0; i < 3; i++) await p.key('1', { alt: true }); await wait(300); assert.deepEqual(await p.run(() => window.sent.filter((x) => x === 'task.answer')), ['task.answer'])
  })
  await test('a restart of the engine keeps your place', async () => {
    await open('?many&still', 'Ten'); await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 4000 }); await wait(400); await click('.row .sum', 3); await wait(250)
    const at = () => p.run(() => { const v = document.querySelector('[data-chat]').getBoundingClientRect().top, r = [...document.querySelectorAll('.row')].find((x) => x.getBoundingClientRect().bottom > v + 5); return [r.textContent.slice(0, 40), Math.round(r.getBoundingClientRect().top), document.querySelectorAll('.work-in').length] })
    const was = await at(); await p.run(() => window.restart()); await wait(700); assert.deepEqual(await at(), was); assert.equal(was[2], 1)
  })
  await test('select and copy the whole chat', async () => {
    await open('?many&still', 'Ten'); await p.key('a', { ctrl: true }); await until(p, `document.querySelector('.whole')`, 'all of it'); await wait(2500)
    const all = await copied(); assert.ok(all.includes('Question 0:') && all.includes('Question 2499:') && all.includes('Part 1201 '), 'every message is in it'); await p.key('Escape'); await wait(50); assert.equal(await p.run(() => !!document.querySelector('.whole')), false)
    // A selection stays when its row is far out of view.
    const part = await p.run(() => { const n = [...document.querySelectorAll('.say p')].at(-1).firstChild, r = document.createRange(); r.selectNodeContents(n); getSelection().removeAllRanges(); getSelection().addRange(r); return getSelection().toString() })
    await wait(100); for (let i = 0; i < 12; i++) { await p.run(() => { document.querySelector('[data-chat]').scrollTop -= 1500 }); await wait(40) }
    assert.equal(await p.run(() => getSelection().toString()), part); await until(p, () => [...document.querySelectorAll('.row')].some((r) => { const b = r.getBoundingClientRect(); return b.bottom > 100 && b.top < 600 }), 'the rows in view are there too')
    await p.run(() => getSelection().removeAllRanges()); await wait(100); assert.ok((await p.run(() => document.querySelectorAll('.row').length)) < 60)
  })
  await test('both reading directions', async () => {
    await open('?full&still', 'Where do'); await p.type('שלום עולם'); assert.equal(await p.run(() => getComputedStyle(document.querySelector('.box textarea')).direction), 'rtl')
    await p.key('Enter'); await wait(100); assert.equal(await p.run(() => getComputedStyle([...document.querySelectorAll('.bubble')].at(-1)).direction), 'rtl')
  })
  await test('with the test agent the engine decides, not an old choice', async () => {
    const menu = async () => { await press('[aria-label^=Model]'); await until(p, `document.querySelector('.model')`, 'the model menu') }
    await open('?full&still'); await menu(); await press('.model[role=option]', -1); await p.key('Escape')
    assert.match(await p.run(() => localStorage.getItem('choice')), /"agent":"codex"/)
    // The page starts with the agents it remembers, so the last choice can stand there until the engine has told its list.
    const model = (name, what) => until(p, `document.querySelector('[aria-label^=Model]')?.getAttribute('aria-label').includes('${name}')`, what)
    await p.open('?full&still&fake&keep', true); await model('Echo', 'the test agent')
    await p.open('?full&still&keep', true); await model('GPT', 'without it, your choice is back')
    await p.open('?full&still&fake'); await model('Echo', 'the test agent'); await menu(); await p.run(() => [...document.querySelectorAll('.model')].find((x) => x.innerText.includes('Opus')).click()); await p.key('Escape'); await until(p, `/Opus/.test(document.querySelector('[aria-label^=Model]')?.getAttribute('aria-label'))`, 'the pick')
    await wait(700); await model('Opus', 'a pick made here counts, also with the test agent')
  })
  await test('the model menu only lists what each agent has', async () => {
    /// Each header with what is under it, until the next header.
    const menu = () => p.run(() => {
      const out = []
      // Each agent is a group: its name, then its models, or what it still needs.
      for (const g of document.querySelectorAll('.models .pk-list > .pk-g')) out.push({ head: g.querySelector('.plan-l').innerText.replace(/\s+/g, ' ').trim(), models: [...g.querySelectorAll('.model[role=option] b')].map((b) => b.textContent), how: [...g.querySelectorAll('.plan-how, .pk-st')].map((x) => x.textContent).join(' ') })
      return out
    })
    const shut = async () => { await p.key('Escape'); await wait(150) }
    // The start box: every agent under its own name, the test agent with only its own model.
    await open('?full&still&fake&codexout'); await p.key('n', { ctrl: true }); await until(p, `document.querySelector('.start .box textarea')`, 'the start')
    await press('[aria-label^=Model]'); await until(p, `document.querySelector('.models')`, 'the menu'); let m = await menu()
    assert.deepEqual(m.map((g) => g.head.split(' ')[0] === 'Test' ? 'Test agent' : g.head.split(' ')[0]), ['Test agent', 'Claude', 'Codex'], JSON.stringify(m))
    assert.match(m[0].head, /30%/); assert.deepEqual(m[0].models, ['Echo']); assert.deepEqual(m[1].models, ['Opus 5.5', 'Sonnet 5.5'])
    assert.match(m[1].head, /Usage unavailable/)
    assert.doesNotMatch(m[1].head, /0%/)
    assert.deepEqual(m[2].models, [], 'signed out: no models'); assert.match(m[2].head, /not signed in/i); await until(p, `/Sign in/.test(document.querySelector('.models .pk-st')?.innerText ?? '')`, 'the button to sign in'); await shut()
    // A task: its own agent first, then the others on this computer. One that is signed out has nothing to choose, only its sign-in.
    await open('?full&still&codexout', 'Where do'); await press('[aria-label^=Model]'); await until(p, `document.querySelector('.models')`, 'the task menu'); m = await menu()
    assert.equal(m.length, 2, JSON.stringify(m)); assert.match(m[0].head, /^Claude/); assert.deepEqual(m[0].models, ['Opus 5.5', 'Sonnet 5.5']); assert.doesNotMatch(m[0].how, /Takes over/)
    assert.match(m[1].head, /^Codex.*not signed in/i); assert.deepEqual(m[1].models, []); assert.doesNotMatch(m[1].how, /Takes over/); await shut()
    assert.match(m[0].head, /39%/)
    // Settings: the menu of an agent has only its models and how hard it thinks, and one that isn't ready has none.
    await p.run(() => [...document.querySelectorAll('.side-b .nav')].at(-1).click())
    await until(p, `document.querySelectorAll('.side-l .nav')[3]?.innerText.includes('Agents')`, 'Agents settings')
    await click('.side-l .nav', 3)
    await until(p, `document.querySelector('[aria-label^="Model for new tasks"]')`, 'the model setting')
    assert.equal(await p.run(() => document.querySelectorAll('.set-page [data-subagent-model]').length), 0, 'real agents have no separate subagent model picker')
    await click('[aria-label^="Model for new tasks"]')
    await until(p, `document.querySelector('[role=menuitemradio]')`, 'the settings model menu')
    assert.deepEqual(await p.run(() => [...document.querySelectorAll('[role=menuitemradio]')].map((x) => x.textContent.trim())), ['Opus 5.5', 'Sonnet 5.5', 'Low effort', 'Medium effort', 'High effort', 'Extra effort', 'Max effort']); await shut()
    await until(p, `document.querySelectorAll('[aria-label^="Model for new tasks"]').length === 1`, 'signed-out Codex has no model menu')
    await until(p, `[...document.querySelectorAll('.set-page .b')].some((b) => b.innerText.trim().startsWith('Sign in'))`, 'the button to sign in')
  })
  await test('an agent that is signed out', async () => {
    await open('?full&signedout'); await until(p, has('Claude Code isn’t signed in'), 'the line'); assert.ok(await p.run(() => document.querySelector('.first-r').getBoundingClientRect().bottom <= document.querySelector('.box').getBoundingClientRect().top))
  })
  await test('a message that was never read comes back', async () => {
    await open('?full&still', 'Upgrade'); await p.run(() => window.unsent('Upgrade', 'Use port 8080')); await wait(150); assert.equal(await box(), 'Use port 8080')
    await p.run(() => window.unsent('Where do', 'And round down')); await wait(100); await task('Where do'); assert.equal(await box(), 'And round down')
  })
  await test('messages that wait can be changed and moved', async () => {
    const rows = () => p.run(() => [...document.querySelectorAll('.q[data-q] > .bubble')].map((x) => x.textContent))
    const expectRows = async (expected, why) => {
      await until(p, `JSON.stringify([...document.querySelectorAll('.q[data-q] > .bubble')].map(x => x.textContent)) === ${JSON.stringify(JSON.stringify(expected))}`, why, 5000)
      assert.deepEqual(await rows(), expected, why)
    }
    await open('?full&still', 'Rewrite'); await until(p, `document.querySelectorAll('.q[data-q]').length === 2`, 'the waiting messages open'); const [a, b] = await rows()
    assert.ok(a && b && a !== b, 'two different queued messages')
    await p.run(() => document.querySelector('.grab').focus()); await p.key('ArrowDown'); await expectRows([b, a], 'keyboard move')
    const [x, y] = await p.run(() => { const r = document.querySelectorAll('.grab')[1].getBoundingClientRect(); return [r.x + 8, r.y + 10] })
    await p.cdp('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 }); for (const d of [10, 40, 70]) await p.cdp('Input.dispatchMouseEvent', { type: 'mouseMoved', x, y: y - d, button: 'left', buttons: 1 }); await p.cdp('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y: y - 70, button: 'left', clickCount: 1 })
    await expectRows([a, b], 'dragged back')
    await press('.q [aria-label=Edit]'); await p.type(' please'); await p.key('Enter'); await expectRows([a + ' please', b], 'saved edit')
    await press('.q [aria-label=Edit]'); await p.type(' not this'); await p.key('Escape'); await wait(150); assert.deepEqual(await rows(), [a + ' please', b]); assert.ok(!(await text()).includes('You stopped it'))
  })
  await test('a folder without Git says nothing about commits', async () => {
    await open('?full&still&nogit'); await p.run(() => [...document.querySelectorAll('button.nav')].find((b) => b.textContent.startsWith('New task')).click()); await until(p, `document.querySelector('.start .box textarea')`, 'the start')
    assert.ok(!/commit/i.test(await p.run(() => document.querySelector('.start').innerText)), 'no line about a first commit')
  })
  await test('code in a plan step stays code, also in your comment and in what you said', async () => {
    await open('?full&still', 'Pause a subscription'); await until(p, `document.querySelector('.psteps')`, 'the plan')
    assert.equal(await p.run(() => document.querySelectorAll('.pstep')[1].querySelector('.pt b code')?.textContent), 'payments/retry.ts')
    assert.ok(!(await p.run(() => document.querySelector('.psteps').innerText)).includes('`'), 'no backticks in the steps')
    await p.run(() => document.querySelectorAll('.pstep')[1].querySelector('.pa .b').click()); await until(p, `document.querySelector('.pnote textarea')`, 'the comment')
    assert.equal(await p.run(() => document.querySelector('.pnote textarea').getAttribute('aria-label')), 'Comment on “payments/retry.ts”')
    await p.type('Also weekly'); await p.key('Enter'); await wait(700); await p.key('1', { alt: true }); await until(p, has('You said'), 'the answer')
    const said = await p.run(() => { const l = [...document.querySelectorAll('.info')].find((x) => x.innerText.includes('You said')); return { text: l.innerText, code: l.querySelector('code')?.textContent } })
    assert.equal(said.code, 'payments/retry.ts'); assert.ok(!said.text.includes('`'), said.text)
  })
  await test('Stop is there while a question waits', async () => {
    await p.open('?empty&copies&speed=3'); await until(p, has('What do you want to work on?'), 'the start'); await p.run(() => dropFolder('C:\\Projects\\tidepool')); await until(p, `document.querySelector('[aria-label="Folder: tidepool"]')`, 'the box')
    await wait(150); await p.type('Fix the double charge'); await p.key('Enter'); await until(p, has('1 of 2'), 'the question')
    assert.ok(await p.run(() => !!document.querySelector('.box .send[aria-label=Stop]')), 'Stop in the box')
    await click('[aria-label="More for this task"]'); await wait(150)
    assert.ok(await p.run(() => [...document.querySelectorAll('[role=menuitem]')].some((m) => m.textContent.startsWith('Stop'))), 'Stop in the task menu'); await p.key('Escape'); await wait(150)
    await click('.box .send[aria-label=Stop]'); await until(p, has('You stopped Claude'), 'stopped'); assert.ok(!(await text()).includes('1 of 2'), 'the question is closed')
  })
  await test('after a restart the reason is said once', async () => {
    const line = 'The engine of Savrion restarted, so the command was interrupted.'
    await open('?full&still&restarted', 'Check the cart'); await until(p, has(line), 'the chat')
    assert.equal((await text()).split(line).length - 1, 1, 'said once'); assert.ok(await p.run(() => document.querySelector('.halt-r').innerText.includes('Claude stopped')), 'the stop is one row above the box')
    await task('Never begun'); await until(p, has('Savrion was closed before this task began'), 'the problem without a turn')
  })
  await test('a file that Undo put back leaves the changes at once', async () => {
    await open('?full&still', 'Change the rules'); await until(p, has('Change this file?'), 'the question'); await wait(700); await p.key('1', { alt: true })
    const panel = () => p.run(() => document.querySelector('.panel')?.innerText ?? '')
    await until(p, `document.querySelector('.panel')?.innerText.includes('rules.ts')`, 'the changed file')
    await p.key('z', { ctrl: true }); await until(p, has('Change this file?'), 'the question again')
    await until(p, `!document.querySelector('.panel')?.innerText.includes('rules.ts')`, 'the file gone from the changes', 2000)
    const t = await panel(); assert.ok(t === '' || /Nothing has changed yet/.test(t), t); assert.ok(!/1 file/.test(t), t)
    // The chat says it once: the answer is taken back and the file is put back, not edited, and no question closed by itself.
    const chat = await p.run(() => document.querySelector('[data-chat]')?.innerText ?? '')
    assert.match(chat, /You took back your answer/); assert.ok(!/closed without an answer/.test(chat), chat); assert.ok(!/1 file edited/.test(chat), chat)
    await p.run(() => [...document.querySelectorAll('.sum')].at(-1)?.click()); await wait(150)
    assert.match(await p.run(() => document.querySelector('[data-chat]')?.innerText ?? ''), /put back/)
  })
  await test('a project from GitHub: refused in plain words, then cloned, and Stop ends a clone', async () => {
    await p.open('?empty'); await until(p, `document.querySelector('[data-folder]')`, 'the start'); await click('[data-folder]'); await until(p, `document.querySelector('.menu.projects .mi')`, 'the folder menu'); await click('.menu.projects .mi', -1); await until(p, has('From GitHub'), 'the dialog')
    await click('.first-g .b'); assert.match(await text(), /Paste an address first/)
    await p.run(() => document.querySelector('.first-g input').focus()); await p.type('tidepool'); await p.key('Enter'); assert.match(await text(), /only one name\. Write it as owner\/name/)
    await p.run(() => { document.querySelector('.first-g input').select() }); await p.type('github.com/sam/coach-app'); await p.key('Enter')
    await until(p, `document.querySelector('.first-c')`, 'the progress')
    await until(p, `!document.querySelector('.add-p')`, 'the new project opens')
    await p.open('?empty&still'); await until(p, `document.querySelector('[data-folder]')`, 'the start'); await click('[data-folder]'); await until(p, `document.querySelector('.menu.projects .mi')`, 'the folder menu'); await click('.menu.projects .mi', -1); await until(p, has('From GitHub'), 'the dialog')
    await p.run(() => document.querySelector('.first-g input').focus()); await p.type('sam/coach-app'); await click('.first-g .b')
    await until(p, has('Receiving objects, 45%'), 'the progress')
    // The id the engine accepts: letters, digits and - only, as agreed with the engine.
    assert.match(await p.run(() => document.querySelector('.first-c').dataset.clone), /^clone-[a-z0-9]{3,30}$/)
    await click('.first-c .b'); await until(p, has('The clone stopped.'), 'stopped in plain words')
    assert.ok(await p.run(() => !!document.querySelector('.first-g input')), 'the field is back')
  })
  await test('start from nothing asks for a name and a place, and commits only when ticked', async () => {
    await p.open('?empty'); await until(p, `document.querySelector('[data-folder]')`, 'the start'); await click('[data-folder]'); await until(p, `document.querySelector('.menu.projects .mi')`, 'the folder menu'); await click('.menu.projects .mi', -1); await until(p, has('Start from nothing'), 'the dialog')
    await click('.first-r .b', -1); await click('.first-a .b', -1); assert.match(await text(), /Give the project a name first/)
    await p.type('con'); await click('.first-a .b', -1); assert.match(await text(), /Windows keeps “con” for itself/)
    await p.run(() => document.querySelector('.first-n input[type=text]').select()); await p.type('swim-club'); await click('.first-a .b', -1); assert.match(await text(), /Choose where the new folder goes/)
    assert.equal(await p.run(() => document.querySelector('.first-k input').checked), false, 'no commit unless you agree')
    await click('.first-in-f'); await until(p, has('tidepool'), 'the folder'); await click('.first-k input')
    await click('.first-a .b', -1); await until(p, `!document.querySelector('.add-p')`, 'the new project opens')
  })
  await test('a plan shows its own Done when and files, and nothing when it has none', async () => {
    await open('?full&still', 'Pause a sub'); await until(p, `document.querySelector('.goal')`, 'the plan parts')
    const g = await p.run(() => document.querySelector('.goal').innerText)
    assert.match(g, /Done when[\s\S]*A parent can pause for 1 to 8 weeks[\s\S]*It starts again by itself/); assert.match(g, /Will change\s*6 files[\s\S]*0044_pauses\.sql/); assert.ok(!/^- /m.test(g), 'list marks are gone'); assert.ok(!g.includes('`'), 'no raw backticks'); assert.equal(await p.run(() => document.querySelector('.goal code')?.textContent), 'payments/retry.ts')
    await open('?full&still&bareplan', 'Pause a sub'); await wait(300); assert.equal(await p.run(() => !!document.querySelector('.goal')), false)
  })
  // Hold the forecast still across the press and cancellation. Only this page sees the test clock.
  const overview = async () => {
    await until(p, `document.querySelectorAll('.side > .nav')[2]?.querySelector('span')?.textContent === 'Overview'`, 'Overview in the sidebar')
    await click('.side > .nav', 2)
  }
  const usageAt = async (hour, forecast = false) => {
    const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `{
      const now = new Date(2026, 11, 16, ${hour}, 55).getTime()
      window.Date = class extends Date {
        constructor(...args) { super(...(args.length ? args : [now])) }
        static now() { return now }
      }
    }` })
    try { await open(forecast ? '?full&still&forecast' : '?full&still') } finally { await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier }) }
    await overview(); await until(p, `document.querySelector('.ov-hold')`, 'the usage line')
  }
  await test('the usage line holds messages until the limit starts again, and a held one can go now', async () => {
    await usageAt(14)
    const b = await p.run(() => [...document.querySelectorAll('.ov-hold .b')].map((x) => x.innerText.trim()))
    assert.ok(b.some((x) => /^Move (at \d|to Claude)/.test(x)), b.join()); assert.ok(b.some((x) => /^Wait until \d/.test(x)), b.join())
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Wait until')).click()); await until(p, has('2 messages wait'), 'said')
    await p.run(() => [...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()); await until(p, `document.querySelector('.q.held')?.innerText`, 'held in the chat')
    assert.match(await p.run(() => document.querySelector('.q.held .q-when').title), /Goes at .*when the 5-hour limit starts again/); assert.match(await p.run(() => document.querySelector('.q.held').innerText), /Goes at \d/)
    assert.equal(await p.run(() => document.querySelectorAll('.q.held').length), 2)
    await p.run(() => [...document.querySelectorAll('.q.held .b')].find((x) => x.getAttribute('aria-label') === 'Send now').click()); await until(p, `document.querySelectorAll('.q.held').length === 1`, 'it goes, the other still waits')
    // A time of your own from the menu.
    await open('?full&still'); await overview(); await until(p, `document.querySelector('.ov-hold .drop .b')`, 'the menu button')
    await click('.ov-hold .drop .b'); await until(p, has('Tomorrow morning'), 'the menu'); await p.run(() => [...document.querySelectorAll('.mi')].find((x) => x.innerText.includes('Tomorrow morning')).click())
    await p.run(() => [...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()); await until(p, `document.querySelector('.q.held')?.innerText`, 'held in the chat')
    assert.match(await p.run(() => document.querySelector('.q.held').innerText), /Goes at .*09:00/); assert.ok(!(await p.run(() => document.querySelector('.q.held').innerText)).includes('limit'))
  })
  await test('Move hands the tasks of a used-up agent to the other one, and the chat says so', async () => {
    await open('?full&still'); await overview(); await until(p, `document.querySelector('.ov-hold')`, 'the usage line')
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText === 'Move to Claude').click()); await until(p, has('moved to Claude'), 'said')
    await p.run(() => [...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()); await until(p, has('Moved from Codex to'), 'the line in the chat')
    assert.match(await p.run(() => document.querySelector('[aria-label^=Model]').getAttribute('aria-label')), /Opus|Sonnet|Claude/)
  })
  for (const hour of [14, 23]) await test(`Move at a time waits for that time or the limit, and Don’t move takes it back (${hour}:55)`, async () => {
    await usageAt(hour, true)
    const strip = () => p.run(() => [...document.querySelectorAll('.ov-strip')].find((x) => x.innerText.includes('Codex'))?.innerText ?? '')
    // At 21% in 30 minutes the remaining 9% lasts 12 minutes and 51 seconds. Edge may show AM/PM.
    const time = await p.run((hour) => {
      const end = new Date(2026, 11, 16, hour + 1, 7)
      const day = hour === 23 ? end.toLocaleDateString(undefined, { day: 'numeric', month: 'short' }) + ', ' : ''
      const said = end.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })
      return day + (/m$/i.test(said) ? said : said.padStart(5, '0'))
    }, hour)
    await until(p, `[...document.querySelectorAll('.ov-hold .b')].some((x) => x.innerText === ${JSON.stringify('Move at ' + time)})`, 'Move at a time'); const before = await strip()
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Move at')).click())
    await until(p, `[...document.querySelectorAll('.ov-hold .b')].some((x) => x.innerText.startsWith('Don'))`, 'the move waits')
    await until(p, `[...document.querySelectorAll('.ov-strip')].some((x) => /\\d tasks? moves? to Claude at ${time}/.test(x.innerText))`, 'the time on the button is the time sent')
    assert.match(await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Don')).title), new RegExp(`at ${time}, or sooner when Codex is used up`), 'the limit went too')
    assert.ok(!(await p.run(() => document.body.innerText)).includes('Moved from Codex'), 'nothing moved yet')
    await until(p, `!document.querySelector('.ov-hold .b[aria-disabled=true], .ov-hold .b:disabled')`, 'the press before is done'); await wait(450)
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Don')).click())
    await until(p, `[...document.querySelectorAll('.ov-hold .b')].some((x) => x.innerText.startsWith('Move at'))`, 'the line goes back'); assert.equal(await strip(), before)
  })
  await test('a move that waits shows in its own chat, and Don’t move there takes it back', async () => {
    await usageAt(14, true)
    await until(p, `[...document.querySelectorAll('.ov-hold .b')].some((x) => x.innerText.startsWith('Move at'))`, 'Move at')
    const time = await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Move at')).innerText.slice(8))
    await p.run(() => [...document.querySelectorAll('.ov-hold .b')].find((x) => x.innerText.startsWith('Move at')).click()); await until(p, `[...document.querySelectorAll('.ov-hold .b')].some((x) => x.innerText.startsWith('Don'))`, 'waits')
    await p.run(() => [...document.querySelectorAll('.ov-n')].find((x) => x.textContent.includes('Rewrite')).click()); await until(p, `document.querySelector('.q.moving')?.innerText`, 'the line in the chat')
    assert.match(await p.run(() => document.querySelector('.q.moving').innerText), new RegExp(`Moves to Claude at ${time}, or sooner when Codex is used up`))
    await p.run(() => document.querySelector('.q.moving .b').click()); await until(p, `!document.querySelector('.q.moving')`, 'taken back')
  })
  await test('Undo stays where it was right after Allow', async () => {
    await open('?full&still', 'Try the mig'); await until(p, has('Allow once'), 'the question'); await wait(800); await p.key('1', { alt: true })
    const ys = []; for (let i = 0; i < 12; i++) { ys.push(await p.run(() => { const b = [...document.querySelectorAll('.b')].find((x) => x.innerText.startsWith('Undo')); return b ? b.getBoundingClientRect().y : null })); await wait(60) }
    const seen = ys.filter((y) => y !== null); assert.ok(seen.length > 5, ys.join()); assert.ok(Math.max(...seen) - Math.min(...seen) < 8, `Undo moved: ${ys.join(' ')}`)
  })
  await test('From GitHub refuses wrong addresses before the folder window, saying what is wrong', async () => {
    await p.open('?empty'); await until(p, `document.querySelector('[data-folder]')`, 'the start'); await click('[data-folder]'); await until(p, `document.querySelector('.menu.projects .mi')`, 'the folder menu'); await click('.menu.projects .mi', -1); await until(p, has('From GitHub'), 'the dialog')
    for (const [u, w] of [['http://github.com/sam/shop', /http:\/\/, which isn’t encrypted/], ['-x', /can’t start with “-”/], ['sam/-x', /can’t start with “-”/], ['ftp://example.com/a/b', /can’t clone from a ftp:\/\/ address/], ['github.com/sam', /After github\.com comes the owner and the name/], ['https://github.com/sam', /After github\.com comes the owner and the name/], ['git@github.com:shop', /After github\.com: comes the owner and the name/], ['\\\\server\\share\\shop', /network folder/]]) {
      await p.run(() => { const i = document.querySelector('.first-g input'); i.focus(); i.select() }); await p.type(u); await p.key('Enter'); await wait(150)
      const t = await text(); assert.match(t, w, u); assert.ok(!t.includes('your-name/-'), u); assert.ok(!(await p.run(() => !!document.querySelector('.first-c'))), `${u} reached the folder window`)
    }
  })
  await test('Clone and New folder are there once a project exists, from the project menu', async () => {
    await open('?full'); await until(p, `document.querySelector('[aria-label^=Folder]')`, 'the folder button'); await click('[aria-label^=Folder]')
    // The folder menu loads when it opens: on a busy computer that is later than at once.
    await until(p, `[...document.querySelectorAll('.mi')].some((x) => x.innerText.includes('Clone from GitHub'))`, 'the folder menu'); await p.run(() => [...document.querySelectorAll('.mi')].find((x) => x.innerText.includes('Clone from GitHub')).click())
    await until(p, `document.querySelector('.add-p .first-g input')`, 'the dialog'); assert.ok(await p.run(() => !!document.querySelector('.add-p .first-r .b') && [...document.querySelectorAll('.add-p b')].some((x) => x.innerText === 'Start from nothing')))
    await p.run(() => document.querySelector('.add-p .first-g input').focus()); await p.type('sam/swim-club'); await p.key('Enter')
    await until(p, `!document.querySelector('.add-p')`, 'closes when done'); await until(p, `document.querySelector('[aria-label^=Folder]').getAttribute('aria-label').includes('swim-club')`, 'the new project is picked')
  })
  await test('nothing keeps working on the New task page while nothing moves', async () => {
    await open('?full&still'); await wait(2500); await p.cdp('Performance.enable')
    const n = async () => (await p.cdp('Performance.getMetrics')).metrics.find((x) => x.name === 'RecalcStyleCount').value
    const a = await n(); await wait(3000); const b = await n(); assert.ok((b - a) / 3 < 20, `${((b - a) / 3).toFixed(0)} style passes a second`)
  })
  await test('your own checks: shown in full before saving, saved only on your yes, run, stopped, and quiet steps in the chat', async () => {
    const own = () => p.run(() => document.querySelector('.review-l .checks')?.innerText ?? '')
    await open('?full&still', 'Fix double'); await until(p, `document.querySelector('.own-first .b')`, 'Set up checks')
    await click('.review-l .checks > .nav'); assert.match(await own(), /Tests[\s\S]*pnpm test payments[\s\S]*Claude/, 'the agent’s own check stays, told apart')
    await click('.own-first .b'); await until(p, `document.querySelector('.own-set input[data-line]')`, 'the list')
    const vals = () => p.run(() => [...document.querySelectorAll('.own-set input[data-line]')].map((i) => i.value))
    assert.deepEqual(await vals(), ['pnpm test', 'pnpm run typecheck']); assert.match(await p.run(() => document.querySelector('.own-set').innerText), /changed code on this computer[\s\S]*Nothing has run yet/)
    await p.run(() => [...document.querySelectorAll('.own-set .acts .b')].find((b) => b.innerText === 'Cancel').click()); await until(p, `!document.querySelector('.own-set')`, 'closed')
    assert.ok(await p.run(() => !!document.querySelector('.own-first .b')), 'Cancel saves nothing')
    await click('.own-first .b'); await until(p, `document.querySelector('.own-set input[data-line]')`, 'the list again')
    await click('.own-set [aria-label^="Remove pnpm run"]'); await p.run(() => [...document.querySelectorAll('.own-set > .b')].find((b) => b.innerText.includes('Add a check')).click()); await wait(100)
    assert.ok(await p.run(() => document.activeElement === [...document.querySelectorAll('.own-set input[data-line]')].at(-1)), 'a new line has the focus'); await p.type('pnpm lint')
    await p.run(() => { const x = [...document.querySelectorAll('.own-set select')].at(-1); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, 'value').set.call(x, 'lint'); x.dispatchEvent(new Event('change', { bubbles: true })) })
    await p.run(() => document.querySelector('.own-set input[data-line]').focus()); await p.key('End'); await p.type(' --run')
    await p.run(() => [...document.querySelectorAll('.own-set .acts .b')].at(-1).click()); await until(p, `!document.querySelector('.own-set')`, 'saved')
    let t = await own(); assert.match(t, /pnpm test --run[\s\S]*not run yet[\s\S]*pnpm lint[\s\S]*on this computer/)
    await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Run checks').click()); await until(p, has('Merge waits for your checks'), 'running')
    assert.ok(await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText.startsWith('Merge into')).hasAttribute('aria-disabled')), 'Merge waits')
    assert.match(await own(), /Running check 1 of 2[\s\S]*pnpm test --run[\s\S]*pnpm lint[\s\S]*waits/)
    await until(p, `!document.querySelector('.review-l .checks.running')`, 'done', 6000); t = await own()
    assert.match(t, /1 of 2 checks failed[\s\S]*pnpm test --run[\s\S]*\ds[\s\S]*pnpm lint/); assert.ok(!(await text()).includes('Merge waits for your checks'))
    await click('.review-l .checks li:nth-child(2) .chk'); await until(p, `document.querySelector('.review-l .own-out pre')?.innerText.includes('Expected 2 arguments')`, 'the output opens')
    await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Chat').click()); await until(p, `document.querySelector('.own-checks')`, 'in the chat')
    assert.match(await p.run(() => document.querySelector('.own-checks').innerText), /1 of 2 checks failed[\s\S]*run by you[\s\S]*Tests pnpm test --run[\s\S]*passed[\s\S]*Lint pnpm lint[\s\S]*failed/)
  })
  await test('Stop ends your checks, the rest doesn’t run, and the list is on the page of the project too', async () => {
    await open('?full&slowchecks', 'Fix double'); await until(p, `document.querySelector('.review-l .checks > .nav')`, 'the checks'); await click('.review-l .checks > .nav'); await until(p, `document.querySelector('.review-l .own-acts .b')`, 'Run checks')
    await click('.review-l .own-acts .b'); await until(p, `document.querySelector('.review-l .checks.running')`, 'running')
    await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Stop checks').click()); await until(p, `!document.querySelector('.review-l .checks.running')`, 'stopped')
    await p.run(() => [...document.querySelectorAll('.review .bar .b')].find((b) => b.innerText === 'Chat').click()); await until(p, `document.querySelector('.own-checks')`, 'in the chat')
    const c = await p.run(() => document.querySelector('.own-checks').innerText); assert.match(c, /You stopped your checks[\s\S]*You stopped it/); assert.ok(!c.includes('typecheck'), 'the rest didn’t run')
    await p.run(() => document.querySelector('.side h2 [aria-label^="More for"]').click()); await p.run(() => [...document.querySelectorAll('.mi')].find((x) => x.innerText.startsWith('Project settings')).click())
    const line = `[...document.querySelectorAll('.pro-page *')].filter((x) => x.innerText?.startsWith('Checks before merging') && x.querySelector('.b')).at(-1)?.querySelector('.b')`; await until(p, line, 'its line on the page'); await p.run(`${line}.click()`)
    await until(p, `document.querySelector('.own-set input[data-line]')`, 'from the page of the project'); assert.equal((await p.run(() => document.querySelectorAll('.own-set input[data-line]').length)), 3); await p.key('Escape')
  })
  await test('the effort says how long a turn usually takes, only when it is known', async () => {
    await open('?full&still', 'Fix broken'); await click('[aria-label^=Model]'); await until(p, `document.querySelector('.effort')`, 'the effort')
    const e = () => p.run(() => document.querySelector('.effort-s [aria-checked=true]').title)
    const k = await p.run(() => document.querySelector('[aria-label^=Model]').getAttribute('aria-label'))
    if (/high/i.test(k) && /Opus|Sonnet/.test(k)) assert.match(await e(), /about 4 min a turn/); else assert.ok(!/about/.test(await e()), await e())
  })})
process.exitCode = failed.length ? 1 : 0
