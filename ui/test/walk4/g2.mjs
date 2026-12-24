import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark'], small = w < 800
await withEdge(async (p) => {
  const h = hands(p, `k${w}${theme[0]}`), { step, click, read, start, say, mouse } = h, J = JSON.stringify
  const side = async () => { if (small && !(await p.run(`!!document.querySelector('.side')`))) await click(null, '.show-side') }
  const task = async (t) => { await side(); await click(t, '.nav.task'); await wait(700) }, chat = async () => { await click('Chat', '.review .bar .b'); await wait(700) }
  // [name, query, the way there, the button]
  const cases = [
    ['Search in the sidebar', 'full', async () => { await side() }, ['.side .nav', 'Search']],
    ['Restart to update', 'full&newversion', async () => { await side() }, ['.nav.upd', 'Restart']],
    ['Claude in the sidebar', 'full', async () => { await side() }, ['.side-b .nav', 'Claude']],
    ['Other agents', 'empty&signedout&still', async () => {}, ['.b', 'Other agents']],
    ['Commit in the panel', 'full&folder', async () => { await task('Charge an'); if (small) { await click(null, '[data-shot=panel]'); await wait(500) } }, ['.panel .b', 'Commit']],
    ['Pull request in the panel', 'full&folder', async () => { await task('Charge an'); if (small) { await click(null, '[data-shot=panel]'); await wait(500) } }, ['.panel .b', 'Pull request']],
    ['Read the changes in the panel', 'full', async () => { await task('Fix double'); await chat(); if (small) { await click(null, '[data-shot=panel]'); await wait(500) } }, ['.panel .b', 'Read the changes']],
    ['Send a message', 'full', async () => { await task('Where do we'); await click(null, '.box textarea'); await p.type('And in euros?') }, ['.box .b, .box button', 'Send']],
    ['Clone from GitHub', 'empty', async () => { await click(null, '[data-folder]') }, ['.menu .mi', 'Clone']],
    ['Choose a folder', 'empty', async () => { await click(null, '[data-folder]') }, ['.menu .mi', 'Choose a folder']],
    ['An automation switched on', 'full&autos', async () => { await side(); await click('Automations', '.side .nav'); await wait(700); await click('Use this', '.b'); await wait(700) }, ['.b.pri', '']],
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
