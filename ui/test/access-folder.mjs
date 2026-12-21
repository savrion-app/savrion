// A restored account and its file keep the permission the user saw.
import assert from 'node:assert/strict'
import { until, withEdge } from './edge.mjs'

await withEdge(async p => {
  await p.size(1440, 900)
  const focus = () => p.run(() => document.querySelector('.start .box textarea').focus())
  const modeLabel = () => p.run(() => 'Setting: ' + document.querySelector('.box [data-shot=pick]').getAttribute('aria-label').split('Setting: ')[1])
  for (const reload of [false, true]) {
    await p.open('?full&still&accounts&copies')
    await until(p, () => document.querySelector('[aria-label="Folder: tidepool"]'), 'original folder')
    await p.run(() => {
      const project = JSON.parse(localStorage['project'])
      if (!project) throw Error('missing demo project')
      localStorage['project-starts'] = JSON.stringify({ [project]: { setting: 'ask_me' } })
      localStorage['mode'] = JSON.stringify('on_its_own')
      localStorage['mode-told'] = 'true'
    })
    await p.open('?full&still&accounts&copies&keep', true)
    await until(p, () => document.querySelector('.box [aria-label$="Setting: Ask me"]'), 'project overrides global Full access')
    await p.run(() => document.querySelector('.box [aria-label^="Model:"]').click())
    await until(p, () => document.querySelector('[data-account=acc-work]'), 'Work account')
    await p.run(() => document.querySelector('[data-account=acc-work]').click())
    await until(p, () => document.querySelector('[data-account=acc-work][aria-checked=true]'), 'Work selected')
    await p.key('Escape')
    await until(p, () => !document.querySelector('.models'), 'menu closed')
    await focus()
    await p.type('Review the saved note')
    await p.run(() => window.dropFiles(['C:\\example\\work-note.txt']))
    await until(p, () => localStorage['draft:new:files']?.includes('work-note.txt') &&
      JSON.parse(localStorage['draft:new:destination'] || '{}').account === 'acc-work', 'Work attachment saved')
    await p.open('?full&still&accounts&copies&keep', true)
    await until(p, () => document.querySelector('.start .box')?.innerText.includes('work-note.txt') &&
      document.querySelector('[aria-label="Folder: tidepool"]'), 'saved attachment restored')
    await p.run(() => {
      window.starts = []
      window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r.args) }
    })
    assert.equal(await modeLabel(), 'Setting: Ask me')
    const before = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
    assert.equal(before.account, 'acc-work')
    await p.run(() => document.querySelector('[aria-label="Folder: tidepool"]').click())
    await until(p, () => [...document.querySelectorAll('.menu .mi')].some(b => b.innerText.startsWith('docs-site')), 'second folder')
    await p.run(() => [...document.querySelectorAll('.menu .mi')].find(b => b.innerText.startsWith('docs-site')).click())
    await until(p, () => document.querySelector('[aria-label="Folder: docs-site"]'), 'folder changed')
    const after = await p.run(() => JSON.parse(localStorage['draft:new:destination']))
    assert.ok(after.project && after.project !== before.project)
    assert.equal(after.account, 'acc-work', 'a folder switch must not silently reroute a saved file')
    const displayed = await modeLabel()
    if (reload) {
      await p.open('?full&still&accounts&copies&keep', true)
      await until(p, () => document.querySelector('[aria-label="Folder: docs-site"]') &&
        document.querySelector('.start .box')?.innerText.includes('work-note.txt'), 'new folder and file restored')
      await p.run(() => {
        window.starts = []
        window.heard = r => { if (['task.start', 'task.schedule'].includes(r.cmd)) window.starts.push(r.args) }
      })
    }
    const restored = await modeLabel()
    await focus()
    await p.key('Enter')
    await until(p, () => window.starts.length, 'explicit send')
    assert.deepEqual(await p.run(() => window.starts.map(a => [a.project, a.agent, a.account, a.files, a.setting])),
      [[after.project, 'claude', 'acc-work', ['C:\\example\\work-note.txt'], 'ask_me']], 'choosing a folder must not grant Full access')
    assert.deepEqual([displayed, restored], ['Setting: Ask me', 'Setting: Ask me'])
    assert.deepEqual(p.errors, [])
  }
})
