import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark'], small = w < 800
await withEdge(async (p) => {
  const h = hands(p, `b${w}${theme[0]}`), { step, click, type, key, read, buttons, start, say } = h
  const side = async () => { if (small && !(await p.run(`!!document.querySelector('.side')`))) await click(null, '.show-side') }
  await start('empty', w, 760, theme)
  await step('choose a folder for my first project', 'My folder is chosen, and I can type at once', async () => { await click(null, '[data-folder]'); await click('Choose a folder'); await click('Choose folder'); await wait(900); await read('main'); await buttons('main') })
  await step('first task in the project', 'The agent starts, and I see where it works', async () => { await click(null, '.box textarea'); await type('Make a page that lists my orders'); await key('Enter'); await wait(1500); await read('main'); await buttons('main') })
  await step('it goes on', 'I see what it does, or a question', async () => { await wait(6000); await read('main', 2000); await buttons('main') })
  await step('it is done', 'It says what it made, and how to look at it', async () => { await wait(9000); await read('main', 2200); await buttons('main') })
  await step('look at the changes', 'The files that changed', async () => { (await click('Read the changes', null, { ms: 1500 })) || await click(null, '[aria-label*="the changes, Ctrl"]'); await wait(700); await read('main', 1800); await buttons('main') })
  await step('back with the arrow', 'The chat where I was', async () => { if (small) await click('Back'); else await click('Back, Alt'); await wait(400) })
  await step('forward again', 'The changes again', async () => { await click('Forward, Alt', null, { ms: 1500 }) })
  await step('the project in the sidebar', 'My project with this task', async () => { await side(); await read('.side', 900) })
  await step('three dots of the project', 'Rename, remove, settings', async () => { await p.run("document.querySelector('.side [aria-label^=\"More for tidepool\"], .side .proj .b')?.scrollIntoView()"); await click('More for tidepool', '.side button'); await read('.menu', 900) })
  await p.run("document.querySelector('.menu') && document.dispatchEvent(new Event('x'))")
  await step('Overview', 'What needs me', async () => { await side(); await click('Overview'); await wait(500); await read('main', 1500); await buttons('main') })
  await step('Automations', 'What it is and how to make one', async () => { await side(); await click('Automations'); await wait(500); await read('main', 1200); await buttons('main') })
  await step('Plugins', 'A list I can add from', async () => { await side(); await click('Plugins'); await wait(700); await read('main', 1200) })
  await step('More', 'A few more places', async () => { await side(); await click('More', '.side-more'); await read('.menu', 700) })
  await key('Escape')
  await step('Settings', 'Pages with names I understand', async () => { await side(); await click('Settings'); await wait(600); await read('.side', 700); await read('main', 1600) })
  await step('back from Settings', 'Where I was', async () => { if (!(await click('Back', null, { ms: 1200 }))) await key('Escape'); await wait(400) })
})
