// What a pull request waits for, the text of strangers, and the text that's posted.
import assert from 'node:assert/strict'
import { after, test } from 'node:test'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import { createServer } from 'vite'

const keep = new Map()
Object.assign(globalThis, {
  localStorage: { getItem: (k) => keep.get(k) ?? null, setItem: (k, v) => keep.set(k, v), removeItem: (k) => keep.delete(k), clear: () => keep.clear() },
  location: { search: '' }, document: { hidden: true, documentElement: { dataset: {}, style: { setProperty() {}, getPropertyValue: () => '' }, toggleAttribute() {} }, body: {}, addEventListener() {} }, window: globalThis, innerWidth: 1440, innerHeight: 900,
  getComputedStyle: () => ({ fontSize: '13px' }), matchMedia: () => ({ matches: false, addEventListener() {} }), addEventListener() {}, requestAnimationFrame: (f) => setTimeout(f),
})
const web = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const { canMerge, canWait, firstLine, readable, standOf } = await web.ssrLoadModule('/src/github.ts'), { whole } = await web.ssrLoadModule('/src/topull.tsx'), { Markdown, mdReady } = await web.ssrLoadModule('/src/md.tsx')
await mdReady
after(() => web.close())

const ci = (name, state) => ({ id: '1', run: '1', name, state, began: null, ended: null, url: null, says: null })
const pull = (o = {}) => ({ number: 1, title: 'A', author: 'sam', mine: true, state: 'open', head: 'a', branch: 'b', fork: null, into: 'main', lines: { files: 1, added: 1, removed: 0 }, opened: '', updated: '', merged: null, merged_by: null, fits: 'clean', verdict: 'none', approved_by: [], changes_by: [], asked: [], asks_me: false, ci: [ci('tests', 'passed')], open_talks: 0, comments: 0, labels: [], closes: [], risk: 'low', risk_why: null, matter: [], read: [], merging: null, stopped: null, ...o })
const hub = { can_write: true }

test('what a pull request waits for, the most urgent first', () => {
  for (const [o, you, mark, head] of [
    [{}, true, 'ready', 'Ready to merge'],
    [{ matter: ['a', 'b'], read: ['a'] }, true, 'ready', 'Read 1 file, then merge'],
    [{ ci: [ci('tests', 'failed'), ci('lint', 'passed')], verdict: 'changes_asked' }, true, 'fail', 'tests fails'],
    [{ ci: [ci('tests', 'failed'), ci('lint', 'failed')] }, true, 'fail', '2 checks fail'],
    [{ fits: 'clash' }, true, 'warn', 'It doesn’t fit on main anymore'],
    [{ verdict: 'changes_asked', changes_by: ['mira'] }, true, 'ask', 'mira asks for changes'],
    [{ ci: [ci('tests', 'running')] }, false, 'ci', 'CI runs'],
    [{ verdict: 'needed', asked: ['mira', 'noor'] }, false, 'wait', 'Waits for mira and noor'],
    [{ verdict: 'needed' }, true, 'ask', 'Nobody was asked to review it'],
    [{ state: 'draft' }, false, 'draft', 'Still a draft'],
    [{ mine: false, author: 'mira', asks_me: true, matter: ['a'] }, true, 'ask', 'mira asks you to read 1 file'],
    [{ mine: false, author: 'dependabot[bot]' }, false, 'wait', 'By dependabot'],
    // A pull request of someone else that fails isn't your work.
    [{ mine: false, author: 'mira', ci: [ci('tests', 'failed')] }, false, 'wait', 'tests fails'],
    [{ merging: { head: 'a', way: 'squash', until: null, started: false }, ci: [ci('tests', 'running')] }, false, 'merging', 'Merging'],
  ]) { const s = standOf(pull(o)); assert.deepEqual([s.you, s.mark, s.head], [you, mark, head]) }
})
test('one click merges only when nothing is in the way', () => {
  assert.ok(canMerge(hub, pull()))
  for (const o of [{ matter: ['a'] }, { ci: [ci('t', 'failed')] }, { ci: [ci('t', 'running')] }, { fits: 'clash' }, { fits: 'blocked' }, { verdict: 'needed' }, { verdict: 'changes_asked' }, { state: 'draft' }, { merging: {} }]) assert.ok(!canMerge(hub, pull(o)), JSON.stringify(o))
  assert.ok(!canMerge({ can_write: false }, pull()))
  assert.ok(canWait(hub, pull({ ci: [ci('t', 'running')], fits: 'blocked' })))
  assert.ok(!canWait(hub, pull({ ci: [ci('t', 'running')], matter: ['a'] })) && !canWait(hub, pull()) && !canWait(hub, pull({ ci: [ci('t', 'running'), ci('u', 'failed')] })))
})
test('the text of a stranger never becomes HTML and loads nothing', () => {
  const text = '<!-- for you only -->\n<details><summary>More</summary>\n\nHi <b>there</b><br>you\n\n</details>\n<img width="1" src="https://example.com/track.png" alt="shot"> <img src="javascript:alert(1)">\n<script>alert("no")</script>\n<a href="javascript:alert(1)" onclick="x()">x</a>\n\n```html\n<!-- stays --><img src="https://example.com/a.png">\n```'
  const t = readable(text), html = renderToStaticMarkup(createElement(Markdown, { text: t }))
  assert.ok(!t.includes('for you only') && t.includes('**More**') && t.includes('Hi **there**') && t.includes('![shot](https://example.com/track.png)'))
  assert.ok(t.includes('<!-- stays --><img src="https://example.com/a.png">'), 'code stays as it is')
  assert.ok(!/<(script|img|iframe|a)\b[^>]*(src|onclick|javascript)/i.test(html), html); assert.ok(html.includes('&lt;script&gt;'))
  assert.equal(firstLine('<!-- x -->\n## **Steps** to see it\nmore'), 'Steps to see it')
})
test('the text that is posted', () => {
  const s = (...l) => l.map((text) => ({ text, from: '' }))
  assert.equal(whole(s('Why', '- a: one', '- b: two', ' ', '- c: three', 'Closes #1.'), null), 'Why\n\n- a: one\n- b: two\n- c: three\n\nCloses #1.')
  assert.equal(whole(s('Why'), '<!-- Thanks -->\n## What changed\n<!-- In a few words -->\n\n## Checked\n- [ ] On a phone\n'), '<!-- Thanks -->\n## What changed\n<!-- In a few words -->\n\nWhy\n\n## Checked\n- [ ] On a phone')
  assert.equal(whole(s('Why'), 'No heading'), 'Why\n\nNo heading')
})
