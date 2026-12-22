// Saved resets of a plan: where they show, the question before one is used, and every way it can end. npm run demo first.
// With a folder behind it: pictures of each state, in dark and in light.
import assert from 'node:assert/strict'
import { mkdirSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until as untilOf, wait, withEdge } from './edge.mjs'

const shots = process.argv[2], J = JSON.stringify
if (shots) mkdirSync(shots, { recursive: true })
await withEdge(async (p) => {
  const until = (is, what = is) => untilOf(p, `!!(${is})`, what).catch((e) => { console.log(p.errors); throw e })
  const snap = async (name) => { if (shots) for (const v of ['dark', 'light']) { await p.media({ 'prefers-color-scheme': v }); await wait(500); writeFileSync(join(shots, `${name}-${v}.png`), await p.shot()) } }
  const text = (s) => p.run((s) => document.querySelector(s)?.innerText.replace(/\s+/g, ' ') ?? '', s)
  const press = async (s, t = '') => { await until(`[...document.querySelectorAll(${J(s)})].some((b) => b.innerText.trim().startsWith(${J(t)}))`, `${s} ${t}`); await p.run((s, t) => [...document.querySelectorAll(s)].find((b) => b.innerText.trim().startsWith(t)).click(), s, t) }
  const open = async (q) => { await p.open(`?full&still&${q}`); await until(`document.querySelector('.start .box textarea')`, 'the box') }
  const usage = async (q) => { await open(q); await press('.side-b .nav', 'Settings'); await press('.side-l .nav', 'Usage'); await until(`document.querySelector('.use-p .plan')`, 'the plans') }
  const asks = async (title) => { await until(`document.querySelector('.rs-d h2')?.innerText === ${J(title)}`, title) }
  const asked = () => p.run(() => window.resetsAsked)
  // A card that just came up ignores a press for a moment.
  const yes = async (t = 'Use the reset') => { await wait(700); await press('.rs-d .b.pri', t) }
  const start = async (q, title = 'Use a saved reset?') => { await usage(q); await press('.rs-l .b', 'Use a reset'); await asks(title) }
  const wrong = []
  // Each starts with a page of its own, so one that fails doesn't hide the others.
  const part = async (name, go) => { await p.size(1280, 860); try { await go(); console.log('ok', name) } catch (e) { wrong.push(name); console.log('not ok', name, String(e.stack ?? e).slice(0, 700)) } }

  await part('nobody without a reset sees one', async () => {
    // Without any, Codex shows nothing extra, anywhere.
    await usage('none')
    assert.equal(await p.run(() => [...document.querySelectorAll('.rs-l')].filter((e) => !/claude/i.test(e.innerText)).length), 0)
    assert.equal(await p.run(() => /saved reset/.test([...document.querySelectorAll('.side .use')].map((e) => e.title).join())), false)
    // Claude Code can't tell, so there is only the way to Anthropic's page, once the plan gets tight.
    await usage('none&atlimit'); assert.match(await text('.rs-l'), /Got a saved reset\? Use it on claude\.ai Open claude\.ai/)
  })

  await part('one reset is used after one yes, and the limits are new at once', async () => {
    await usage('resets=2&holds')
    assert.match(await p.run(() => [...document.querySelectorAll('.rs-l')].map((e) => e.innerText).join()), /2 saved resets, the first to use by .+Use a reset/s)
    await snap('settings')
    await press('.rs-l .b', 'Use a reset'); await asks('Use a saved reset?')
    const q = await text('.rs-d')
    for (const x of [/5 hours 91% used/, /Starts again by itself at/, /You have 2 saved resets, and this uses the one to use by/, /After this, 1 is left/, /This can’t be undone/]) assert.match(q, x)
    assert.equal(await p.run(() => document.activeElement.innerText), 'Cancel', 'Enter never uses one by accident')
    await snap('confirm')
    // Two presses at once, and one more while it's busy: only one counts. It stays busy until this lets it go, so that can't be missed.
    await wait(700)
    await p.run(() => { const b = document.querySelector('.rs-d .b.pri'); b.click(); b.click() })
    await until(`document.querySelector('.rs-d [aria-busy]')`, 'it uses it')
    await p.run(() => document.querySelector('.rs-d .b.pri').click())
    assert.match(await text('.rs-d'), /Using your reset.*Using it/)
    await snap('using')
    await p.run(() => window.resetGo())
    await asks('Your limits started again')
    assert.deepEqual(await asked(), [' key-1'])
    assert.match(await text('.rs-d'), /5 hours 0% used.*You have 1 saved reset left/)
    await snap('used')
    await press('.rs-d .b', 'Close'); await until(`!document.querySelector('.rs-d')`, 'closed')
    await until(`[...document.querySelectorAll('.rs-l')].some((e) => /1 saved reset, to use by/.test(e.innerText))`, 'one is left, at once')
    assert.match(await p.run(() => [...document.querySelectorAll('.side .use, .use-p .plan')].map((e) => e.innerText).join()), /nothing used yet/i)
  })

  await part('you see that it is being used, also when Codex answers at once', async () => {
    await start('resets=2&atonce')
    // The page itself keeps when it began and ended, so a slow computer can't make this miss it.
    await p.run(() => {
      const seen = window.busy = {}, look = () => { const on = [...document.querySelectorAll('.rs-d [aria-busy]')].some((e) => !e.closest('.leaving')); if (on) seen.from ??= performance.now(); else if (seen.from) seen.to ??= performance.now() }
      new MutationObserver(look).observe(document.body, { subtree: true, childList: true, attributes: true })
    })
    await yes(); await asks('Your limits started again')
    const ms = await p.run(() => window.busy.to - window.busy.from)
    assert.ok(ms >= 500, `it was in sight for ${ms} ms`)
  })

  await part('closing the question uses nothing', async () => {
    await start('resets=1')
    await p.run(() => document.querySelector('.rs-d .b.pri').click())
    await wait(300); assert.deepEqual(await asked(), [], 'a press right after it opened does nothing')
    assert.match(await text('.rs-d'), /This is your only saved reset, to use by .+ After this, none is left/)
    await p.key('Escape'); await until(`!document.querySelector('.rs-d')`, 'closed'); await wait(200)
    assert.deepEqual(await asked(), [])
  })

  await part('a limit that is hardly used says so', async () => {
    await start('resets=2&hardly'); assert.match(await text('.rs-n'), /fullest limit is at 12%\. If you wait, you keep this reset/); await snap('hardly')
    await start('resets=2&undated'); assert.doesNotMatch(await text('.rs-d'), /to use by/)
  })

  await part('every way it can end has its own words, and no answer keeps the same key', async () => {
    for (const [end, title, more] of [['nothing', 'There is nothing to reset', /wasn’t used.*2 saved resets left/], ['gone', 'This reset isn’t there anymore', /Nothing was used now.*1 saved reset left/], ['already', 'This reset was already used', /Nothing more was taken/], ['refused', 'No reset was used', /Update Codex/]]) {
      await start(`resets=2&end=${end}`); await yes(); await asks(title); assert.match(await text('.rs-d'), more); await snap(end)
    }
    await usage('resets=2&lookfails'); await press('.rs-l .b', 'Use a reset'); await asks('No reset was used'); assert.match(await text('.rs-d'), /didn’t answer\. Try again in a moment/)
    // No answer: it stays in sight, and trying again has the same key.
    await start('resets=2&end=unsure'); await yes(); await asks('We don’t know yet if it was used'); await snap('unsure')
    await press('.rs-d .b', 'Close'); await until(`[...document.querySelectorAll('.rs-l')].some((e) => /We don’t know yet if your last reset was used/.test(e.innerText))`, 'it stays in sight'); await snap('unsure-settings')
    await press('.rs-l .b', 'Check it'); await asks('Try your last reset again?'); await snap('again'); await yes('Try again'); await asks('Your limits started again')
    assert.deepEqual(await asked(), [' key-1', ' key-1'])
  })

  await part('it is for the account you chose', async () => {
    // Two accounts: each its own.
    await usage('resets=2&accounts')
    assert.equal(await p.run(() => [...document.querySelectorAll('.rs-l')].filter((e) => /saved reset/.test(e.innerText) && !/claude/i.test(e.innerText)).length), 2)
    await p.run(() => [...document.querySelectorAll('.rs-l .b')].filter((b) => b.innerText === 'Use a reset')[1].click()); await asks('Use a saved reset?')
    assert.match(await text('.rs-d'), /Codex, Client.*88% used/); await snap('account'); await yes(); await asks('Your limits started again')
    assert.deepEqual(await asked(), ['acc-client key-1'])
  })

  await part('a task at its limit offers it, and goes on when you set that', async () => {
    // In a chat that a limit stopped.
    const chat = async (q, who) => { await open(q); await p.run((who) => [...document.querySelectorAll('.nav.task')].find((b) => b.innerText.includes(window.atlimit[who])).click(), who); await until(`/saved reset/.test(document.querySelector('.halt-r')?.innerText)`, 'the way out') }
    await chat('resets=2&atlimit', 'codex'); assert.match(await text('.halt-r'), /2 saved resets, the first to use by/); await snap('chat')
    await press('.halt-a .b', 'Use a reset'); await asks('Use a saved reset?'); await yes(); await asks('Your limits started again')
    assert.match(await text('.rs-d'), /1 task that a limit stopped waits for you/); await snap('used-stopped')
    // Its card still says why it stopped, but a second reset would be a waste now.
    await until(`document.querySelector('.halt-r') && !/reset/.test(document.querySelector('.halt-r').innerText)`, 'its card offers no second one')
    await chat('resets=2&atlimit&goeson', 'codex'); await press('.halt-a .b', 'Use a reset'); await asks('Use a saved reset?'); await yes(); await asks('Your limits started again')
    assert.match(await text('.rs-d'), /1 task that waited for this goes on now/)
    await until(`!document.querySelector('.halt-r')`, 'the task works again')
    await chat('atlimit', 'claude'); assert.match(await text('.halt-r'), /Got a saved reset\? Use it on claude\.ai\./); await snap('chat-claude')
    // After that page, coming back asks for the new numbers once.
    await press('.halt-r .rs-a', 'Use it on'); await p.run(() => { dispatchEvent(new Event('focus')); dispatchEvent(new Event('focus')) }); await wait(200)
    assert.deepEqual(await asked(), ['back claude'])
  })

  await part('it shows in the menu, the sidebar and a small window', async () => {
    // In the model menu, next to how full the plan is, and in the details of the sidebar.
    await open('resets=2'); await press('[aria-label^=Model]'); await until(`document.querySelector('.pk [data-agent=codex] .rs-l')`, 'in the menu'); await snap('menu')
    await press('.pk .rs-l .b'); await asks('Use a saved reset?'); await p.key('Escape'); await until(`!document.querySelector('.rs-d')`, 'closed')
    assert.ok(await p.run(() => !!document.querySelector('.menu.pk')), 'the menu under it stays')
    assert.ok(await p.run(() => [...document.querySelectorAll('.side .use')].some((e) => /2 saved resets, the first to use by/.test(e.title) && e.getAttribute('aria-label').includes('2 saved resets'))), 'the sidebar says it')

    // Small, and with large text: nothing sticks out.
    await start('resets=2'); await p.size(520, 620); await snap('narrow')
    assert.ok(await p.run(() => document.documentElement.scrollWidth <= innerWidth && [...document.querySelectorAll('.rs-d, .rs-d *')].every((e) => e.scrollWidth <= e.clientWidth + 1 || getComputedStyle(e).display === 'inline')), 'it fits')
  })
  assert.deepEqual([wrong, p.errors], [[], []])
})
