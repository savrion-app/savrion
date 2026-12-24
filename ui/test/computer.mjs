// What the computer lacks: Git, a folder that moved, a clone that isn't whole, work that doesn't end. Pictures: SHOTS=<folder> node test/computer.mjs
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { until, wait, withEdge } from './edge.mjs'

const str = JSON.stringify, shots = process.env.SHOTS, only = process.argv[2], failed = []
await withEdge(async (p) => {
  const has = (t) => `document.body.innerText.includes(${str(t)})`, sees = (t) => until(p, has(t), t), not = (t) => until(p, `!${has(t)}`, `no ${t}`)
  const one = (sel, t) => `[...document.querySelectorAll(${str(sel)})].filter((b) => b.checkVisibility()).find((b) => (b.innerText.trim() || b.getAttribute('aria-label') || '').startsWith(${str(t)}))`
  const press = async (sel, t) => { await until(p, one(sel, t), `${sel} ${t}`); await p.run(`${one(sel, t)}.click()`); await wait(120) }
  const open = async (q) => { await p.open(q); await wait(300); await p.run(() => { window.said = []; window.heard = (r) => window.said.push(r) }) }
  const cmds = async (c) => (await p.run(`(window.said ??= []).splice(0)`)).filter((r) => r.cmd === c).map((r) => r.args)
  const shot = async (name) => { if (shots) { await wait(450); writeFileSync(join(shots, `computer-${name}.png`), await p.shot()) } }
  const focus = () => p.run(`document.activeElement.innerText`), back = () => p.run(`dispatchEvent(new Event('focus'))`)
  const part = async (name, f) => {
    if (only && only !== name) return
    await p.size(1440, 900); p.errors.length = 0
    try { await f(); assert.deepEqual(p.errors, []); console.log(`ok   ${name}`) } catch (e) { failed.push(name); console.log(`NOT  ${name}: ${e.stack.slice(0, 500)}\n     errors: ${p.errors.join(' | ').slice(0, 400)}`); await shot(`NOT-${name}`).catch(() => {}) }
  }
  // The folder menu comes in a file of its own: on a busy computer it can take a few seconds after the click.
  const pickLast = async () => { await until(p, `document.querySelector('.menu.projects .mi')`, 'the folder menu'); await p.run(`[...document.querySelectorAll('.menu.projects .mi')].at(-1).click()`) }
  const addFolder = async () => { await press('.side > .nav', 'New task'); await p.run(`document.querySelector('[aria-label^="Folder:"]').click()`); await pickLast(); await press('.add-p .b', 'Choose folder') }

  const added = () => until(p, `!document.querySelector('.add-p') && document.querySelector('[data-folder]')?.getAttribute('aria-label') === 'Folder: tidepool'`, 'the picker closed and the new task selected the folder')

  await part('nogit', async () => {
    await open('?full&nogit&speed=8'); await press('.side > .nav', 'New task'); await sees('Git isn’t installed'); await sees('You can chat and make files now'); await shot('nogit')
    // A chat works all the same.
    assert.equal(await p.run(`document.activeElement.tagName`), 'TEXTAREA')
    await addFolder(); await sees('A project needs Git'); assert.equal((await focus()).trim(), 'Get Git'); await shot('nogit-project')
    await press('.dialog .b', 'Check again'); await wait(500); assert.ok(await p.run(has('A project needs Git')))
    // Back from the installer: it looks by itself, and goes on with what you wanted.
    await back(); await sees('Git is here'); await cmds(''); await press('.dialog .b', 'Go on'); await not('Git is here')
    assert.equal((await cmds('project.add')).length, 1); await not('Git isn’t installed')
    await added()
  })

  // The usual way can bring the same old one again, so each system has its own words, and none is about PATH. One that only misses
  // its security update isn't called old: the updates of the system are enough.
  await part('oldgit', async () => {
    const old = 'Git 2.34.1 is too old for projects', behind = 'Git 2.43.0 misses a security update'
    for (const [q, platform, title, words, type] of [
      ['oldgit', 'Linux x86_64', old, 'On Ubuntu', 'ppa:git-core/ppa'], ['oldgit', 'MacIntel', old, 'With Homebrew', 'brew install git'], ['oldgit', 'Win32', old, 'run its setup', ''],
      ['gitupdate', 'Linux x86_64', behind, 'and so does Git 2.45.1 or newer', 'sudo apt update && sudo apt install git'], ['gitupdate', 'MacIntel', behind, 'With Homebrew', 'brew install git'], ['gitupdate', 'Win32', behind, 'The newest one has it', ''],
    ]) {
      await p.cdp('Emulation.setNavigatorOverrides', { platform }); const as = `${q}-${platform.slice(0, 3)}`
      await open(`?full&${q}&speed=8`); await press('.side > .nav', 'New task'); await sees(title); await sees(words); if (type) await sees(type); await shot(as)
      await addFolder(); await until(p, `document.querySelector('.dialog.ask')?.innerText.includes('Come back after that')`, 'what to do')
      // On a Mac that one is Apple's, in the folder of its command line tools, and nobody has to remove it.
      assert.equal(await p.run(`document.querySelector('.dialog.ask').innerText.includes('/usr/bin/git')`), platform !== 'MacIntel'); await shot(`${as}-project`)
      assert.equal(await p.run(`!!${one('.dialog .b', 'Copy the command')}`), !!type)
      const all = await p.run('document.body.innerText'); assert.doesNotMatch(all, /PATH|isn’t installed/); if (q === 'gitupdate') assert.doesNotMatch(all, /too old|git-core/)
      await press('.dialog .b', 'Check again'); await wait(300); await back(); await sees('Git is here'); await press('.dialog .b', 'Go on'); await added()
    }
    await p.cdp('Emulation.setNavigatorOverrides', { platform: 'Win32' })
    // Not about Git: only what the engine says, and nothing to install.
    const why = 'can\'t write in its own folder. Is the disk full?'
    await open('?full&gituntried&speed=8'); await press('.side > .nav', 'New task'); await sees(why); await shot('gituntried'); await addFolder()
    await until(p, `document.querySelector('.dialog.ask')?.innerText.includes(${JSON.stringify(why)})`, 'why'); await shot('gituntried-project')
    assert.doesNotMatch(await p.run('document.body.innerText'), /Get Git|too old|PATH|installed it/)
  })

  await part('trust', async () => {
    await open('?full&untrusted&speed=8'); await addFolder(); await sees('Do you trust this folder?'); assert.equal((await focus()).trim(), 'Don’t trust it', 'the safe answer has the keyboard'); await shot('trust')
    await p.key('Escape'); await not('Do you trust this folder?'); assert.equal((await cmds('git.trust')).length, 0)
    await press('.add-p .b', 'Choose folder'); await press('.dialog .b', 'Trust this folder'); await not('Do you trust this folder?'); await wait(200)
    assert.equal(await p.run(`window.said.filter((x) => x.cmd === 'git.trust').length`), 1); assert.equal(await p.run(`window.said.filter((x) => x.cmd === 'project.add').length`), 2)
    await added()
  })

  await part('programs', async () => {
    const title = 'Do you trust this folder?', folder = 'C:\\Projects\\pool-site'
    const drop = () => p.run(`dropFolder(${str(folder)})`)
    const calls = () => p.run(`window.said.filter((r) => ['project.add', 'project.trust'].includes(r.cmd)).map(({cmd, args}) => ({cmd, args}))`)
    const add = { cmd: 'project.add', args: { folder } }, choice = (trust) => ({ cmd: 'project.trust', args: { folder, stamp: 'demo-stamp', trust } })
    const start = async (q) => { await open('?full&speed=8' + q); await press('.side > .nav', 'New task'); await drop() }
    const selected = () => until(p, `document.querySelector('.box-u')?.innerText.includes('pool-site')`, 'the original call chose the folder')
    await start(''); await selected(); assert.deepEqual(await calls(), [add])
    await start('&programs'); await sees(title); assert.equal((await focus()).trim(), 'Restrict Git')
    await sees(folder); await sees('.git/hooks/pre-commit'); await sees('[U+202E]'); await sees('Full access'); await shot('programs')
    await p.key('Escape'); await not(title); assert.deepEqual(await calls(), [add])
    await drop(); await sees(title); await p.key('Enter'); await selected()
    assert.deepEqual(await calls(), [add, add, choice(false), add])
    await drop(); await until(p, 'window.said.filter((r) => r.cmd === "project.add").length === 4', 'same folder again')
    await wait(150); await not(title); assert.deepEqual(await calls(), [add, add, choice(false), add, add])
    await start('&programs'); await press('.folder-trust .b', 'Trust this folder'); await selected()
    assert.deepEqual(await calls(), [add, choice(true), add])
    await start('&untrusted&programs'); await press('.ask .b', 'Trust this folder'); await press('.folder-trust .b', 'Restrict Git'); await selected()
    assert.deepEqual(await calls(), [add, add, choice(false), add], 'ownership trust keeps the original drop through the separate Git settings question')
    await start('&programs&trustfail'); await press('.folder-trust .b', 'Restrict Git'); await sees('Your choice couldn’t be saved.')
    assert.deepEqual(await calls(), [add, choice(false)], 'a failed choice never retries the call')

    // A real pointer press reaches the outside-click listeners of both dialogs.
    await open('?full&programs&speed=8'); await addFolder(); await sees(title)
    const cancel = one('.folder-trust .b', 'Cancel')
    await until(p, `${cancel} && !document.querySelector('.folder-trust').getAnimations().length`, 'Cancel is in place')
    const point = await p.run(`(() => { const r = ${cancel}.getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 } })()`)
    for (const type of ['mousePressed', 'mouseReleased']) await p.cdp('Input.dispatchMouseEvent', { type, ...point, button: 'left', clickCount: 1 })
    await not(title); assert.ok(await p.run(`!!document.querySelector('.add-p')`), 'the project picker stays open')
    assert.deepEqual((await calls()).map((r) => r.cmd), ['project.add'])
    await press('.add-p .b', 'Choose folder'); await press('.folder-trust .b', 'Restrict Git')
    await until(p, `!document.querySelector('.add-p')`, 'the project picker closes after adding')
    assert.deepEqual((await calls()).map((r) => r.cmd), ['project.add', 'project.add', 'project.trust', 'project.add'])
  })

  await part('moved', async () => {
    await open('?full&moved&speed=8'); await press('.side > .nav', 'New task'); await p.run(`document.querySelector('[aria-label^="Folder:"]').click()`); await press('.menu .mi', 'tidepool')
    await p.run(`document.querySelector('.box textarea').focus()`); await p.type('Make the buttons bigger'); await p.key('Enter')
    await sees('isn’t there'); await sees('Was it moved or renamed?'); await shot('moved')
    assert.equal(await p.run(`document.querySelector('.box textarea').value`), 'Make the buttons bigger', 'your words are back in the box')
    await press('.dialog .b', 'Find the folder'); await sees('works in D:\\Work\\tidepool now'); await not('Was it moved'); assert.equal((await cmds('project.move'))[0].folder, 'C:\\Projects\\tidepool')
    await p.run(`document.querySelector('.box textarea').focus()`); await p.key('Enter'); await until(p, `document.querySelector('.chat [data-chat]')`, 'the chat')
    // Also from the page of the project.
    await p.run(`document.querySelector('.side-l .side-p').dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, clientX: 60, clientY: 300 }))`); await wait(150); await cmds(''); await press('.menu .mi', 'Project settings'); await press('.pro-page .b', 'More for the folder'); await press('.menu .mi', 'Find the folder'); await wait(300)
    assert.equal((await cmds('project.move')).length, 1)
  })

  await part('waits', async () => {
    await open('?full&slowgit&speed=8'); await sees('Git has been busy in “tidepool”'); await wait(1200); await shot('waits')
    await press('[data-wait] .b', 'Stop'); await not('Git has been busy'); assert.deepEqual(await cmds('wait.stop'), [{ id: 'w1' }])
  })

  await part('clone', async () => {
    const clone = async (q) => { await open(q); await press('.side > .nav', 'New task'); await p.run(`document.querySelector('[aria-label^="Folder:"]').click()`); await pickLast(); await until(p, `document.querySelector('.first-g input')`, 'the box'); await p.run(`document.querySelector('.first-g input').focus()`); await p.type('tide/app'); await press('.first-g .b', 'Clone') }
    await clone('?full&lacks&speed=4'); await sees('is here, but not all of it'); await sees('14 large files and 2 other projects inside it'); await sees('github.com/tide/photos'); await shot('clone'); assert.equal((await cmds('project.extras.get')).length, 0, 'nothing is fetched by itself')
    await press('.dialog .b', 'Get it'); await not('is here, but not all of it'); assert.equal((await cmds('project.extras.get')).length, 1)
    await clone('?full&lacks&nolfs&speed=8'); await sees('need Git LFS'); await press('.dialog .b', 'Get it'); await until(p, one('.dialog .b', 'Get Git LFS'), 'only the large files are left'); await press('.dialog .b', 'Leave it'); await not('not all of it')
    await clone('?full&speed=8'); await not('Add a project'); assert.ok(!(await p.run(has('not all of it'))))
  })

  await part('agent', async () => {
    await open('?empty&slowagent&speed=8'); await sees('Claude Code doesn’t answer yet'); await sees('It’s installed'); await shot('agent'); await cmds('')
    await back(); await wait(150); await back(); await wait(150); assert.equal((await cmds('agents.check')).length, 1, 'one check, also when you come back twice')
    await open('?full&slowagent&speed=8'); await press('.side .nav', 'Settings'); await press('.side-l .nav', 'Agents'); await sees('Doesn’t answer yet'); assert.ok(!(await p.run(has('Not installed'))))
  })
})
if (failed.length) { console.log(`Not good: ${failed.join(', ')}`); process.exitCode = 1 }
