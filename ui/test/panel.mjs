// The Files and Terminal parts of the panel, with the recording: only keys and clicks. One part: node test/panel.mjs terminal
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2]
await withEdge(async (p) => {
  const send = (type, x, y, o) => p.cdp('Input.dispatchMouseEvent', { type, x, y, ...o })
  const spot = async (s, i = 0) => {
    await until(p, `document.querySelectorAll(${JSON.stringify(s)}).length > ${i}`, s)
    return p.run((s, i) => { const e = document.querySelectorAll(s)[i]; e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.left + Math.min(r.width / 2, 60), r.top + r.height / 2] }, s, i)
  }
  const click = async (s, i = 0, { right, mod = 0, times = 1, middle } = {}) => {
    const [x, y] = typeof s === 'string' ? await spot(s, i) : s, button = right ? 'right' : middle ? 'middle' : 'left'
    await send('mouseMoved', x, y, { button: 'none' })
    for (let k = 1; k <= times; k++) { await send('mousePressed', x, y, { button, clickCount: k, modifiers: mod }); await send('mouseReleased', x, y, { button, clickCount: k, modifiers: mod }) }
    await wait(60)
  }
  const n = (s) => p.run((s) => document.querySelectorAll(s).length, s), text = (s) => p.run((s) => document.querySelector(s)?.innerText ?? '', s)
  const there = (s, what = s) => until(p, `document.querySelector(${JSON.stringify(s)})`, what), not = (s) => until(p, `!document.querySelector(${JSON.stringify(s)})`, `no ${s}`)
  const sees = (t, s = 'body') => until(p, `(document.querySelector(${JSON.stringify(s)})?.innerText ?? '').includes(${JSON.stringify(t)})`, `${t} in ${s}`)
  const index = async (s, t) => { const i = await p.run((s, t) => [...document.querySelectorAll(s)].findIndex((e) => e.innerText.trim().split('\n')[0] === t || e.innerText.trim().startsWith(t)), s, t); assert.ok(i >= 0, `${t} in ${s}`); return i }
  const row = async (t, o) => { await until(p, `[...document.querySelectorAll('.tr')].some((e) => e.querySelector('.tr-n')?.innerText.startsWith(${JSON.stringify(t)}))`, `the row ${t}`); const i = await p.run((t) => [...document.querySelectorAll('.tr')].findIndex((e) => e.querySelector('.tr-n')?.innerText.startsWith(t)), t); await click('.tr', i, o) }
  const open = async (q, w = 1440, h = 900) => { await p.size(w, h); await p.open(q); await p.run(() => { window.asked = []; window.heard = (r) => { if (r.cmd === 'file.keep') window.kept = r.args.data; else window.asked.push(r) } }) }
  const task = async (t) => { await there('.nav.task'); await click('.nav.task', await p.run((t) => [...document.querySelectorAll('.nav.task')].findIndex((b) => b.title.startsWith(t)), t)); await wait(150); await until(p, () => { const r = document.querySelector('.review:not(.leaving)'); if (!r) return !!document.querySelector('.chat .box textarea'); [...r.querySelectorAll('.b')].find((b) => b.innerText.trim() === 'Chat')?.click() }, 'the chat'); await wait(150) }
  const menu = () => p.run(`[...document.querySelectorAll('.menu .mi')].map((b) => b.innerText.split('\\n')[0])`)
  const choose = async (t) => { await there('.menu'); const i = (await menu()).indexOf(t); assert.ok(i >= 0, `${t} is in the menu: ${await menu()}`); await click('.menu .mi', i); await wait(100) }
  const at = () => p.run(`document.querySelector('.tr.at .tr-n')?.innerText`), asked = (cmd) => p.run((c) => window.asked.splice(0).filter((r) => r.cmd === c).map((r) => r.args), cmd)
  const ctrl = { ctrl: true }, box = () => p.run(`document.querySelector('.box textarea').value`)
  /// What stands in the terminal that is on the screen. It's drawn in a canvas, so it comes from what the shell was given and said.
  const says = async (t) => { await click('.sh-b', 0, { right: true }); await choose('Select all'); await there('.sh-add'); await click('.sh-add'); await there('.box .chip'); const s = await p.run(() => new TextDecoder().decode(Uint8Array.from(atob(window.kept), (c) => c.charCodeAt(0)))); await p.run(() => document.querySelector('.box .chip-x').click()); await wait(60); if (t) assert.ok(s.includes(t), `${t} in the terminal`); await click('.sh-b'); return s }
  const part = async (name, f) => { if (only && only !== name) return; try { await f() } catch (e) { if (process.env.SHOT) writeFileSync(process.env.SHOT, await p.shot()); throw e } assert.deepEqual(p.errors.splice(0), [], name); console.log(`ok  ${name}`) }

  await part('tree', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=files]'); await there('.tr')
    assert.ok(await n('.tr.ch .pm') > 3, 'the changed files are marked, and their folders are open')
    await row('docs'); await sees('release.md', '.ft-r'); await row('docs'); await until(p, `!document.querySelector('.ft-r').innerText.includes('release.md')`, 'folded')
    // The keys of VS Code's tree.
    await p.run(() => document.querySelector('.ft-r').focus()); await p.key('Home'); assert.equal(await at(), '.github'); await p.key('ArrowDown'); assert.equal(await at(), 'design')
    await p.key('ArrowRight'); await sees('logo.svg', '.ft-r'); await p.key('ArrowRight'); assert.equal(await at(), 'logo.svg'); await p.key('ArrowLeft'); assert.equal(await at(), 'design'); await p.key('ArrowLeft'); await wait(80); assert.ok(!(await text('.ft-r')).includes('logo.svg'))
    await p.key('p'); await p.key('a'); assert.equal(await at(), 'payments'); await p.key('End'); await p.key('Home'); assert.equal(await at(), '.github')
    await p.key('ArrowLeft', ctrl); await wait(100); assert.equal(await n('.tr[aria-expanded=true]'), 0, 'all folded')
    // Several at once.
    await row('package.json'); await row('tsconfig.json', { mod: 8 }); assert.equal(await n('.tr.on'), 4); await row('vite.config.ts', { mod: 2 }); assert.equal(await n('.tr.on'), 5)
    await row('README.md', { right: true }); assert.deepEqual((await menu()), ['Copy 5 paths', 'Add 5 to message', 'Move 5 to a folder', 'Delete 5']); await choose('Add 5 to message'); assert.equal(await n('.box .chip'), 5)
  })

  await part('menu', async () => {
    // What Savrion shows itself opens here, and otherwise in its own program: an editor has nothing to change in it.
    await open('?full&still&seefiles=plan.pdf'); await task('Fix double'); await click('[data-tab=files]'); await row('files'); await row('plan.pdf', { right: true })
    assert.deepEqual((await menu()).slice(0, 3), ['Open', 'Open in its own program', 'Show in folder']); await p.key('Escape')
    await open('?full&still'); await task('Fix double'); await click('[data-tab=files]'); await row('retry.ts', { right: true })
    assert.deepEqual(await menu(), ['Open', 'Show changes', 'Read all changes', 'Open in editor', 'Show in folder', 'Copy path', 'Add to message', 'Rename', 'Move to a folder', 'Delete'])
    await choose('Open in editor'); assert.equal(await p.run('window.edited.at(-1).path'), 'payments/retry.ts'); await row('retry.ts', { right: true }); await choose('Show in folder'); assert.equal(await p.run('window.shown.at(-1).path'), 'payments/retry.ts')
    await row('retry.ts', { right: true }); await choose('Show changes'); await there('.file-d .dl.cur, .file-d .dl'); assert.equal(await p.run(`document.querySelector('[data-tab=changes]').ariaSelected`), 'true')
    await click('[data-tab=files]'); await row('.env', { right: true }); await choose('Add to message'); await sees('A file with secrets can’t go with a message'); assert.equal(await n('.box .chip'), 0)
    await row('.env'); await sees('holds secrets', '.fp')
  })

  await part('find a file', async () => {
    await open('?full&still'); await task('Fix double'); await p.key('p', ctrl); await until(p, `document.activeElement?.placeholder === 'Find a file'`, 'the search'); await p.type('plannr'); await sees('planner.ts', '.ft-r')
    await p.key('Backspace'); await p.key('Backspace'); await p.key('Backspace'); await p.type('nner te'); await until(p, `document.querySelector('.tr .tr-n')?.innerText.startsWith('planner.test.ts')`, 'the best one first')
    assert.ok(!(await p.run(`window.asked.some((r) => r.cmd === 'task.tree' && r.args.folder.startsWith('node_modules/'))`)), 'what Git ignores is never read')
    await p.key('ArrowDown'); await p.key('ArrowDown'); await p.key('Enter'); await there('.fp'); await p.key('Escape'); await until(p, `document.querySelector('.ft-f input').value === ''`, 'empty again'); assert.ok(await n('.tr.dir') > 4)
    await p.type('zzzz'); await sees('No file is called “zzzz”')
  })

  await part('live', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=files]'); await row('src'); await row('retry.ts'); await there('.fp .dl')
    await p.run(() => { document.querySelector('.ft-r').scrollTop = 140; document.querySelector('.fp-s').scrollTop = 200 }); await wait(80)
    const y = () => p.run(() => [...document.querySelectorAll('.tr')].find((e) => e.innerText.startsWith('webhook.ts')).getBoundingClientRect().top), was = await y()
    await p.run(() => window.savrionDemo.touch('Fix double', 'aaa-new.ts')); await wait(150)
    assert.equal(await y(), was, 'a new file above keeps the rest in place'); assert.equal(await p.run(`document.querySelector('.fp-s').scrollTop`), 200); await p.run(() => { document.querySelector('.ft-r').scrollTop = 999 }); await sees('aaa-new.ts', '.ft-r')
    await p.run(() => window.savrionDemo.touch('Fix double', 'aaa-new.ts', true)); await until(p, `!document.querySelector('.ft-r').innerText.includes('aaa-new.ts')`, 'gone again')
    // Another part, another task and back: everything is as it was. The engine started anew: it's asked again.
    await p.run(() => { document.querySelector('.ft-r').scrollTop = 140 }); await wait(50); await click('[data-tab=changes]'); await there('.file'); await click('[data-tab=files]'); await there('.fp .dl'); await wait(100); assert.equal(await p.run(`document.querySelector('.ft-r').scrollTop`), 140); assert.equal(await p.run(`document.querySelector('.fp-s').scrollTop`), 200)
    await asked(''); await p.run(() => window.restart()); await wait(200); const again = (await asked('task.tree')).map((a) => a.folder); assert.ok(again.includes('') && again.includes('src') && again.includes('payments'), 'asked again after a new start')
    await click('[data-tab=changes]'); await wait(100); assert.deepEqual((await asked('task.tree.close')).map((a) => a.folder), [''], 'the engine can stop looking')
  })

  await part('100,000 files', async () => {
    await open('?full&still&manyfiles'); await task('Fix double'); await click('[data-tab=files]'); await row('generated'); await sees('lesson-000003.ts', '.ft-r')
    assert.ok(await n('.tr') < 80, 'only what is in view is drawn')
    const r = await p.run(async () => { const b = document.querySelector('.ft-r'); let worst = 0, t = performance.now(); for (let i = 0; i < 60; i++) { b.scrollTop = (b.scrollHeight / 60) * i; await new Promise(requestAnimationFrame); const x = performance.now(); worst = Math.max(worst, x - t); t = x } return [worst, document.querySelectorAll('.tr').length] })
    assert.ok(r[0] < 120, `the slowest frame while scrolling took ${r[0]} ms`); assert.ok(r[1] < 80)
    await p.run(() => document.querySelector('.ft-r').focus()); await p.key('End'); await wait(100); await p.key('Home'); assert.equal(await at(), '.github')
    await p.key('p', ctrl); await p.type('099998'); await sees('lesson-099998.ts', '.ft-r'); const ms = await p.run(async () => { const t = performance.now(), i = document.querySelector('.ft-f input'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set.call(i, 'lesson 5'); i.dispatchEvent(new Event('input', { bubbles: true })); await new Promise(requestAnimationFrame); await new Promise(requestAnimationFrame); return performance.now() - t }); assert.ok(ms < 600, `finding took ${ms} ms`)
    console.log(`    slowest frame ${Math.round(r[0])} ms, finding in 100,000 ${Math.round(ms)} ms`)
  })

  await part('preview', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=files]'); await row('retry.ts'); await there('.fp .dl'); assert.ok(await n('.fp .dl.ch') > 2, 'changed lines have a mark')
    assert.ok(await n('.fp .dl span span, .fp .dl span i, .fp .dl span b, .fp .dl span u') > 5, 'code has colours')
    // Find in the file, and Ctrl F elsewhere still finds in the chat.
    await click('.fp-s'); await p.key('f', ctrl); await there('.fp .finder'); await p.type('lessons'); await sees(' of ', '.fp .finder'); await p.key('Escape'); await not('.finder'); await click('.box textarea'); await p.key('f', ctrl); await there('.chat .finder'); await p.key('Escape')
    await click('.fp [aria-label=Larger]'); await there('.panel.big'); await p.key('Escape'); await not('.panel.big'); await there('.fp'); await wait(400)
    await row('README.md'); await there('.fp .md table'); assert.ok(await n('.fp .md img.fp-in') === 1, 'its own picture is shown'); await click('.fp [aria-label="Show the text itself"]'); await there('.fp .dl'); await click('.fp [aria-label="Show as a page"]')
    await click('.fp .md .path, .fp .md button', await index('.fp .md .path, .fp .md button', 'the prices')); await there('.fp[aria-label="payments/docs/pricing.md"]')
    await row('docs'); await row('start-night.png'); await there('.fp-pic img'); await sees('1536 by 1024', '.fp footer'); const z = async () => parseInt(await text('.fp-z span')); // It fits itself once more when the panel has its width.
    let fit = await z(); for (let same = 0; same < 4;) { await wait(80); const now = await z(); same = now === fit ? same + 1 : 0; fit = now } assert.ok(fit < 100); await click('.fp-z [aria-label^=Larger]'); await until(p, `parseInt(document.querySelector('.fp-z span').innerText) > ${fit}`, 'larger')
    await click('.fp-z .b', 2); await until(p, `parseInt(document.querySelector('.fp-z span').innerText) === ${fit}`, `back to ${fit}%`); await click('.fp footer .b'); await there('.box .chip img')
    await click('.fp [aria-label="Close the file"]'); await not('.fp')
    // A file of the chat that this task didn't change opens here at its line.
    await task('Where do we'); await click('.md .path'); await there('.fp .dl.cur'); assert.equal(await p.run(`document.querySelector('[data-tab=files]').ariaSelected`), 'true')
  })

  await part('drag', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=files]'); await row('charge.ts'); const i = await index('.tr', 'charge.ts'), [x, y] = await spot('.tr', i), [bx, by] = await spot('.box textarea')
    const drag = async (end) => { await send('mouseMoved', x, y, { button: 'none' }); await send('mousePressed', x, y, { button: 'left', clickCount: 1 }); for (let k = 1; k <= 8; k++) await send('mouseMoved', x + ((bx - x) * k) / 8, y + ((by - y) * k) / 8, { button: 'left', buttons: 1 }); await there('.ft-ghost'); await end(); await wait(80) }
    await drag(async () => { await p.key('Escape'); await not('.ft-ghost'); await send('mouseReleased', bx, by, { button: 'left', clickCount: 1 }) }); assert.equal(await n('.box .chip'), 0, 'Esc gives up')
    await drag(() => send('mouseReleased', bx, by, { button: 'left', clickCount: 1 })); await sees('charge.ts', '.box .chips'); await not('.ft-ghost'); await wait(500); assert.equal(await p.run(() => JSON.parse(Object.entries(localStorage).find(([k]) => k.endsWith(':files'))[1])[0]), 'C:\\Savrion\\copies\\' + (await p.run(`window.asked.find((r) => r.cmd === 'task.tree').args.task`)) + '\\payments\\charge.ts')
  })

  await part('terminal', async () => {
    await open('?full&still'); await task('Fix double'); await p.key('`', ctrl); await sees('A terminal in this task’s copy'); assert.equal((await asked('term.open')).length, 0, 'nothing opens by itself the first time')
    await p.key('Enter'); await there('.sh-x canvas, .sh-x .xterm-rows'); await wait(400); await p.type('echo hello'); await p.key('Enter'); await wait(200)
    const first = await p.run(() => window.asked.splice(0).filter((r) => r.cmd.startsWith('term.'))); assert.equal(first.filter((r) => r.cmd === 'term.open').length, 1); assert.equal(first.filter((r) => r.cmd === 'term.input').map((r) => r.args.data).join(''), 'echo hello\r'); assert.ok(first.some((r) => r.cmd === 'term.ack'), 'says how far it drew')
    await says('hello')
    // Ctrl C stops a program, and copies when something is selected.
    await p.key('c', ctrl); await wait(60); assert.deepEqual((await asked('term.input')).map((a) => a.data), ['\x03']); await click(await p.run(() => { const r = document.querySelector('.sh-x').getBoundingClientRect(); return [r.left + 40, r.top + 10] }), 0, { times: 2 }); await there('.sh-add'); await p.run(() => { navigator.clipboard.writeText = async (t) => { window.copied = t } }); await p.key('c', ctrl); await wait(60); assert.equal((await asked('term.input')).length, 0); assert.ok(await p.run('window.copied')); await not('.sh-add')
    // Keys go to the shell: Esc, Ctrl N and Ctrl K too. Only these are still the app's.
    await p.key('Escape'); await p.key('n', ctrl); await p.key('k', ctrl); await wait(200); assert.equal((await asked('term.input')).map((a) => a.data).join(''), '\x1b\x0e\x0b'); await there('.sh-all'); await p.key('`', ctrl); assert.equal(await p.run(`document.activeElement.tagName + !!document.activeElement.closest('.box')`), 'TEXTAREAtrue'); await p.key('`', ctrl); assert.ok(await p.run(`!!document.activeElement.closest('.sh-x')`))
    // A second one, its name, and closing.
    await click('.sh-h [aria-label="New terminal"]'); await there('.menu code'); assert.deepEqual((await menu()).slice(0, 2), ['New terminal', 'pnpm test']); await choose('New terminal'); await until(p, `document.querySelectorAll('.sh-t').length === 2`, 'two'); await sees('PowerShell 2', '.sh-l')
    await click('.sh-t [role=tab]', 1, { times: 2 }); await there('.sh-l .rename'); await p.type('Dev server'); await p.key('Enter'); await sees('Dev server', '.sh-l'); await wait(100); await says('PS C:')
    await click('.sh-t [role=tab]', 0); await wait(150); await says('hello'); await click('.sh-t', 1, { middle: true }); await until(p, `document.querySelectorAll('.sh-t').length === 1`, 'one again')
    // The output is still there after another part and after another task.
    await click('[data-tab=files]'); await there('.ft'); await click('[data-tab=term]'); await there('.sh-x'); await wait(150); await says('hello'); await task('Where do we'); await task('Fix double'); await there('.sh-x'); await wait(150); await says('hello')
    await asked(''); await p.run(() => window.restart()); await wait(250); assert.equal((await asked('term.attach')).length, 1, 'after a new start it connects again'); await says('hello')
    await click('.sh-b'); await p.type('exit 3'); await p.key('Enter'); await sees('This terminal has ended, with code 3'); await click('.sh-e .b', 1); await sees('A terminal in this task’s copy')
    // In a split, Start again only replaces the one that ended. A command of the project begins in Command Prompt.
    await click('.sh-none .b'); await there('.sh-x'); await wait(300); await click('.sh-b', 0, { right: true }); await choose('Split'); await until(p, `document.querySelectorAll('.sh-p').length === 2`, 'a split'); await wait(300)
    const kept = await p.run(() => window.asked.filter((r) => r.cmd === 'term.attach').at(-1).args.term); await click('.sh-b', 0); await p.type('exit 3'); await p.key('Enter'); await there('.sh-e'); await asked(''); await click('.sh-e .b', 0); await until(p, `!document.querySelector('.sh-e') && document.querySelectorAll('.sh-p').length === 2`, 'still a split'); await wait(200); assert.equal(await n('.sh-t'), 2)
    const again = await p.run(() => window.asked.splice(0)); assert.deepEqual(again.filter((r) => r.cmd === 'term.open').map((r) => r.args.runs), [false]); const shut = again.filter((r) => r.cmd === 'term.close').map((r) => r.args.term); assert.equal(shut.length, 1); assert.notEqual(shut[0], kept)
    await click('.sh-h [aria-label="New terminal"]'); await there('.menu code'); await choose('pnpm test'); await until(p, () => window.asked.some((r) => r.cmd === 'term.input' && r.args.data.includes('pnpm test')), 'the command'); assert.deepEqual((await asked('term.open')).map((a) => a.runs), [true])
  })

  await part('terminal: output', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=term]'); await click('.sh-none .b'); await there('.sh-x'); await wait(400)
    await p.type('flood'); const t0 = Date.now(); await p.key('Enter'); await until(p, () => window.asked.filter((r) => r.cmd === 'term.ack').at(-1)?.args.at > 1_900_000, '2 MB drawn', 20_000); const acks = await asked('term.ack'); assert.ok(acks.every((a, i) => !i || a.at > acks[i - 1].at)); console.log(`    2.3 MB in ${Date.now() - t0} ms, ${acks.length} acks`)
    await wait(200); await says('line 35999')
    // A missing part: the old text goes, and it goes on from there. The same part twice is written once.
    await p.type('count 50'); await p.key('Enter'); await wait(200); await p.key('f', ctrl); await there('.sh .finder'); await p.type('row 5'); await sees('2 of 2', '.sh .finder'); await p.key('Enter'); await sees('1 of 2', '.sh .finder'); await p.key('Escape'); await not('.finder'); assert.ok(await p.run(`!!document.activeElement.closest('.sh-x')`))
    await click('.sh-b', 0, { right: true }); await choose('Clear'); await wait(300); const after = await says('PS C:'); assert.ok(!after.includes('row 49'), 'cleared')
  })

  await part('terminal: paste and links', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=term]'); await click('.sh-none .b'); await there('.sh-x'); await wait(400)
    const paste = (t) => p.run((t) => { const d = new DataTransfer(); d.setData('text/plain', t); document.activeElement.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true })) }, t)
    await asked(''); await paste('echo one\r\n'); await wait(80); assert.equal((await asked('term.input')).map((a) => a.data).join(''), 'echo one', 'it waits for your own Enter'); await p.key('Enter')
    await paste('echo a\necho b\n'); await sees('Paste 2 lines?'); await p.key('Escape'); await not('.dialog'); assert.ok(!(await asked('term.input')).some((a) => a.data.includes('echo a'))); await paste('echo a\necho b\n'); await there('.dialog'); await click('.dialog .b.pri'); await wait(200); assert.equal((await asked('term.input')).map((a) => a.data).join(''), 'echo a\recho b'); await p.key('c', ctrl)
    await p.type('cls'); await p.key('Enter'); await wait(100); await p.type('pnpm lint'); await p.key('Enter'); await wait(300)
    // The file with its line stands on the seventh line.
    const [x, y] = await p.run(() => { const r = document.querySelector('.sh-x .xterm-screen').getBoundingClientRect(), rows = 42; return [r.left + 90, r.top] }), h = await p.run(() => { const r = document.querySelector('.sh-x .xterm-screen').getBoundingClientRect(); return r.height / window.asked.concat(window.old ?? []).filter((q) => q.cmd === 'term.resize' || q.cmd === 'term.open').at(-1)?.args.rows }) || 21
    const link = async (line, dx = 0) => { const at = [x + dx, y + h * (line + 0.5)]; await send('mouseMoved', at[0], at[1] + 1, { button: 'none' }); await wait(150); await click(at); await wait(50); await there('.sh-all'); await click(at, 0, { mod: 2 }) }
    await link(6); await there('.fp'); await there('.fp[aria-label="src/app/planner.ts"]'); await there('.fp .dl.cur')
    await click('[data-tab=term]'); await there('.sh-x'); await wait(150); await click('.sh-b'); await p.type('cls'); await p.key('Enter'); await wait(80); await p.type('pnpm dev'); await p.key('Enter'); await wait(250); await link(5, 60); await sees('Open this website?'); await click('.dialog .b', 1); await wait(80); assert.equal(await p.run('window.opened.at(-1)'), 'https://example.com/docs')
  })

  await part('terminal: two and the agent’s', async () => {
    await open('?full&still'); await task('Fix double'); await click('[data-tab=term]'); await click('.sh-none .b'); await there('.sh-x'); await wait(300)
    await click('.sh-b', 0, { right: true }); await choose('Split'); await until(p, `document.querySelectorAll('.sh-p').length === 2`, 'two next to each other'); await wait(250); await p.type('echo second'); await p.key('Enter'); await wait(100); await there('.sh-p.on')
    await click('.sh-b', 0); await p.type('echo first'); await p.key('Enter'); await wait(120); const i = await p.run(() => window.asked.splice(0).filter((r) => r.cmd === 'term.input').map((r) => [r.args.term, r.args.data])); assert.equal(new Set(i.map((x) => x[0])).size, 2)
    await click('.sh-a'); await there('.sh-c .step'); await click('.sh-c .step .line'); assert.ok(await n('.sh-c .out') >= 1); await click('.sh-h [aria-label="New terminal"]'); await there('.menu code'); await choose('pnpm test'); await until(p, () => window.asked.some((r) => r.cmd === 'term.input' && r.args.data === 'pnpm test\r'), 'the command runs'); await sees('pnpm test', '.sh-l')
  })

  await part('small', async () => {
    await open('?full&still', 900, 620); await task('Fix double'); await p.key('p', ctrl); await there('.panel.over .ft'); await wait(250); await row('0001_start.sql'); await there('.fp'); assert.equal(await n('.ft-t'), 0, 'the file takes the place of the folders'); await click('.fp [aria-label="Back to all files"]'); await there('.ft-t')
    await click('[data-tab=term]'); await click('.sh-none .b'); await there('.panel.over .sh-x'); await wait(200); await p.key('Escape'); await there('.panel.over')
    await open('?full&still&noshell'); await task('Fix double'); await click('[data-tab=term]'); await click('.sh-none .b'); await sees('Savrion can’t open a terminal.')
  })
})
