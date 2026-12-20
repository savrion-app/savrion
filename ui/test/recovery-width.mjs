import { until, withEdge } from './edge.mjs'
import { join } from 'node:path'
import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'

await withEdge(async p => {
  const issues = []
  for (const [width, height, text] of [[480, 400, 13], [480, 400, 18], [768, 520, 13]]) {
    const key = width + '-' + text
    await p.size(width, height)
    await p.open('?full&still')
    await until(p, () => document.querySelector('.start .box'), 'new task')
    await p.run(text => {
      localStorage.settings = JSON.stringify({ text })
      localStorage['draft:new'] = JSON.stringify('Other independent draft')
      localStorage['draft:starting'] = JSON.stringify([
        { text: 'Keep my original question.\nDo not send it again.', files: ['C:\\Projects\\Example\\' + 'LongFileName'.repeat(12) + '.txt'] },
        { text: '', files: ['another-attachment.png'], source: 'Claude Code' },
      ])
    }, text)
    await p.open('?full&still&keep', true)
    await until(p, () => document.querySelectorAll('[data-recovered-start]').length === 2, 'two recovered messages')
    // Everything is open at once: the words, the files and the steps.
    await p.run(() => document.querySelector('[data-recovered-start] textarea').focus())
    await p.key('Tab')
    await p.run(() => document.fonts.ready.then(() => new Promise(resolve => setTimeout(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))), 500))))
    const result = await p.run(() => {
      const el = document.querySelector('[data-recovered-start]')
      const b = el.querySelector('.rc-a button'), r = b.getBoundingClientRect()
      return {
        selectable: getComputedStyle(el.querySelector('textarea')).userSelect === 'text' && el.querySelector('.chip-m').title.endsWith('.txt'),
        overflow: el.scrollWidth - el.clientWidth,
        pageOverflow: el.parentElement.scrollWidth - el.parentElement.clientWidth,
        focus: b === document.activeElement,
        visible: b.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2)),
        draft: document.querySelector('.start .box textarea').value,
      }
    })
    if (process.env.RECOVERY_SHOTS) writeFileSync(join(process.env.RECOVERY_SHOTS, key + '.png'), await p.shot())
    if (!result.selectable || result.overflow > 1 || result.pageOverflow > 1 || !result.focus || !result.visible) issues.push({ key, ...result })
    assert.equal(result.draft, 'Other independent draft')
  }
  // Unreadable attachment metadata can't prevent access to the other words and files.
  await p.run(() => {
    localStorage['draft:starting'] = JSON.stringify([
      null,
      { text: 'Legacy', files: ['legacy.txt'] },
      { id: '327ff7ea-6df3-44c1-a45d-b177301c9514', text: 'Partly damaged', files: [{ toString: null }, 'valid.txt'] },
    ])
  })
  await p.open('?full&still&keep', true)
  await until(p, () => document.querySelectorAll('[data-recovered-start]').length === 2, 'readable recovery rows')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].map(e => e.value)),
    ['Legacy', 'Partly damaged'])
  assert.ok(await p.run(() => [...document.querySelectorAll('[data-recovered-start] .chip-m > span')].some(e => e.textContent === 'valid.txt')))
  assert.match(await p.run(() => document.body.innerText), /One attachment can.t be read/)
  assert.equal(await p.run(() => JSON.parse(localStorage['draft:starting'])[2].files[0].toString), null)
  for (const files of [[{ toString: null }, 'readable.txt'], { broken: true }]) {
    await p.run(value => {
      localStorage['draft:new:files'] = JSON.stringify(value)
    }, files)
    await p.open('?full&still&keep', true)
    await until(p, () => document.querySelector('.start .box textarea'), 'draft with damaged attachments')
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Other independent draft')
    if (Array.isArray(files)) await until(p, () => document.querySelector('.start .box')?.textContent.includes('readable.txt'), 'remaining file')
    await until(p, () => document.querySelector('.start .box [role=alert] button'), 'attachment warning')
    assert.match(await p.run(() => document.querySelector('.start .box').textContent), /Check your attachments/)
    assert.deepEqual(await p.run(() => JSON.parse(localStorage['draft:new:files'])), files)
    await p.run(() => document.querySelector('.start .box textarea').focus())
    await p.key('Enter')
    assert.equal(await p.run(() => document.querySelector('.start .box textarea').value), 'Other independent draft')
    await p.run(() => document.querySelector('.start .box [role=alert] button').click())
    await until(p, () => !document.querySelector('.start .box [role=alert]') &&
      !localStorage['draft:new:files']?.includes('{'), 'confirmed removal of unreadable entries')
    assert.deepEqual(await p.run(() => JSON.parse(localStorage['draft:new:files'] ?? '[]')), Array.isArray(files) ? ['readable.txt'] : [])
    await p.open('?full&still&keep', true)
    await until(p, () => document.querySelector('.start .box textarea')?.value === 'Other independent draft', 'reopened draft')
    assert.equal(await p.run(() => !!document.querySelector('.start .box [role=alert]')), false)
  }
  // A stale list survived a competing write. A newer revision and a separate
  // attachment are still durable, even though neither appears in that list.
  await p.run(() => {
    const id = crypto.randomUUID()
    localStorage['draft:starting'] = JSON.stringify([{ id, revision: crypto.randomUUID(), text: 'Removed', files: [] }])
    for (const text of ['Edited', 'Attachment']) {
      const revision = crypto.randomUUID()
      localStorage['draft:starting:copy:' + revision] = JSON.stringify({
        id: text === 'Edited' ? id : { toString: null }, revision, text, files: [text + '.txt'],
      })
    }
  })
  await p.open('?full&still&keep', true)
  await until(p, () => document.querySelectorAll('[data-recovered-start]').length === 2, 'independent copies')
  assert.deepEqual(await p.run(() => [...document.querySelectorAll('[data-recovered-start] textarea')].map(e => e.value).sort()),
    ['Attachment', 'Edited'])
  await p.run(() => {
    const row = [...document.querySelectorAll('[data-recovered-start]')].find(e => e.querySelector('textarea').value === 'Edited')
    ;[...row.querySelectorAll('button')].find(b => b.innerText === 'Discard').click()
  })
  await until(p, () => Object.keys(localStorage).filter(k => k.startsWith('draft:starting:copy:')).length === 1, 'one remaining revision')
  await p.open('?full&still&keep', true)
  await until(p, () => document.querySelector('[data-recovered-start] .chip-m > span')?.textContent === 'Attachment.txt', 'recovered file')
  assert.equal(await p.run(() => document.querySelectorAll('[data-recovered-start]').length), 1)
  assert.deepEqual(p.errors, [])
  assert.deepEqual(issues, [])
})
