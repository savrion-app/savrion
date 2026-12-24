import { hands, wait, withEdge } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark']
await withEdge(async (p) => {
  const h = hands(p, `a${w}${theme[0]}`), { step, click, type, key, read, buttons, start } = h
  await start('empty&signedout', w, 760, theme)
  await step('first start, signed out', 'One clear thing to do: sign in', async () => { await read('body'); await buttons() })
  await step('type before signing in', 'It keeps my words and says what it waits for', async () => { await click(null, '.box textarea'); await type('What can you do for me?'); await key('Enter'); await wait(700); await read('main'); await buttons('main') })
  await step('sign in', 'A browser opens, and the screen says what I have to do', async () => { await click('Sign in'); await read('main') })
  await step('after signing in', 'It goes on by itself, with my message', async () => { await wait(4000); await read('main'); await buttons() })
  await step('second message', 'An answer', async () => { await click(null, '.box textarea'); await type('And without a project?'); await key('Enter'); await wait(3500); await read('main') })
  await step('new task', 'An empty box', async () => { if (w < 800) await click(null, '.show-side'); await click('New task'); await read('main') })
  await step('where does it work', 'A list with a way to add my folder', async () => { await click(null, '[data-folder]'); await read('.menu') })
  await step('add a project', 'My own computer to choose a folder', async () => { await click(null, '.menu.projects .mi:last-child'); await read('body', 1600); await buttons('main') })
})
