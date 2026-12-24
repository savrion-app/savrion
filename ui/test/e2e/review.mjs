// A task in its own copy: a comment in Review goes back to the agent, and a merge can be taken back before it begins.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { assert, shop, sleep, str } from './lib.mjs'

/// A finished task of the pretend agent in its own copy of a git repository.
export async function ready(t) {
  const dir = shop(join(t.top, 'shop'))
  await t.folder(dir, 'shop')
  await t.click('[aria-label="Works in the folder itself"]'); await t.click('[role=menuitemradio]', 'In its own copy')
  await t.until(`!!document.querySelector('[aria-label="Works in its own copy"]')`, 'it works in a copy')
  await t.say('fix the total')
  await t.until(`!!document.querySelector('.title h1')`, 'the task')
  const id = await t.task()
  await t.wait(() => t.events().some((e) => e.task === id && e.type === 'turn.done'), 'the agent is done', 60_000)
  return { dir, id, copy: join(t.data, 'copies', id) }
}
const git = (dir, ...a) => execFileSync('git', ['-C', dir, ...a], { encoding: 'utf8', windowsHide: true }).trim()

export default [
  ['review: comment, then Send back', async (t) => {
    const { dir, id, copy } = await ready(t)
    assert.match(readFileSync(join(copy, 'src/cart.js'), 'utf8'), /item\.price \* item\.quantity/, 'the change is in the copy')
    assert.doesNotMatch(readFileSync(join(dir, 'src/cart.js'), 'utf8'), /item\.price \* item\.quantity/, 'and not yet in the folder')
    const lines = readFileSync(join(copy, 'src/cart.js'), 'utf8').split('\n').length
    await t.click('button.b.pri', 'Read the changes')
    const sect = '.review .sect[data-path="src/cart.js"]'
    await t.until(`!!document.querySelector(${str(sect + ' .dl.add')})`, 'the changed line in Review')
    const n = await t.run(`document.querySelector(${str(sect + ' .dl.add button.num')}).ariaLabel`)
    await t.click(`${sect} .dl.add button.num`)
    await t.until(`!!document.querySelector('.review .comment textarea')`, 'a box for the comment')
    await t.run(`document.querySelector('.review .comment textarea').focus()`)
    await t.main.type('Keep it, and append src/cart.js please'); await t.key('Enter')
    await t.until(`!!document.querySelector('.tray')`, 'the comment waits to be sent')
    await t.click('.review .bar .b.pri', 'Send back')
    const sent = await t.wait(() => t.events().find((e) => e.task === id && e.type === 'message.user' && e.data.text.includes('Keep it, and append')), 'the comment reached the agent')
    assert.match(sent.data.text, new RegExp(`On src/cart\\.js, line ${n.match(/\d+/)[0]}\\.`), sent.data.text)
    await t.wait(() => readFileSync(join(copy, 'src/cart.js'), 'utf8').split('\n').length > lines, 'the agent acted on it', 30_000)
    await t.until(`!document.querySelector('.review')`, 'back in the chat')
  }],

  ['merge, then undo', async (t) => {
    const { dir, id } = await ready(t)
    const head = git(dir, 'rev-parse', 'HEAD'), before = readFileSync(join(dir, 'src/cart.js'), 'utf8')
    await t.click('.b.to-main')
    await t.wait(() => t.events().some((e) => e.task === id && e.type === 'merge.waiting'), 'the merge waits')
    await t.until(`!!${t.find('.macts .b', 'Undo')}`, 'Undo is offered'); await sleep(1000) // It comes where Merge was, and the second click of a pair doesn't count there.
    await t.click('.macts .b', 'Undo')
    await t.wait(() => t.events().some((e) => e.task === id && e.type === 'merge.undone'), 'the merge is taken back')
    await sleep(11_000) // Longer than the wait before a merge: nothing happens anyway.
    assert.ok(!t.events().some((e) => e.type === 'merge.done'))
    assert.equal(git(dir, 'rev-parse', 'HEAD'), head); assert.equal(readFileSync(join(dir, 'src/cart.js'), 'utf8'), before)
    // And now for real.
    await t.click('.b.to-main')
    await t.wait(() => t.events().filter((e) => e.task === id && e.type === 'merge.waiting').length === 2, 'the second merge waits')
    await t.click('.macts .b', 'Merge now')
    const done = await t.wait(() => t.events().find((e) => e.task === id && e.type === 'merge.done'), 'merged', 30_000)
    assert.notEqual(git(dir, 'rev-parse', 'HEAD'), head)
    assert.match(readFileSync(join(dir, 'src/cart.js'), 'utf8'), /item\.price \* item\.quantity/)
    assert.equal(git(dir, 'status', '--porcelain'), '', 'nothing left over in the folder')
    await t.until(`document.body.innerText.includes(${str(`It's in ${done.data.into} now`)}) || document.body.innerText.includes('It’s in')`, 'the chat says it is in')
  }],
]
