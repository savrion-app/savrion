import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

// Lose the renderer without an unload event. The browser owns the profile,
// so the new renderer can only see what actually reached the browser.
await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
    window.starts = []
    window.heard = r => {
      if (['task.start', 'task.send', 'task.schedule'].includes(r.cmd)) starts.push(r.cmd)
      if (r.cmd !== 'task.start') return
      // The send ID outlives the renderer, so the copy can be checked against it.
      localStorage.setItem('test:send', r.args.send ?? '')
      const enqueue = window.queueMicrotask.bind(window)
      window.queueMicrotask = fn => {
        if (String(fn).includes('structuredClone')) window.waitingForReply = true
        else enqueue(fn)
      }
    }
  ` })
  for (const scenario of ['plain', 'follow', 'attachment', 'interrupted recovery', 'interrupted attachment', 'interrupted rollback attachment', 'interrupted text attachment']) {
    const follow = scenario === 'plain' ? '' : 'Keep my second message'
    const attachment = scenario.endsWith('attachment')
    await p.open('?full&still&accounts')
    if (attachment) {
      await until(p, () => document.querySelector('.start .box'), 'new task')
      await p.run(() => { localStorage['draft:new:files'] = JSON.stringify(['example.txt']) })
      await p.open('?full&still&accounts&keep', true)
      await until(p, () => document.querySelector('.start .box')?.textContent.includes('example.txt'), 'original attachment')
    }
    await until(p, () => document.activeElement?.matches('.start .box textarea'), 'ready for first message')
    await p.type('Check this example')
    await p.key('Enter')
    await until(p, () => window.waitingForReply && document.activeElement?.matches('.box.waits textarea'), 'reply blocked')
    if (follow) await p.type(follow)
    assert.deepEqual(await p.run(() => window.starts), ['task.start'])
    if (scenario.startsWith('interrupted')) {
      // Only the original was saved. Refuse the next write, then lose the
      // renderer before it can clean up or retry.
      const { identifier } = await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: `
        const method = ${attachment && scenario !== 'interrupted text attachment' ? '"removeItem"' : '"setItem"'}
        // Once the first write fails, also deny rollback for this case.
        if (${scenario.includes('rollback') || scenario.includes('text attachment')}) {
          const put = Storage.prototype.setItem
          Storage.prototype.setItem = function(k, v) {
            if (window.refused && k.startsWith('draft:new')) throw new DOMException('Full', 'QuotaExceededError')
            return put.call(this, k, v)
          }
        }
        const write = Storage.prototype[method]
        Storage.prototype[method] = function(k, v) {
          if (k === (method === 'removeItem' ? 'draft:new:files' : 'draft:new')) { window.refused = true; throw new DOMException('Full', 'QuotaExceededError') }
          return write.call(this, k, v)
        }
      ` })
      await p.crashRenderer()
      await p.open('?full&still&accounts&keep', true)
      await until(p, () => window.refused && document.querySelector('[data-recovered-start]'), 'interrupted recovery write')
      await p.cdp('Page.removeScriptToEvaluateOnNewDocument', { identifier })
    }
    await p.crashRenderer()
    for (let restart = 0; restart < 2; restart++) {
      await p.open('?full&still&accounts&keep', true)
      await until(p, () => document.querySelector('.start .box textarea'), 'reopened editor')
      assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), follow)
      // The cards load with their own small script, right after the editor.
      await until(p, () => document.querySelector('[data-recovered-start]'), 'recovery card')
      assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].map(e => e.value)), ['Check this example'])
      assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] .chip-m > span')].map(e => e.textContent)), attachment ? ['example.txt'] : [])
      assert.equal(await p.run(() => localStorage.getItem('draft:new:files')), null)
      // The kept copy has the ID that went with task.start, so a task that began finds it.
      const sent = await p.run(() => localStorage.getItem('test:send'))
      assert.match(sent, /^[0-9a-f-]{36}$/)
      assert.deepEqual(await p.run(() => Object.keys(localStorage).filter(k => k.startsWith('draft:starting:copy:')).map(k => JSON.parse(localStorage[k]).id)), [sent])
      if (restart === 0) {
        // Right after the crash the engine may still be starting the task: nothing that could send it twice.
        await until(p, () => document.querySelector('[data-recovered-start] h3')?.textContent === 'Still starting', 'still starting')
        assert.ok(await p.run(() => ![...document.querySelectorAll('[data-recovered-start] button')].some(b => b.innerText === 'Put back in the box')))
        // Later: move the copy's time back past the moment the task would surely be there.
        await p.run(() => {
          const back = c => ({ ...c, at: new Date(Date.parse(c.at) - 180_000).toISOString() })
          for (const k of Object.keys(localStorage).filter(k => k.startsWith('draft:starting:copy:'))) localStorage[k] = JSON.stringify(back(JSON.parse(localStorage[k])))
          if (localStorage['draft:starting']) localStorage['draft:starting'] = JSON.stringify(JSON.parse(localStorage['draft:starting']).map(back))
        })
        continue
      }
      // The pretend engine starts empty again, so no task has this message.
      assert.match(await p.run(() => document.querySelector('[data-recovered-start] h3').textContent), /wasn.t sent/)
      assert.ok(await p.run(() => [...document.querySelectorAll('[data-recovered-start] button')].some(b => b.innerText === 'Put back in the box')))
      assert.equal(await p.run(() => localStorage.getItem('draft:interrupted')), null)
      assert.deepEqual(await p.run(() => window.starts), [])
    }
    console.log('Recovered after renderer crash', scenario)
  }
  assert.deepEqual(p.errors, [])
})
