// Headless demo. This measures the browser part of startup, not WebView creation or engine startup.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

function probe() {
  const result = window.sample = { sends: 0 }
  window.heard = r => { if (r.cmd === 'task.start') result.sends++ }
  const observer = new MutationObserver(() => {
    const box = document.querySelector('.start .box textarea')
    if (!result.ready && box?.checkVisibility() && !box.disabled && !box.readOnly) {
      box.focus()
      if (document.activeElement !== box) return
      result.ready = performance.now()
      box.addEventListener('keydown', e => { if (e.key === 'Enter') result.enter = performance.now() })
    }
    if (result.enter && document.querySelector('.chat [data-chat]')) {
      result.chat = performance.now() - result.enter
      observer.disconnect()
    }
  })
  observer.observe(document, { childList: true, subtree: true })
}

await withEdge(async p => {
  await p.size(1440, 900)
  await p.cdp('Page.addScriptToEvaluateOnNewDocument', { source: '(' + probe.toString() + ')()' })
  const samples = [], paired = !!process.env.STARTUP_PAIR
  for (let i = 0; i < Number(process.env.SAMPLES || 3); i++) {
    const build = paired ? ['before', 'after', 'after', 'before'][i % 4] : 'after'
    await p.open((paired ? 'demo-' + build + '/index.html' : '') + '?empty&still')
    await until(p, 'window.sample.ready', 'new chat ready')
    await p.type('Check this example')
    await until(p, "document.querySelector('.start textarea')?.value === 'Check this example'", 'first input')
    await p.key('Enter')
    await until(p, 'window.sample.chat && document.documentElement.hasAttribute("data-parts")', 'chat and preload')
    const sample = await p.run(() => {
      const { ready, chat, sends } = window.sample
      const early = performance.getEntriesByType('resource').filter(r => r.startTime < ready && /\/(overview|pulls|issues)-[^/]+\.js$/.test(r.name)).length
      return { ready: Math.round(ready), chat: Math.round(chat), sends, early }
    })
    samples.push({ build, ...sample })
    assert.equal(sample.sends, 1)
    if (build === 'after') {
      assert.ok(await p.run(() => performance.getEntriesByType('resource').some(r => /\/task-title-.*\.js$/.test(r.name))), 'task title loads separately')
      await until(p, 'document.querySelector(".title-l h1") && document.querySelector(".chat .box textarea")', 'task title and follow-up')
    }
    assert.deepEqual(p.errors, [])
  }
  console.log(JSON.stringify(samples))
  assert.ok(samples.every(s => s.build !== 'after' || !s.early), 'optional screens started loading before the first composer was ready')
})
