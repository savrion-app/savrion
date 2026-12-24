// Nothing of ours acts before React has heard that a box changed. React hears it at the root of the page, on the way up. Whoever asks for a
// drawing before that has the older words drawn over your letter, or a tick undone. So: listen on the window or the document, without `true`.
// Run with `node --test test/listeners.mjs`. It doesn't see a listener that is added under another name.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { parseSync } from 'vite'

// These act early on purpose. Each was read: none of them asks React for a drawing while a box changes.
const known = {
  'aside.tsx click': 'on the row of tabs, where no box is',
  'subagents-panel.tsx click': 'on the row of tabs, where no box is',
  'dragchat.ts click': 'stops the click of a drag that ended',
  'filetab.tsx click': 'stops the click of a drag that ended',
  'growing.ts input': 'measures the box itself',
  'link.ts input': 'keeps the time',
  'motion.ts click': 'measures what folds',
  'motion.ts input': 'ends movements and keeps the time',
  'pdf/frame.ts click': 'a page of its own, without React',
}
// A box tells of itself by `input`, a tick by `click`, a list by `change`.
const early = (text, file) => {
  const { program, errors } = parseSync(file, text, { lang: file.endsWith('x') ? 'tsx' : 'ts' }), out = [], say = (n) => text.slice(n.start, n.end)
  const quoted = (list) => [...(/^\w+$/.test(list) ? text.match(new RegExp(`const ${list}\\b[^=]*=([^\\]]*)`))?.[1] ?? '' : list).matchAll(/'([^']+)'/g)].map((m) => m[1])
  assert.deepEqual(errors, [], file)
  const go = (n, up) => {
    if (Array.isArray(n)) return n.forEach((x) => go(x, up))
    if (!n || typeof n !== 'object') return
    const call = n.type === 'CallExpression' && say(n.callee).replaceAll('?', '').match(/^(?:([\s\S]*)\.)?addEventListener$/)
    if (call) {
      const [e, , o] = n.arguments, own = (x) => say(x).split(/\W+/).includes(say(e))
      // The names stand in the call, in the `for` around it, in the list before `.forEach`, or in a list with a name.
      const loop = up.findLast((x) => (x.type === 'ForOfStatement' && own(x.left)) || (x.type === 'CallExpression' && x.callee.property?.name === 'forEach' && x.arguments[0]?.params?.some(own)))
      const names = e.type === 'Literal' ? [e.value] : loop ? quoted(say(loop.right ?? loop.callee.object)) : []
      assert.ok(names.length, `${file}: which event is ${say(n).slice(0, 80)}?`)
      const whole = /^(window|globalThis|document)?$/.test(call[1] ?? ''), first = !!o && !/^false$|^\{(?![\s\S]*capture)|capture: ?false/.test(say(o))
      // On anything smaller than the document it's early either way. `change` there is mostly a setting of the system, such as dark or light.
      for (const name of names) if (['input', 'click'].includes(name) ? first || !whole : name === 'change' && first) out.push(`${file} ${name}`)
    }
    for (const k in n) if (typeof n[k] === 'object') go(n[k], [...up, n])
  }
  go(program, [])
  return out
}

test('nothing new acts before React hears that a box changed', () => {
  const src = new URL('../src/', import.meta.url), files = readdirSync(src, { recursive: true }).map((f) => f.replaceAll('\\', '/')).filter((f) => /\.tsx?$/.test(f) && !/(^|\/)demo/.test(f))
  assert.ok(files.length > 100, `${files.length} files`)
  const found = new Set(files.flatMap((f) => early(readFileSync(new URL(f, src), 'utf8'), f)))
  assert.deepEqual([...found].filter((x) => !known[x]), [], 'listen on the window or the document, without `true`')
  assert.deepEqual(Object.keys(known).filter((x) => !found.has(x)), [], 'gone, so take it off the list')
})

test('it sees the ways to be early', () => {
  const of = (text) => early(text, 'x.ts')
  for (const t of ["document.addEventListener('input', f, true)", "addEventListener('click', f, { capture: true })", "addEventListener('change', f, options)", "box.addEventListener('input', f)", "for (const e of ['keydown', 'input']) document?.addEventListener?.(e, f, true)", "const ON = ['input', 'blur']\nfor (const e of ON) box.addEventListener(e, f)", "['click'].forEach((e) => box.addEventListener(e, f))"]) assert.equal(of(t).length, 1, t)
  for (const t of ["document.addEventListener('input', f)", "addEventListener('click', f, { passive: true })", "addEventListener('keydown', f, true)", "dark.addEventListener('change', f)"]) assert.deepEqual(of(t), [], t)
})
