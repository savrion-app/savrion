// Code in answers: the file name, line numbers, + and − lines, Copy, Open in your editor, folding with a click, and
// "Ask about this" on selected text. With SHOTS=<folder> it also saves pictures of every state, dark and light, wide and narrow.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`), text = (s) => p.run(`document.querySelector(${str(s)})?.innerText.replace(/\\s+/g, ' ').trim() ?? ''`)
  // `inside`: only in that element, such as one block of code.
  const spot = (s, t = '', inside = 'document') => `[...(${inside}).querySelectorAll(${str(s)})].find((e) => e.checkVisibility() && [e.ariaLabel, e.innerText, e.title].some((x) => (x || '').trim().startsWith(${str(t)})))`
  const at = async (s, t, inside) => { await until(p, spot(s, t, inside), `${s} ${t}`); return p.run(`(() => { const r = ${spot(s, t, inside)}.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`) }
  const mouse = (type, [x, y], o = {}) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const click = async (s, t, times = 1, inside) => { const xy = await at(s, t, inside); await mouse('mouseMoved', xy, { button: 'none' }); for (let k = 1; k <= times; k++) { await mouse('mousePressed', xy, { button: 'left', clickCount: k }); await mouse('mouseReleased', xy, { button: 'left', clickCount: k }) } await wait(120) }
  const hover = async (s, t, inside) => { await mouse('mouseMoved', await at(s, t, inside), { button: 'none' }); await wait(250) }
  const shot = async (name) => { if (!shots) return; await wait(400); writeFileSync(join(shots, name + '.png'), await p.shot()) }
  // The block of an answer, by the words of its header, brought into the middle of the chat.
  // A change is asked for as `diff:` and its file.
  const box = (head) => `[...document.querySelectorAll('[data-chat] .codebox')].find((b) => b.classList.contains('diff') === ${head.startsWith('diff:')} && b.querySelector('.cb-name, .cb-lang')?.innerText.trim() === ${str(head.replace(/^diff:/, ''))})`
  // The chat draws only what can be seen: it looks from the top down, a few times, as the chat may still settle at its end.
  const show = async (head, where = 'center') => {
    for (let t = 0; t < 4 && !(await p.run(`!!(${box(head)})`)); t++) await p.run(`(async () => { const c = document.querySelector('[data-chat]'), frame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r))); c.scrollTop = 0; await frame(); await frame(); for (let i = 0; i < 80 && !(${box(head)}); i++) { c.scrollTop += 400; await frame() } })()`)
    await until(p, box(head), head); await p.run(`${box(head)}.scrollIntoView({ block: ${str(where)} })`); await wait(250)
  }
  // Folding is checked while it moves. A computer can have animations turned off, as on a Windows server: ask for them.
  const open = async (q, title, { w = 1366, h = 820, theme = 'dark' } = {}) => {
    await p.size(w, h); await p.media({ 'prefers-color-scheme': theme, 'prefers-reduced-motion': 'no-preference' }); await p.open(`?full&still&codes&${q}`)
    await until(p, spot('.nav.task', title), title)
    const came = `document.querySelector('.title h1')?.innerText.startsWith(${str(title)}) && document.querySelector('.dock')`
    await click('.nav.task', title); await until(p, came, 'the chat').catch(async () => { await click('.nav.task', title); await until(p, came, 'the chat') })
    await until(p, `document.querySelector('[data-chat] .codebox .cl .h-k')`, 'coloured code')
    await p.run(() => { window.edited = []; window.copied = []; navigator.clipboard.writeText = async (t) => { window.copied.push(t) } })
  }
  const part = async (name, f) => { await f(); assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('a file with its name, numbers and Copy', async () => {
    await open('', 'Code in answers')
    await show('vite.config.ts')
    const b = await p.run(`(() => { const b = ${box('vite.config.ts')}; return { cls: b.className, head: b.querySelector('.codebox-h').innerText.replace(/\\s+/g, ' ').trim(), first: b.querySelector('.cl').dataset.n, lines: b.querySelectorAll('.cl').length, sel: b.querySelector('pre').innerText.split('\\n')[0] } })()`)
    // The agent didn't say where in the file it starts, so there are no numbers that could pass for the file's own.
    assert.doesNotMatch(b.cls, /\bnum\b/); assert.match(b.head, /^vite\.config\.ts Copy$/, 'the name and a labelled Copy')
    assert.equal(b.first, undefined); assert.equal(b.lines, 10)
    assert.equal(b.sel, "import { defineConfig } from 'vite'", 'the numbers aren’t part of the text')
    const vite = box('vite.config.ts')
    await hover('.copy-w', 'Copy', vite); await shot('code-file-hover-copy')
    await click('.copy-w', 'Copy', 1, vite); await until(p, spot('.copy-w', 'Copied', vite), 'Copied')
    const c = await p.run('window.copied'); assert.equal(c.length, 1); assert.match(c[0], /^import \{ defineConfig \}/)
    await shot('code-file-copied')
    // The name is a file of the project: a click shows it next to the chat.
    assert.equal(await p.run(`${vite}.querySelectorAll('.codebox-h .path[data-file="vite.config.ts"]').length`), 1)
  })

  await part('a change: + and − lines with their own numbers', async () => {
    await show('diff:vite.config.ts')
    const d = await p.run(`(() => { const b = ${box('diff:vite.config.ts')}; return { cls: b.className, head: b.querySelector('.codebox-h').innerText.replace(/\\s+/g, ' ').trim(), rows: [...b.querySelectorAll('.cl')].map((l) => [l.className.replace('cl', '').trim(), l.dataset.n]) } })()`)
    assert.match(d.cls, /\bdiff\b/); assert.match(d.head, /vite\.config\.ts \+3 −2 Copy/, 'the file from the --- and +++ lines, and how much changed')
    assert.deepEqual(d.rows.slice(0, 6), [['', '12'], ['add', '13'], ['', '14'], ['del', '14'], ['add', '15'], ['', '16']])
    assert.deepEqual(d.rows[6], ['hunk', '⋯'], 'a second part of the file has a line between')
    await shot('code-diff')
  })

  await part('a long file folds, and opens smoothly', async () => {
    await show('src/billing/plans.ts', 'start')
    const sel = box('src/billing/plans.ts')
    assert.match(await p.run(`${sel}.className`), /folded/)
    assert.equal(await p.run(`${sel}.querySelectorAll('.cl').length`), 16, 'only the first lines are drawn')
    assert.equal(await p.run(`${sel}.querySelector('.cb-more').innerText.trim()`), 'Show 50 more lines')
    await shot('code-long-folded')
    await hover('.cb-more', 'Show', sel); await shot('code-long-folded-hover')
    // A fast double click opens and closes once each: it ends where it began, and nothing breaks.
    await click('.cb-more', 'Show', 2, sel); await wait(400)
    assert.equal(await p.run(`${sel}.querySelectorAll('.cl').length`), 16)
    await show('src/billing/plans.ts', 'start')
    await click('.cb-more', 'Show', 1, sel); await until(p, `${sel}.querySelectorAll('.cl').length === 66`, 'every line')
    // It grows from where it was: an animation runs for a moment, then the whole file stands there.
    assert.equal(await p.run(`${sel}.querySelector('.cb-b').getAnimations().length`), 1, 'it grows')
    await wait(400)
    assert.equal(await p.run(`${sel}.querySelector('.cb-more').getAttribute('aria-expanded')`), 'true')
    await shot('code-long-open')
    // Keyboard: Enter on the button folds it again.
    await p.run(`${sel}.querySelector('.cb-more').focus()`); await p.key('Enter'); await until(p, `${sel}.querySelectorAll('.cl').length === 16`, 'folded by the keyboard')
    assert.equal(await p.run(`document.activeElement.classList.contains('cb-more')`), true, 'focus stays on the button')
  })

  await part('commands and output stay plain', async () => {
    await show('Shell')
    const sh = await p.run(`(() => { const b = ${box('Shell')}; return { cls: b.className, n: b.querySelector('.cl').dataset.n ?? null } })()`)
    assert.doesNotMatch(sh.cls, /\bnum\b/, 'a command has no numbers'); assert.equal(sh.n, null)
    await show('Code')
    const log = await p.run(`(() => { const b = ${box('Code')}; return b.className })()`)
    assert.doesNotMatch(log, /\bnum\b/)
    // A name in the first line goes to the top, and is drawn once.
    await show('scripts/seed.py')
    const py = await p.run(`(() => { const b = ${box('scripts/seed.py')}; return { first: b.querySelector('pre').innerText.split('\\n')[0], n: b.querySelector('.cl').dataset.n } })()`)
    assert.equal(py.first, 'from app import db'); assert.equal(py.n, undefined, 'no start line, no numbers')
    await show('Shell'); await shot('code-command')
  })

  await part('Open in your editor', async () => {
    await show('vite.config.ts')
    await click('.codebox-h .b', 'Open in your editor', 1, box('vite.config.ts')); await wait(150)
    const ed = await p.run('window.edited'); assert.equal(ed.length, 1); assert.equal(ed[0].path, 'vite.config.ts'); assert.ok(ed[0].task)
    assert.equal(ed[0].line, undefined, 'the agent named no line, so the file opens at the top')
    // A change opens at its first changed line: `@@ -12,5 +12,6 @@`, one line of context, then the new line 13.
    await show('diff:vite.config.ts'); await click('.codebox-h .b', 'Open in your editor', 1, box('diff:vite.config.ts')); await wait(150)
    const at = await p.run('window.edited.at(-1)'); assert.equal(at.path, 'vite.config.ts'); assert.equal(at.line, 13)
    await show('vite.config.ts')
    // By keyboard: Tab goes from the name to Open in your editor, then to Copy.
    await p.run(`${box('vite.config.ts')}.querySelector('.codebox-h .path').focus()`); await p.key('Tab')
    assert.equal(await p.run(`document.activeElement.getAttribute('aria-label')`), 'Open in your editor'); await shot('code-editor-focus')
    await p.key('Tab'); assert.equal(await p.run(`document.activeElement.innerText.trim()`), 'Copy')
  })

  await part('right click and a copy that fails', async () => {
    await show('vite.config.ts')
    const [x, y] = await p.run(`(() => { const r = ${box('vite.config.ts')}.querySelectorAll('.cl')[4].getBoundingClientRect(); return [r.x + 120, r.y + r.height / 2] })()`)
    await p.run(() => getSelection().removeAllRanges())
    await mouse('mousePressed', [x, y], { button: 'right', clickCount: 1 }); await mouse('mouseReleased', [x, y], { button: 'right', clickCount: 1 })
    await until(p, `document.querySelector('.menu')`, 'the menu')
    const items = await p.run(`[...document.querySelectorAll('.menu .mi')].map((b) => b.innerText.split('\\n')[0])`)
    assert.ok(items.includes('Copy the code') && items.includes('Ask about this code'), items.join())
    await shot('code-right-click')
    await p.key('Escape'); await until(p, `!document.querySelector('.menu')`, 'closed')
    await p.run(() => { navigator.clipboard.writeText = () => Promise.reject(new Error('no')) })
    await click('.copy-w', 'Copy', 1, box('vite.config.ts'))
    await until(p, `document.body.innerText.includes('Couldn’t copy')`, 'it says so')
    assert.equal(await p.run(`${box('vite.config.ts')}.querySelector('.copy-w').innerText.trim()`), 'Copy', 'no tick when it failed')
    await shot('code-copy-failed')
  })

  await part('Ask about this, on selected text', async () => {
    await p.run(() => { navigator.clipboard.writeText = async (t) => { window.copied.push(t) }; for (const b of document.querySelectorAll('.toast [aria-label=Close]')) b.click() })
    await show('vite.config.ts')
    // Select a few words of the answer, as a mouse does.
    await p.run(`(() => { const p = [...document.querySelectorAll('[data-chat] .r-say .md p')].find((e) => e.innerText.startsWith('The rest are defaults')); const r = document.createRange(); r.setStart(p.firstChild, 0); r.setEnd(p.firstChild, 'The rest are defaults'.length); getSelection().removeAllRanges(); getSelection().addRange(r) })()`)
    await until(p, `document.querySelector('.quote')`, 'the bar over the selection')
    assert.equal(await text('.quote'), 'Ask about this Copy')
    // It stands above the selection, so the words stay readable.
    assert.equal(await p.run(`document.querySelector('.quote').getBoundingClientRect().bottom <= getSelection().getRangeAt(0).getBoundingClientRect().top`), true)
    await shot('code-ask-about-this')
    await click('.quote .b', 'Ask about this')
    // A card above the box, as in ChatQuote.png; the box itself stays free for your question.
    await until(p, `document.querySelector('.dock .qc')`, 'quoted above the box')
    assert.equal(await text('.dock .qc span'), 'The rest are defaults')
    assert.equal(await p.run(`document.querySelector('.dock textarea').value`), '', 'the box holds only your own words')
    assert.equal(await p.run(`document.activeElement === document.querySelector('.dock textarea')`), true, 'and you can write on at once')
    assert.equal(await n('.quote'), 0)
    await p.type('Which ones?'); await shot('code-asked')
    // A second quote comes under the first, and your words stay.
    await p.run(`(() => { const p = [...document.querySelectorAll('[data-chat] .r-say .md p')].find((e) => e.innerText.startsWith('The rest are defaults')); const r = document.createRange(); r.setStart(p.firstChild, 'The rest are '.length); r.setEnd(p.firstChild, 'The rest are defaults that already matched yours'.length); getSelection().removeAllRanges(); getSelection().addRange(r) })()`)
    await until(p, `document.querySelector('.quote')`, 'the bar again'); await click('.quote .b', 'Ask about this')
    await until(p, `document.querySelectorAll('.dock .qc').length === 2`, 'two cards')
    assert.equal(await p.run(`document.querySelector('.dock textarea').value`), 'Which ones?')
    await shot('code-asked-two')
    // The cross takes one out; Backspace at the start of the box takes the last one.
    await click('.dock .qc .b', 'Take this quote out'); await until(p, `document.querySelectorAll('.dock .qc').length === 1`, 'one card')
    assert.equal(await text('.dock .qc span'), 'defaults that already matched yours')
    await p.run(`(() => { const t = document.querySelector('.dock textarea'); t.focus(); t.setSelectionRange(0, 0) })()`); await p.key('Backspace')
    await until(p, `!document.querySelector('.dock .qc')`, 'no card'); assert.equal(await p.run(`document.querySelector('.dock textarea').value`), 'Which ones?')
    await p.run(`(() => { const t = document.querySelector('.dock textarea'); t.select() })()`); await p.key('Backspace')
    // Copy from the same bar.
    await p.run(`(() => { const c = [...document.querySelectorAll('[data-chat] .codebox .cl')].find((l) => l.innerText.includes('sourcemap')); const r = document.createRange(); r.selectNodeContents(c); getSelection().removeAllRanges(); getSelection().addRange(r) })()`)
    await until(p, `document.querySelector('.quote')`, 'the bar over selected code')
    await click('.quote .b', 'Copy')
    const c = await p.run('window.copied'); assert.equal(c.at(-1).trim(), 'sourcemap: true,', 'selected code is copied without its number')
  })

  await part('a link whose address stands below it, while the answer comes in', async () => {
    await open('', 'Code in answers')
    await p.run((t) => savrionDemo.stream('Code in answers', t, 6, 16), 'See [the guide][1] for more.\n\nSome other words here.\n\nAnd a last part.\n\n[1]: https://example.com/guide/start\n')
    // The chat isn't opened again: that always drew it right.
    const guide = `[...document.querySelectorAll('[data-chat] .md p')].findLast((e) => e.innerText.startsWith('See '))`
    await until(p, guide, 'the answer'); await wait(500)
    assert.deepEqual(await p.run(`(() => { const e = ${guide}; return [e.innerText.includes('['), e.querySelector('a')?.getAttribute('href') ?? ''] })()`), [false, 'https://example.com/guide/start'])
  })

  for (const theme of ['dark', 'light']) for (const w of [1366, 900]) {
    await part(`pictures, ${theme} ${w}`, async () => {
      await open('', 'Code in answers', { w, theme })
      const tag = `${theme}-${w}`
      await show('vite.config.ts', 'start'); await shot(`code-${tag}-file`)
      await show('diff:vite.config.ts'); await shot(`code-${tag}-diff`)
      await show('src/billing/plans.ts', 'center'); await shot(`code-${tag}-long-folded`)
      await click('.cb-more', 'Show', 1, box('src/billing/plans.ts')); await wait(500); await show('src/billing/plans.ts', 'end'); await shot(`code-${tag}-long-open`)
      await show('Shell', 'center'); await shot(`code-${tag}-command-log`)
    })
  }
})
