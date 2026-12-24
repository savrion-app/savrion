import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark'], small = w < 800
await withEdge(async (p) => {
  const h = hands(p, `c${w}${theme[0]}`), { step, click, type, key, read, buttons, start, say } = h
  const side = async () => { if (small && !(await p.run(`!!document.querySelector('.side')`))) await click(null, '.show-side') }
  const task = async (t) => { await side(); await click(t, '.nav.task'); await wait(500) }
  await start('full', w, 760, theme)
  await step('a question from the agent', 'The question with its answers', async () => { await task('Keys for old'); await read('main', 1800); await buttons('main') })
  await step('answer the first', 'The next question', async () => { await click(null, '.card .answer'); await wait(600); await read('.dock', 900) })
  await step('answer the second', 'It goes on', async () => { await click(null, '.card .answer'); await wait(1500); await read('main', 1500) })
  await step('undo my answer', 'The question is back', async () => { await click('Undo', null, { ms: 1500 }); await wait(500); await read('.dock', 500) })
  await step('search for a question', 'It shows the question with its answers', async () => { await key('k', { ctrl: true }); await wait(300); await type('Try the mig'); await wait(500); await read('[role=dialog]', 900) })
  await step('answer in the search', 'It answers and I stay here', async () => { await wait(800); await click('Allow once', '.hit-q button'); await wait(700) })
  await step('changes of a task', 'What changed, and what I can do with it', async () => { await task('Fix double'); await read('main', 1600); await buttons('main') })
  await step('a click on a file in the changes', 'It folds, or opens', async () => { await click(null, '.sect > header') })
  await step('comment on a line', 'A place to write', async () => { await click('16', '.review .num', { ms: 1500 }) })
  await step('to the chat', 'The chat of this task', async () => { await click('Chat', '.review .bar .b'); await wait(600); await read('main', 1500); await buttons('main') })
  await step('merge', 'It says what happens, and I can undo', async () => { await click(null, '.b.to-main'); await wait(700); await read('.dock', 700); await read('.toast-a', 300) })
  await step('merge now', 'It is merged', async () => { await click('Merge now'); await wait(1500); await read('.dock', 700) })
  await step('the branch under the box', 'A list of branches', async () => { await task('Charge an order'); await click(null, '[data-pick-branch]'); await wait(500); await read('.menu', 900) })
  await step('open another branch', 'It opens, or says why not', async () => { await click('release/2.3', '.menu .mi, .menu [role=option]'); await wait(900); await read('.menu', 700); await read('.dock', 600); await read('[role=dialog]', 700) })
  await key('Escape'); await key('Escape')
  await step('Overview', 'Everything that needs me', async () => { await side(); await click('Overview'); await wait(600); await read('main', 2200); await buttons('main') })
  await step('a click on the question text in the open card', 'The chat', async () => { await click(null, '.ov-need.open h3, .ov-need.open h2, .ov-need.open [data-det], .ov-need.open p') })
})
