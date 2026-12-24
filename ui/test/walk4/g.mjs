import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark'], small = w < 800
await withEdge(async (p) => {
  const h = hands(p, `g${w}${theme[0]}`), { step, click, read, start, say, mouse } = h, J = JSON.stringify
  const side = async () => { if (small && !(await p.run(`!!document.querySelector('.side')`))) await click(null, '.show-side') }
  const task = async (t) => { await side(); await click(t, '.nav.task'); await wait(700) }, chat = async () => { await click('Chat', '.review .bar .b'); await wait(700) }
  // [name, query, the way there, the button]
  const cases = [
    ['Pull request in the changes', 'full', async () => { await task('Fix double') }, ['.review .b', 'Pull request']],
    ['Undo of a merge in the changes', 'full', async () => { await task('Fix double'); await click('Merge into', '.review .b'); await wait(800) }, ['.review .b', 'Undo']],
    ['Undo of a merge in the chat', 'full', async () => { await task('Fix double'); await chat(); await click('Merge', '.b.to-main'); await wait(800) }, ['.b', 'Undo']],
    ['Read the changes in the chat', 'full', async () => { await task('Fix double'); await chat() }, ['.b', 'Read the changes']],
    ['Chat in the changes', 'full', async () => { await task('Fix double') }, ['.review .b', 'Chat']],
    ['Undo of an answer', 'full', async () => { await task('Try the mig'); await wait(700); await click('Allow once', '.card .b, .card button'); await wait(200) }, ['.b, button', 'Undo']],
    ['Pull request in a folder', 'full&folder', async () => { await task('Charge an') }, ['.b', 'Pull request']],
    ['Commit in a folder', 'full&folder', async () => { await task('Charge an') }, ['.done-l .b', 'Commit']],
    ['Undo of an answer’s files', 'full&folder', async () => { await task('Charge an') }, ['.done-l .b', 'Undo']],
    ['Undo everything', 'full&folder', async () => { await task('Charge an') }, ['.b', 'Undo everything']],
    ['Start with this plan', 'full', async () => { await task('Pause a'); await wait(700) }, ['.card .b', 'Start with']],
    ['Sign in to Claude', 'empty&signedout&still', async () => {}, ['.b', 'Sign in to Claude']],
    ['Stop', 'full', async () => { await task('Upgrade to') }, ['.box .b, .box button', 'Stop']],
    ['Move to Claude', 'full', async () => { await side(); await click('Overview', '.side .nav'); await wait(700) }, ['.b', 'Move to Claude']],
    ['Get a second opinion', 'full', async () => { await task('Fix double') }, ['.review .b', 'Get a second']],
    ['Use this', 'full', async () => { await side(); await click('Automations', '.side .nav'); await wait(700) }, ['.b', 'Use this']],
    ['Restart to update', 'full&newversion', async () => { await side() }, ['.nav.upd', 'Restart']],
  ]
  for (const [name, q, way, [sel, t]] of cases) {
    const res = []
    for (const twice of [false, true]) {
      try {
        await start(q, w, 760, theme); await way()
        const find = `[...document.querySelectorAll(${J(sel)})].filter((b) => b.checkVisibility() && !b.closest('.leaving')).find((b) => (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${J(t)}))`
        await until(p, find, name, 6000); const r = await p.run(`(() => { const b = ${find}; b.scrollIntoView({ block: 'nearest' }); const r = b.getBoundingClientRect(); return [r.left + r.width / 2, r.top + r.height / 2] })()`)
        await p.run('window.all = []; window.heard = (r) => { if (!/^(files|git|task\\.(files|diff|review|tree)|chat|brought|project\\.(checks|branches)|github\\.(read|draft)|agents)/.test(r.cmd)) window.all.push(r.cmd) }')
        await mouse(r[0], r[1]); if (twice) { await wait(180); await mouse(r[0], r[1], { n: 2 }) } await wait(1100)
        res.push({ asks: (await p.run('window.all')).join(','), text: await p.run(`document.querySelector('main').innerText + (document.querySelector('[role=dialog]')?.innerText ?? '') + (document.querySelector('.menu')?.innerText ?? '')`) })
        if (twice) await step(name, 'Twice is the same as once', async () => {})
      } catch (e) { res.push({ asks: 'PROBLEM ' + e.message.slice(0, 120), text: '' }) }
    }
    const clean = (t) => (t ?? '').replace(/\d+/g, '#').replace(/\s+/g, ' ')
    const [a, b] = res; say(`TWICE ${name}:`, a?.asks === b?.asks && clean(a?.text) === clean(b?.text) ? 'the same' : `DIFFERENT. Once asks [${a?.asks}], twice [${b?.asks}]. Then: ${clean(b?.text).slice(-160)}`)
  }
})
