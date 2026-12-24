import { hands, wait, withEdge, until } from './lib.mjs'
const [w, theme] = [+(process.argv[2] ?? 1100), process.argv[3] ?? 'dark'], small = w < 800
await withEdge(async (p) => {
  const h = hands(p, `d${w}${theme[0]}`), { step, click, type, key, read, buttons, start, say } = h
  const side = async () => { if (small && !(await p.run(`!!document.querySelector('.side')`))) await click(null, '.show-side') }
  const task = async (t) => { await side(); await click(t, '.nav.task'); await wait(500) }
  // The first start, the ways beside the main one.
  await start('empty&signedout', w, 760, theme)
  await step('other agents, before signing in', 'Other agents, and how to get them', async () => { await click('Other agents'); await wait(400); await read('main', 1500); await read('[role=dialog]', 1500); await buttons('main') })
  await start('empty&signedout', w, 760, theme)
  await step('a suggestion while signed out', 'It fills the box or starts', async () => { await click('Explain Git'); await wait(900); await read('main', 700) })
  await step('cancel the sign-in', 'Back to where I was, my message is still there', async () => { await click('Sign in to Claude'); await click('Cancel'); await wait(500); await read('main', 700) })
  await step('edit the message that waits', 'I can change it', async () => { await click('Edit message'); await wait(300); await read('main', 700) })
  await start('empty', w, 760, theme)
  await step('a suggestion when ready', 'It fills the box or starts', async () => { await click('Explain Git'); await wait(2500); await read('main', 900) })
  // Questions
  await start('full', w, 760, theme)
  await step('answer two questions', 'It goes on, and I can undo', async () => { await task('Keys for old'); await wait(700); await click(null, '.card .answer'); await wait(900); await click(null, '.card .answer'); await click('Choose this one'); await read('.dock', 500) })
  await step('undo', 'The question is back', async () => { await click('Undo', null, { ms: 1500 }); await wait(500); await read('.dock', 500) })
  await step('details of a question', 'More about it', async () => { await start('full', w, 760, theme); await task('Keys for old'); await wait(700); await click('Details'); await wait(300); await read('.dock', 900) })
  await step('the plan', 'Read it, start it or change it', async () => { await task('Pause a sub'); await wait(500); await read('.dock', 900); await buttons('.dock') })
  await step('a command that wants permission', 'What it does, allow or not', async () => { await task('Try the mig'); await wait(500); await read('.dock', 900); await buttons('.dock') })
  await step('the pill with need you', 'The next that needs me', async () => { await click('5 need you', null, { ms: 700 }) || await click(null, '.needs-you, [class*=need]') })
  // Branches
  await start('full&folder', w, 760, theme)
  await step('a task in the folder, the branch', 'A list of branches', async () => { await task('Charge an order'); await click(null, '.chat [data-pick-branch]'); await wait(500); await read('.menu.br', 900) })
  await step('open a branch', 'It opens, and it says so', async () => { await click('release/2.3', '.menu.br .mi'); await wait(1200); await read('main .title', 300); await read('.dock', 500) })
  await step('open a branch that would lose work', 'It says why not, and what I can do', async () => { await start('full&folder&unsaved', w, 760, theme); await task('Charge an order'); await click(null, '.chat [data-pick-branch]'); await click('release/2.3', '.menu.br .mi'); await wait(1200); await read('.menu.br', 900) })
  await step('commit in the folder', 'A message, and Commit', async () => { await start('full&folder', w, 760, theme); await task('Charge an order'); await click('Commit', '.done-l .b'); await wait(700); await read('main', 1200); await buttons('main') })
  // Update
  await start('full&newversion', w, 760, theme)
  await step('an update waits', 'One quiet line', async () => { await side(); await read('.side', 900) })
  await step('open it', 'What is new and how to get it', async () => { await click('Restart to update'); await wait(500); await read('[role=dialog]', 900); await buttons('[role=dialog]') })
  await step('restart', 'It restarts, or waits for work', async () => { await click('Restart', '[role=dialog] .b'); await wait(900); await read('[role=dialog]', 900) })
  await start('full&newversion&busywork', w, 760, theme)
  await step('restart while a task works', 'It waits, and I can stop waiting', async () => { await side(); await click('Restart to update'); await wait(400); await read('[role=dialog]', 700); await click(null, '[role=dialog] .b.pri'); await wait(900); await read('[role=dialog]', 700); await read('.side', 900) })
  await step('close it', 'The line says that it waits', async () => { await key('Escape'); await wait(500); await side(); await read('.side-b', 300) })
  await start('full&updated', w, 760, theme)
  await step('after the update', 'What is new', async () => { await side(); await click('Savrion is now'); await wait(500); await read('[role=dialog]', 700); await buttons('[role=dialog]') })
})
