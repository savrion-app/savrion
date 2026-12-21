// Automations: the list, a new one, changing one, its runs, and everything with the keys. With the real mouse and the real keys of Edge.
// Run one part with: node test/autos.mjs new
import assert from 'node:assert/strict'
import { until, wait, withEdge } from './edge.mjs'

const only = process.argv[2], str = JSON.stringify
await withEdge(async (p) => {
  const sees = (t) => until(p, `document.body.innerText.includes(${str(t)})`, t), there = (s) => until(p, `document.querySelector(${str(s)})`, s), not = (s) => until(p, `!document.querySelector(${str(s)})`, 'no ' + s)
  const text = (s, i = 0) => p.run(`[...document.querySelectorAll(${str(s)})].at(${i})?.innerText.replace(/\\s+/g, ' ').trim() ?? null`), n = (s) => p.run(`document.querySelectorAll(${str(s)}).length`)
  const click = async (s, i = 0, { right } = {}) => {
    const [x, y] = await p.run(`(() => { const e = [...document.querySelectorAll(${str(s)})].at(${i}); if (!e) throw new Error('Not there: ' + ${str(s)}); e.scrollIntoView({ block: 'nearest' }); const r = e.getBoundingClientRect(); return [r.x + r.width / 2, r.y + r.height / 2] })()`), button = right ? 'right' : 'left'
    const send = (type, more) => p.cdp('Input.dispatchMouseEvent', { type, x, y, button, clickCount: 1, ...more })
    await send('mouseMoved', { button: 'none' }); await send('mousePressed'); await send('mouseReleased'); await wait(80)
  }
  const choose = async (t) => { const l = await p.run(`[...document.querySelectorAll('.menu .mi')].map((b) => b.querySelector('b').innerText)`), i = l.indexOf(t); assert.ok(i >= 0, `${t} is in the menu: ${l}`); await click('.menu .mi', i) }
  const radio = async (t) => { const l = await p.run(`[...document.querySelectorAll('.au-pop [role=radio]')].map((b) => b.innerText)`), i = l.indexOf(t); assert.ok(i >= 0, `${t}: ${l}`); await click('.au-pop [role=radio]', i) }
  const asked = (cmd) => p.run(`(window.said ??= []).splice(0)`).then((l) => l.filter((r) => r.cmd === cmd))
  const open = async (q = '?full&autos&still', kept = false) => { await p.size(1440, 900); await p.open(q, kept); await there('.side'); await until(p, 'document.documentElement.dataset.parts !== undefined', 'the screens'); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }); await click('.side > .nav', 3); await there('.au, .au-empty') }
  const part = async (name, f) => { if (only && only !== name) return; const t = Date.now(); await f(); assert.deepEqual(p.errors, [], name); console.log(`${name}: good, ${Math.round((Date.now() - t) / 100) / 10} s`) }

  await part('list', async () => {
    await open(); await there('.au-run')
    assert.match(await text('.side .nav.on'), /Automations 1 failed/)
    assert.match(await text('[data-auto=au1]'), /Every hour on weekdays.*Failed 2 times in a row/)
    assert.match(await text('[data-auto=au3]'), /How should cancelled lessons look\?.*Answer/)
    // Under its name each row says when it starts, where, and what it may do. An event says what starts it, and the bars have a key.
    assert.match(await text('[data-auto=au1] .au-sub'), /^Every hour on weekdays next .+ tidepool ask, then act$/)
    // When it comes next stands after when it starts; an event has no time, and its title says what starts it.
    assert.equal(await text('[data-auto=au4] .c-next'), null); assert.match(await p.run(`document.querySelector('[data-auto=au4] .c-st').title`), /^When something in docs changes$/)
    assert.match(await text('[data-auto=au1] .c-next'), /^next /)
    assert.equal(await text('[data-auto=au5] .c-next'), 'off'); assert.equal(await text('[data-auto=au5] .c-may'), 'do anything'); assert.equal(await text('[data-auto=au1] .c-pro'), 'tidepool')
    assert.equal(await p.run(`document.querySelector('[data-auto=au4] .c-ag').title`), 'Claude, Opus 5.5, high')
    assert.match(await text('.au-keyrow'), /Last 7 runs did something nothing to do failed/)
    // A failed run is a cross, not only a colour, and the trigger text is whole.
    assert.ok(await n('[data-auto=au1] .au-bars > .bad') >= 2); assert.equal(await n('[data-auto=au1] .au-bars > i'), 7)
    assert.ok(await p.run(`(() => { const e = document.querySelector('[data-auto=au4] .c-st > span'); return e.scrollHeight <= e.clientHeight + 1 })()`), 'the trigger is not cut off')
    // The switch answers at once, and a second click puts it back.
    const on = () => p.run(`document.querySelector('[data-auto=au5] .tog').getAttribute('aria-checked')`)
    assert.equal(await on(), 'false'); await click('[data-auto=au5] .tog'); await until(p, `document.querySelector('[data-auto=au5] .tog').getAttribute('aria-checked') === 'true'`, 'on')
    await click('[data-auto=au5] .tog'); await until(p, `document.querySelector('[data-auto=au5] .tog').getAttribute('aria-checked') === 'false'`, 'off')
    // A run opens in place, with what went wrong.
    await click('.au-r[aria-expanded]'); await there('.au-det'); assert.match(await text('.au-det'), /Run it again|You stopped|It started/)
    const before = await n('.au-run'); await click('.au-more'); await until(p, `document.querySelectorAll('.au-run').length > ${before}`, 'more runs')
    // Delete, and Ctrl Z brings it back.
    await click('[data-auto=au2]', 0, { right: true }); await choose('Delete'); await not('[data-auto=au2]'); await sees('is deleted')
    await p.key('z', { ctrl: true }); await there('[data-auto=au2]')
    await click('[data-auto=au2]', 0, { right: true }); await choose('Duplicate'); await there('.au-e'); assert.equal(await text('.title h1'), 'Update packages copy')
    assert.equal(await p.run(`document.querySelector('.title .tog').getAttribute('aria-checked')`), 'false')
  })

  await part('run', async () => {
    await open(); await click('[data-auto=au1] .au-name'); await there('.au-e'); await asked()
    await click('.au-f .b'); await sees('It runs now'); assert.equal((await asked('auto.run')).length, 1)
    await until(p, `document.querySelector('.au-f .b').innerText === 'Run it now'`, 'the end of the run')
    await click('.au-x .b'); await sees('It found work'); assert.match(await text('.out-b'), /week is null/)
    await p.run(() => { const i = document.querySelector('.au-x input'); i.focus(); i.select() }); await p.type('slow thing'); await click('.au-x .b'); await sees('Looking…'); await click('.au-x .b'); await sees('You stopped it.')
  })

  await part('new', async () => {
    await open('?full&still'); await there('.au-empty'); await click('.au-empty .b'); await there('.au-ask')
    await p.type('Every Friday at four, write down what we merged this week'); await p.key('Enter'); await there('.au-e')
    assert.equal(await text('.au-s .pick'), 'Friday at 16:00'); assert.equal(await p.run(`document.querySelector('.au-nm').value`), 'Write down what we merged this week')
    await sees('Last week it would have started once'); await sees('Starts')
    // When it starts.
    await click('.au-s .pick'); await radio('Often'); await click('.au-days button', 4); assert.equal(await text('.au-s .pick'), '15 minutes'); assert.equal(await text('.au-s > span'), 'Every')
    await radio('Files change'); assert.equal(await text('.au-s .pick'), 'files change'); await radio('At a time'); await radio('Weekly'); await p.key('Escape'); await not('.au-pop')
    // What you were making stays when you look at something else.
    await click('.side > .nav', 2); await there('.ov'); await click('.side > .nav', 3); await there('.au-empty'); await click('.au-empty .b'); await there('.au-e')
    assert.match(await p.run(`document.querySelector('.au-text textarea').value`), /write down what we merged/)
    await asked(); await click('.au-f .b'); await sees('is on'); const set = (await asked('auto.set'))[0].args
    assert.ok(set.on && set.id === null)
    assert.equal(await text('.title h1'), 'Write down what we merged this week')
    // Nothing is left of the draft.
    await click('.crumb .b'); await there('.au-row'); await click('.title-r .b'); await there('.au-ask')
    await p.key('Escape'); await there('.au-row')
  })

  await part('change', async () => {
    await open(); await click('[data-auto=au2] .au-name'); await there('.au-e'); await asked()
    assert.match(await text('.au-p h2'), /^Next /); assert.match(await text('.au-p'), /late: Savrion or this computer was off/)
    await p.run(() => document.querySelector('.au-text textarea').focus()); await p.type('More. '); await sees('Undo changes'); await click('.au-f .b', 2); await until(p, `document.querySelector('.au-f .b').innerText === 'Run it now'`, 'nothing changed')
    await click('[aria-label^="Limit:"]'); await p.type('20'); await p.key('Escape'); assert.match(await text('.au-l'), /20 minutes/)
    await click('[aria-label^="When it fails:"]'); await choose('Switches off after 3 in a row'); await click('[aria-label^="Look first:"]'); await choose('Only if a command finds work'); await there('.au-x')
    await asked(); await click('.au-f .b'); await sees('Write the command that looks first'); assert.equal((await asked('auto.set')).length, 0)
    await p.run(() => document.querySelector('.au-x input').focus()); await p.type('npm outdated'); await click('.au-f .b'); await sees('Saved')
    const { plan } = (await asked('auto.set'))[0].args; assert.deepEqual([plan.limit.minutes, plan.pause_after, plan.first], [20, 3, 'npm outdated'])
  })

  await part('full', async () => {
    // A new one works as you work yourself: with Full access, unless you chose something else. The warning was at the first start.
    await open('?full&still'); await click('.au-empty .b'); await there('.au-ask'); await p.type('Every Friday at four, list the links that broke'); await p.key('Enter'); await there('.au-e')
    assert.equal(await text('[aria-label^="Setting:"]'), 'Full access'); await asked(); await click('.au-f .b'); await sees('is on')
    let set = (await asked('auto.set'))[0].args; assert.ok(set.plan.setting === 'on_its_own' && set.plan.after_plan === null && set.on)
    // With Plan first it also knows how it goes on after your yes.
    await click('[aria-label^="Setting:"]'); const modes = await p.run(`[...document.querySelectorAll('.mode b')].map((b) => b.innerText)`); await click('.mode', modes.indexOf('Plan first')); await wait(100)
    await click('.au-f .b'); await sees('Saved'); set = (await asked('auto.set'))[0].args; assert.deepEqual([set.plan.setting, set.plan.after_plan], ['plan_first', 'on_its_own'])
    // Your own choice for new tasks counts here too.
    await p.run(() => localStorage.setItem('mode', '"ask_me"')); await open('?full&still&keep', true); await click('.au-empty .b'); await there('.au-ask'); await p.type('Every day, look'); await p.key('Enter'); await there('.au-e')
    assert.equal(await text('[aria-label^="Setting:"]'), 'Ask me')
    // What it couldn't do without you stands in its row and in the run.
    await open(); assert.match(await text('[data-auto=au5]'), /1 left for you/); await click('[data-auto=au5] .au-name'); await there('.au-e'); await click('.au-h[aria-expanded]'); await sees('Sign in to the test server once'); await sees('It made one choice itself')
  })

  await part('windows', async () => {
    // The first automation that starts by itself asks for it, once.
    await open('?full&autos&still&noboot'); await click('[data-auto=au5] .tog'); await there('.au-yes'); assert.match(await text('.au-yes'), /Start Savrion with Windows/)
    await click('.au-yes .b', 1); await not('.au-yes'); await click('[data-auto=au5] .tog'); await wait(200); await click('[data-auto=au5] .tog'); await wait(400); assert.equal(await n('.au-yes'), 0, 'only once')
    await click('.side-b .nav', -1); await there('.side-l .nav'); await click('.side-l .nav'); await there('.set-page .tog')
    const on = () => p.run(`document.querySelector('.set-page .tog').getAttribute('aria-checked')`); assert.equal(await on(), 'false')
    await click('.set-page .tog'); await until(p, `document.querySelector('.set-page .tog').getAttribute('aria-checked') === 'true'`, 'it is on')
  })

  await part('github', async () => {
    await open('?full&autos&hub&still'); assert.match(await text('[data-auto=au6]'), /For every new issue with the label bug.*3 more wait/)
    await click('.au-r[aria-expanded]', await p.run(`[...document.querySelectorAll('.au-r[aria-expanded]')].findIndex((b) => b.innerText.includes('Repair new bugs'))`)); await there('.au-says textarea')
    assert.match(await text('.au-det'), /Comment for tide-labs\/tidepool#212 waits for you/); assert.match(await text('.au-det'), /because of issue #212/)
    // Not now, and then with other words.
    await asked(); await click('.au-says .acts .b', 1); await sees('isn’t posted'); await wait(500); await click('.au-says .acts .b'); await there('.au-says textarea'); await wait(500)
    await p.run(() => { const i = document.querySelector('.au-says textarea'); i.focus(); i.select() }); await p.type('Thanks, repaired'); await click('.au-says .acts .b'); await sees('is on GitHub')
    assert.deepEqual((await asked('auto.post')).map((r) => [r.args.at, r.args.text]), [[0, 'Thanks, repaired']])
    // Its own screen says how asking goes, and the sentence changes with what you choose.
    await click('[data-auto=au6] .au-name'); await there('.au-e'); assert.match(await text('.au-p'), /Asks GitHub every 2 minutes.*in tide-labs\/tidepool.*2 things started nothing.*3 more runs wait/)
    assert.match(await text('.au-s'), /^For every new issue with the label bug in tidepool/); assert.match(await text('.au-w'), /its own copy/)
    await click('.au-s .pick'); await radio('Everybody'); await sees('everyone on the internet'); await radio('Failed check'); await p.run(() => document.querySelector('.au-pop input').focus()); await p.type('release/2'); assert.equal(await text('.au-s .pick'), 'a check fails on release/2')
    await radio('Comment or review'); assert.equal(await text('.au-s .pick'), 'comment or review on my pull requests'); await p.key('Escape'); await not('.au-pop')
    await click('[aria-label^="What it says on GitHub:"]'); await choose('Goes there at once'); await asked(); await click('.au-f .b'); await sees('Saved')
    const plan = (await asked('auto.set'))[0].args.plan; assert.ok(plan.posts); assert.deepEqual(plan.starts, { on: 'github', event: { is: 'talk' }, anyone: false })
    // Written in words.
    await click('.side > .nav', 3); await there('.au-row'); await click('.title-r .b'); await there('.au-ask'); await p.type('When a check fails on main, repair it'); await p.key('Enter'); await there('.au-e'); assert.equal(await text('.au-s .pick'), 'a check fails on the main branch')
  })

  await part('awake', async () => {
    await open(); await click('.side-b .nav', -1); await there('.side-l .nav'); await click('.side-l .nav'); await there('[aria-label="Stay awake while an agent works"]'); await asked()
    const on = (l) => p.run(`document.querySelector('[aria-label="${l}"]')?.getAttribute('aria-checked') ?? null`)
    assert.equal(await on('Stay awake while an agent works'), 'false'); assert.equal(await on('Also stay awake on the battery'), null)
    await click('[aria-label="Stay awake while an agent works"]'); await sees('It keeps this computer awake now'); await click('[aria-label="Also stay awake on the battery"]'); await wait(100)
    assert.deepEqual((await asked('awake.set')).map((r) => r.args), [{ on: true, battery: false }, { on: true, battery: true }])
  })

  await part('keys', async () => {
    await open(); await p.run(() => document.querySelector('[data-auto=au1] .au-name').focus()); await p.key('Enter'); await there('.au-e')
    await p.run(() => document.querySelector('.au-s .pick').focus()); await p.key('Enter'); await there('.au-pop'); await p.key('Escape'); await not('.au-pop')
    assert.match(await p.run('document.activeElement.getAttribute("aria-label")'), /^When it starts/, 'the focus is back')
    await p.key('Escape'); await there('.au-row')
    const bare = await p.run(`[...document.querySelectorAll('main button, main input, main textarea')].filter((e) => !(e.getAttribute('aria-label') || e.innerText || '').trim()).length`); assert.equal(bare, 0, 'every button has a name')
  })
})
