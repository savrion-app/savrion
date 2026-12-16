// Pull requests, issues, and from a task to GitHub: with the real mouse and the real keys of Edge. Nothing goes to GitHub: the
// recording answers, and `window.said` has what the window asked the engine.
// Run one part with: node test/pulls.mjs merge
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), there = (s) => until(p, `document.querySelector(${str(s)})`, s), not = (s) => until(p, `!document.querySelector(${str(s)})`, 'no ' + s)
  const text = (s, i = 0) => p.run(`[...document.querySelectorAll(${str(s)})].at(${i})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const click = async (s, i = 0) => {
    const [x, y] = await p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`)
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button: 'left', clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  /// The button with these words.
  const press = async (t, s = 'main, .dialog') => { const q = `[...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]).findIndex((b) => b.innerText.trim().startsWith(${str(t)}))`; await until(p, `${q} >= 0`, `the button ${t}`); await p.run(`(() => { const l = [...document.querySelectorAll(${str(s)})].flatMap((e) => [...e.querySelectorAll('button')]); document.querySelectorAll('[data-press]').forEach((e) => e.removeAttribute('data-press')); l[${q}].setAttribute('data-press', '') })()`); await click('[data-press]') }
  const asked = (cmd) => p.run(`(window.said ??= []).filter((r) => r.cmd === ${str(cmd)})`), posts = async () => (await Promise.all(['github.post', 'github.merge', 'task.pull', 'task.push'].map(asked))).flat()
  /// `hub`: in the overview, where the sidebar has no tasks.
  const open = async (q = '?full&still', hub = true) => { await p.size(1440, 900); await p.open(q); await there('.side'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); if (hub) { await click('.side > .nav', 2); await there('.views') } else await there('.nav.task') }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }
  const row = (t) => p.run(`(() => { const l = [...document.querySelectorAll('.ov-line')], i = l.findIndex((b) => b.innerText.includes(${str(t)})); return i })()`)

  await part('list', async () => {
    await open(); await click('.views button', 1); await there('.ov-need.open')
    assert.match(await text('.ov-need.open'), /Add CSV export.*Refund mail fails/); assert.match(await text('.views button[aria-current]'), /Pull requests 4/)
    assert.ok((await p.run(`document.querySelector('.ov-need.open .ov-n').innerText`)).includes('#412'))
    await p.key('j'); assert.ok(!(await text('.ov-need.open')).includes('CSV')); await p.key('k'); assert.match(await text('.ov-need.open'), /CSV/)
    // Search in the title bar.
    await p.key('/'); await p.type('swap a'); await until(p, `document.querySelectorAll('.ov-run').length === 1`, 'one found'); await p.key('Escape'); await until(p, `document.querySelectorAll('.ov-run').length > 2`, 'all again')
    await click('.ov-fold'); await sees('Merged by mira')
    // The same filter holds for the three views.
    await click('.side .nav[aria-pressed]', 1); await there('.ov-chip'); const chip = await text('.ov-chip'); await click('.views button', 2); assert.equal(await text('.ov-chip'), chip); await click('.views button', 0); assert.equal(await text('.ov-chip'), chip)
    assert.deepEqual(await posts(), [])
  })

  await part('review', async () => {
    await open(); await click('.views button', 1); await click('.ov-line', await row('Give back')); await click('.ov-need.open .ov-n'); await there('.gh-p .sect')
    assert.equal(await n('main img'), 0, 'no picture of a stranger'); assert.equal(await n('main script'), 0); await sees('<script>')
    assert.match(await text('.review-l'), /High risk.*sends money back/)
    // A comment on a line stays here until you answer.
    await click('.sect .num', 5); await there('.comment textarea'); await p.type('Why not here?'); await p.key('Enter'); await sees('not posted yet'); assert.deepEqual(await posts(), [])
    await p.run(`document.activeElement.blur()`); await p.key('s'); await there('.dialog'); assert.match(await text('.dialog'), /Goes to tide\/tidepool #418 as sam/); assert.match(await text('.dialog'), /Why not here\?/)
    await p.key('Escape'); await not('.dialog'); assert.deepEqual(await posts(), [])
    await p.key('s'); await there('.dialog textarea'); await p.type('Almost there')
    // A fast second click posts it once.
    await p.run(`(() => { const b = [...document.querySelectorAll('.dialog .b')].at(-1); b.click(); b.click() })()`); await not('.dialog'); const [one, ...more] = await posts()
    assert.equal(more.length, 0); assert.deepEqual([one.args.post.kind, one.args.post.text, one.args.post.lines.length, one.args.repo], ['changes_asked', 'Almost there', 1, 'tide/tidepool'])
    // An answer to a comment.
    await press('Answer', '.gh-talk'); await p.type('Clear now'); await p.key('Enter', { ctrl: true }); await sees('Your answer is on GitHub'); assert.deepEqual((await posts()).at(-1).args.post.text, 'Clear now')
  })

  // Someone pushes after you read it. The page has the new commit by itself, and no button is for that before you looked.
  await part('pushed', async () => {
    const at = async () => { await click('.views button', 1); const i = await row('Give back'); if (i >= 0) await click('.ov-line', i); await click('.ov-need.open .ov-n'); await there('.gh-p .sect') }
    await open('?full&still&ghpush'); await at(); assert.ok(!(await text('.gh-p')).includes('new commits')); await click('.side > .nav', 2); await at(); await sees('There are new commits since you looked')
    await press('Approve', '.bar'); await sees('Look at them first'); await wait(200); assert.equal(await n('.dialog'), 0); await p.run(`document.activeElement.blur()`); await p.key('s'); await wait(200); assert.equal(await n('.dialog'), 0); assert.deepEqual(await posts(), [])
    await press('I’ve seen them', '.gh-p'); await press('Approve', '.bar'); await there('.dialog'); await p.run(`[...document.querySelectorAll('.dialog .b')].at(-1).click()`); await not('.dialog'); const [one] = await posts(); assert.deepEqual([one.args.post.kind, one.args.post.head], ['approved', 'f'.repeat(40)])
  })

  await part('merge', async () => {
    await open(); await click('.views button', 1); await click('.ov-line', await row('Faster first')); await until(p, `document.querySelector('.ov-need.open')?.innerText.includes('Faster first')`, 'its row open'); await wait(300); await click('.ov-need.open .ov-n'); await there('.gh-mb')
    // The file that matters comes first.
    await press('Merge into main', '.bar'); assert.deepEqual(await posts(), []); await sees('Read the files that matter first')
    await p.run(`document.activeElement.blur()`); await p.key('e'); await sees('The file that matters is read'); await press('Merge into main', '.bar'); await sees('Merges into main in'); assert.equal((await asked('github.merge')).length, 1)
    await p.key('z'); await sees('Not merged'); await there('.gh-mb'); assert.equal((await asked('github.merge.undo')).length, 1)
    await click('.gh-mb .b', -1); await there('.gh-mb .menu'); await click('.gh-mb .mi', 1); await press('Merge into main', '.bar'); assert.equal((await asked('github.merge'))[1].args.way, 'merge')
    await until(p, `document.querySelector('.review > .bar').innerText.includes('Merged by you')`, 'the merge', 15_000)
    // While CI runs, the click counts for later.
    await click('.side > .nav', 2); await click('.views button', 1); await p.run(`[...document.querySelectorAll('.ov-run .ov-n')].find((b) => b.innerText.includes('Move the calendar')).click()`); await press('Merge when CI passes', '.bar'); await sees('isn’t done yet'); assert.equal((await asked('github.merge')).at(-1).args.when_passed, true)
    await press('Don’t merge', '.bar'); await there('.gh-mb')
  })

  await part('failed', async () => {
    await open(); await click('.views button', 1); await click('.ov-need.open .ov-n'); await there('.gh-err pre'); assert.match(await text('.gh-err'), /refund-mail\.test\.ts:15.*line 2,871 of 2,914.*AssertionError/)
    await press('Open full log'); await there('.gh-log .dl'); assert.match(await text('.gh-log'), /AssertionError/); await p.key('Escape'); await not('.gh-log')
    await p.key('f'); await there('.gh-s .box textarea'); await there('.gh-q-h:not([disabled])'); await click('.gh-q-h'); await there('.gh-q pre'); assert.match(await text('.gh-q pre'), /expected 4800/); assert.match(await text('.gh-s'), /Nothing is pushed before you do it/)
    await p.run(`document.querySelector('.gh-s .box textarea').focus()`); await p.key('Enter'); await there('[data-chat]'); const [t] = await asked('github.task'); assert.ok(t.args.pull && t.args.number === 412 && t.args.quote && !t.args.text.includes('AssertionError'), 'the words of GitHub are not yours')
    assert.deepEqual(await posts(), [])
  })

  await part('issues', async () => {
    await open(); await click('.views button', 2); await there('.is-c'); await sees('Three parents called'); assert.equal(await n('.is-p textarea'), 2)
    await click('.is-add'); await p.type('The mail says which lesson'); await p.run(`document.querySelector('.is-x').scrollTop = 0`); await wait(700); await click('.is-g .pri'); await there('[data-chat]')
    const [t] = await asked('github.task'); assert.ok(!t.args.pull && t.args.number === 389); assert.match(t.args.text, /the 2 points I picked/); assert.ok(t.args.text.includes('The mail says which lesson') && !t.args.text.includes('euro sign')); assert.deepEqual(await posts(), [])
    await click('.side > .nav', 2); await click('.views button', 2); await p.key('j'); await wait(200); await click('.gh-find input'); await p.type('https://github.com/tide/tidepool/issues/397'); await until(p, `document.querySelectorAll('.is-l').length === 1`, 'a link finds it'); await p.key('Escape')
    // A new issue goes nowhere before its button.
    await press('New issue', '.title'); await there('.gh-w'); await p.type('The menu is slow'); await p.key('Escape'); await not('.gh-w'); assert.deepEqual(await posts(), [])
    await press('New issue', '.title'); assert.equal(await p.run(`document.querySelector('.gh-w input').value`), 'The menu is slow'); await press('Post it on GitHub'); await not('.gh-w'); assert.equal((await posts())[0].args.post.title, 'The menu is slow'); await sees('The menu is slow')
  })

  const fix = async (q) => { await open(q, false); await p.run(`[...document.querySelectorAll('.nav.task')].find((x) => x.title.startsWith('Fix double')).click()`); await there('.review .bar'); await press('Pull request', '.bar'); await there('.gh-steps'); await until(p, `document.querySelectorAll('.gh-text > div').length > 2`, 'the text') }
  await part('send', async () => {
    await fix('?full&still&ghform'); await sees('.env.local'); await sees('your first message'); await click('.gh-file.check', 1); await sees('Left out')
    await press('See what is posted'); assert.match(await text('.gh-posted'), /What changed.*charged twice.*On a phone/); await press('Change it')
    await click('.gh-grow.big'); await p.key('a', { ctrl: true }); await p.type('Charge once'); await press('Add', '.gh-ppl'); await click('.gh-ppl .mi')
    // It's all there when you come back.
    await press('Back to the chat'); await there('[data-chat]'); await p.run(`[...document.querySelectorAll('.b')].find((b) => /Review|review/.test(b.innerText))?.click()`); await there('.review .bar'); await press('Pull request', '.bar'); await there('.gh-steps'); await until(p, `document.querySelector('.gh-grow.big')?.value === 'Charge once'`, 'the title'); assert.deepEqual(await posts(), [])
    await p.run(`(() => { const b = [...document.querySelectorAll('.gh-send > .bar .b')].at(-1); b.click(); b.click() })()`); await there('.gh-p'); const [one, ...more] = await posts()
    assert.equal(more.length, 0); assert.deepEqual([one.args.title, one.args.reviewers, one.args.leave.length, one.args.into, one.args.repo], ['Charge once', ['mira'], 1, 'main', 'tide/tidepool']); assert.ok(one.args.text.includes('## Checked'))
    assert.match(await text('.title h1'), /Charge once/)
  })
  await part('theirs', async () => {
    await fix('?full&still&ghtheirs'); await p.run(`document.activeElement.blur()`); await p.key('Enter', { ctrl: true }); await there('.gh-theirs'); await sees('Mira pushed to this branch before you'); assert.equal((await posts()).length, 1)
    await press('Use the branch'); assert.match(await p.run(`document.querySelector('.gh-row input').value`), /-2$/)
    // A second press right after the first counts as the same one.
    await wait(500); await p.key('Enter', { ctrl: true }); await there('.gh-p')
  })

  await part('number', async () => {
    await open(undefined, false); await p.run(() => [...document.querySelectorAll('.nav.task')].find((b) => b.title.startsWith('Upgrade')).click()); await there('textarea'); await click('textarea')
    await p.type('Does this solve #38'); await until(p, `document.querySelectorAll('.pmt-i').length > 1`, 'the numbers'); assert.match(await text('.pmt-i.on'), /^#38/)
    await p.type('9'); await until(p, `document.querySelectorAll('.pmt-i').length === 1`, 'one number'); assert.match(await text('.pmt-i'), /A refund shows the amount twice/)
    await p.key('Enter'); await not('.pmt'); assert.equal(await p.run(`document.querySelector('textarea').value`), 'Does this solve #389 ')
    assert.deepEqual((await asked('github.quote'))[0].args.part, { is: 'issue', number: 389, picked: [] }); assert.deepEqual(await posts(), [])
    // A heading and a number that isn't there are just text.
    await p.type('and # one'); await not('.pmt'); await p.type(' #99999'); await wait(200); assert.equal(await n('.pmt'), 0)
  })

  await part('connect', async () => {
    await open('?full&still&ghout'); await click('.views button', 1); await press('Connect GitHub'); await there('.gh-c'); await press('Open GitHub'); await sees('3F7A-91CD'); await p.key('Escape'); await not('.gh-c'); assert.equal((await asked('github.signin.stop')).length, 1)
    await open('?full&still&ghmissing'); await click('.views button', 1); await press('Connect GitHub'); await sees('Get GitHub’s own program'); await p.key('Escape')
    await open('?full&still&ghoffline'); await click('.views button', 1); await there('.gh-strip'); await sees('No internet'); await there('.ov-need'); await press('Try now'); await open('?full&still&ghwait'); await click('.views button', 2); await sees('GitHub asks for a break')
    await open('?full&still&ghnone'); await click('.views button', 1); await sees('None of your projects is on GitHub')
  })
})
