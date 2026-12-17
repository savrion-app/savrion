// A copy needs a commit author too. The demo never reads or writes real Git settings.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async (p) => {
  const click = async (selector, title) => {
    const b = `[...document.querySelectorAll('${selector}')].find(b => b.checkVisibility() && b.getAttribute('aria-disabled') !== 'true' && (b.title || b.innerText.trim()).startsWith('${title}'))`
    await until(p, b, title)
    await p.run(`${b}.click()`)
  }
  for (const chat of [false, true]) {
    await p.size(1440, 900)
    await p.open('?full&still')
    await until(p, 'window.savrionDemo && document.querySelector(".nav.task")', 'demo')
    await p.run(() => {
      // The engine reports a missing author after the merge checks, back in Ready.
      const copy = window.structuredClone
      window.structuredClone = (value, options) => {
        const reply = copy(value, options)
        if (reply.t === 'snapshot') {
          const task = reply.snapshot.tasks.find(t => t.title.startsWith('Fix double'))
          window.project = task.project
          task.problem = { kind: 'git_name', text: "Git doesn't know your name and email address yet. Every commit needs them.", detail: 'git config --global user.name "Your Name"\ngit config --global user.email "you@example.com"' }
          window.structuredClone = copy
        }
        return reply
      }
      window.said = []
      window.heard = r => window.said.push(r)
      window.restart()
    })
    await until(p, 'window.project', 'missing Git author')
    await click('.nav.task', 'Fix double')
    await until(p, 'document.querySelector(".review .sect")', 'Review')
    if (chat) {
      await click('.review .bar .b', 'Chat')
      await until(p, 'document.querySelector(".chat .box")', 'Chat')
    }
    assert.doesNotMatch(await p.run('document.body.innerText'), /Files changed since|Show the first one/)
    const setup = () => click(chat ? '.to-main' : '.review .bar .b', 'Set Git name')
    await setup()
    const name = () => until(p, 'document.activeElement?.matches(".com-i[type=text]")', 'name first')
    await name()
    await p.key('Escape')
    await until(p, '!document.querySelector(".com-w")', 'closed')
    assert.deepEqual(await p.run("said.filter(r => ['git.name', 'task.merge'].includes(r.cmd))"), [])
    await setup()
    await name()
    await p.type('Sam')
    await p.key('Enter')
    await until(p, 'document.activeElement?.type === "email"', 'email next')
    await p.type('sam')
    await p.key('Enter')
    await until(p, 'document.body.innerText.includes("isn’t a whole email address")', 'invalid address')
    assert.equal(await p.run("said.some(r => r.cmd === 'task.merge')"), false)
    await p.type('@example.com')
    if (chat) await p.run(() => window.savrionDemo.sneak('Fix double charge', 'payments/keys.ts'))
    await click('.fold-d .b', 'Save and merge')
    await until(p, chat ? 'document.body.innerText.includes("changed since you looked")' : 'document.body.innerText.includes("Nothing is merged yet")', 'merge only what was reviewed')
    assert.deepEqual(await p.run("said.filter(r => r.cmd === 'git.name').at(-1).args"), { project: await p.run('window.project'), name: 'Sam', email: 'sam@example.com', all: false })
    const merges = await p.run("said.filter(r => r.cmd === 'task.merge')")
    assert.equal(merges.length, 1)
    assert.ok(merges[0].args.seen)
    assert.deepEqual(p.errors, [])
    console.log('ok   Git name for merge from', chat ? 'Chat' : 'Review')
  }
})
