// What there is to add: the file with skills and plugins, the order, the numbers and what is told before a yes. Without a browser.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import { test } from 'node:test'
import { createServer } from 'vite'

Object.assign(globalThis, { localStorage: { getItem: () => null, setItem() {} }, addEventListener() {}, matchMedia: () => ({ matches: false, addEventListener() {} }) })
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
test.after(() => vite.close())
const c = await vite.ssrLoadModule('/src/catalogue.ts'), m = await vite.ssrLoadModule('/src/plugs.ts'), d = await vite.ssrLoadModule('/src/demo-skills.ts'), a = await vite.ssrLoadModule('/src/skillfacts.ts')
const file = (p) => fs.readFileSync(new URL(p, import.meta.url), 'utf8'), { items } = JSON.parse(file('../../catalogue/skills.json')), ours = c.fromReady(d.ready)

test('every entry says whose it is, under which licence, and where its number comes from', () => {
  const groups = new Set(c.groups.map(([g]) => g))
  assert.ok(items.length >= 60 && items.length <= 130, `${items.length}`); assert.equal(new Set(items.map((x) => x.id)).size, items.length)
  for (const x of items) {
    const say = (ok, t) => assert.ok(ok, `${x.id}: ${t}`)
    say(['skill', 'plugin'].includes(x.kind) && groups.has(x.group) && x.name && x.maker && x.licence, 'its words')
    say(x.about.length < 120 && !/[.!]$/.test(x.about), 'one line without a full stop'); say(/^https:\/\//.test(x.source), 'its page')
    say(['official', 'community'].includes(x.by) && ['text', 'scripts', 'program'].includes(x.runs), 'who and what')
    say('files' in x.add ? /^[0-9a-f]{40}$/.test(x.add.files.commit) && x.add.files.paths.length : x.add.own.claude || x.add.own.codex, 'a fixed version, or the command of an agent')
    say(x.used?.length, 'a number'); for (const u of x.used) say(u.n > 0 && /^https:\/\//.test(u.from) && /^\d{4}-\d\d-\d\d$/.test(u.at), 'a source and a date')
  }
  assert.ok(items.filter((x) => x.by === 'official').length > items.length / 2)
})

test('the most used comes first, and installs count for more than stars', () => {
  const o = (id, ...used) => ({ id, name: id, used }), s = (n) => ({ what: 'stars', n, of: 'github' }), i = (n) => ({ what: 'installs', n, of: 'claude' })
  assert.deepEqual(c.mostUsed([o('none'), o('stars', s(90000)), o('few', i(10)), o('many', i(5000), s(10))]).map((x) => x.id)[0], 'many')
  assert.equal(c.mostUsed([o('none'), o('few', s(1))]).at(-1).id, 'none')
})

test('a number is never told as more than it is, and says who counted', () => {
  assert.deepEqual([999, 1999, 19_999, 1_319_975].map(c.few), ['999', '1.9k', '19k', '1.3M'])
  const n = c.number({ maker: 'X', used: [{ what: 'stars', n: 5000, of: 'github', from: 'x', at: '2026-12-22' }, { what: 'installs', n: 1234, of: 'skills_sh', from: 'x', at: '2026-12-22' }] })
  assert.equal(n.t, '1.2k installs'); assert.match(n.full, /1,234 installs, counted by skills\.sh on 22 December 2026/)
  assert.equal(c.number({ maker: 'X' }), null)
})

test('eight are recommended: two of ours, two official skills, four services', () => {
  const all = [...ours, ...items, ...JSON.parse(file('../../catalogue/services.json')).items]
  assert.deepEqual(c.recommended(all).map((x) => x.recommended), [1, 2, 3, 4, 5, 6, 7, 8])
  for (const x of c.recommended(all)) assert.notEqual(x.by, 'community', x.id)
})

test('searching finds by name, maker and what it does', () => {
  const all = [...ours, ...items], first = (q) => c.search(all, q)[0]?.id
  assert.equal(first('better text'), 'savrion/better-text'); assert.equal(first('frontend design'), 'anthropic/frontend-design')
  assert.ok(c.search(all, 'word document').some((x) => x.id === 'anthropic/docx')); assert.equal(c.search(all, 'zzzz').length, 0)
})

test('the demo has the same skills of ours as the engine', () => {
  const rust = [...file('../../crates/engine/src/plugins/skills/ready.rs').matchAll(/^\s+"([a-z-]+)", "([a-z]+)", "([^"]+)", "([^"]+)", (None|Some\((\d)\));/gm)].map((x) => ({ id: x[1], group: x[2], title: x[3], about: x[4], recommended: x[6] ? +x[6] : undefined }))
  assert.equal(rust.length, 11); assert.deepEqual(d.ready.map((x) => ({ ...x })), rust)
})

test('the link of a skill isn’t taken for an MCP server', () => {
  for (const t of ['https://github.com/anthropics/skills', 'https://skills.sh/a/b/c', 'npx skills add https://github.com/a/b --skill c', '$ npx -y skills@latest add a/b', 'a/b', 'https://example.com/x/SKILL.md']) assert.ok(m.skillLink(t), t)
  for (const t of ['https://mcp.sentry.dev/mcp', 'npx -y @playwright/mcp@latest', 'claude mcp add x -- npx y', 'sentry', '', '{ "mcpServers": {} }']) assert.ok(!m.skillLink(t), t)
})

test('what it can do by itself is said before the yes', () => {
  const one = { name: 'x', about: '', text: '', runs: [], allows: [], scripts: [], files: 1, tells: false, there: [] }
  const plan = (s, p) => ({ stamp: '', kind: 'skill', name: 'x', maker: 'somebody', says: null, source: 'https://github.com/a/b', version: null, licence: null, skills: [{ ...one, ...s }], left: [], choices: [], commands: [], notes: [], no: null, ...p })
  const said = (...l) => a.facts(plan(...l)).map((f) => f.t).join('\n')
  assert.match(said({}), /From somebody, and not checked by Savrion\. It has no licence[\s\S]*Only text/)
  assert.match(said({ runs: ['curl x'] }), /runs 1 command without asking/); assert.match(said({ allows: ['Bash'] }), /every command runs without asking you/)
  assert.match(said({ allows: ['Bash(*)'] }), /every command/); assert.doesNotMatch(said({ allows: ['Bash(git *)'] }), /every command/)
  assert.match(said({ scripts: ['a.py'] }), /1 file that an agent can run/); assert.doesNotMatch(said({ runs: ['x'] }), /Only text/)
  assert.match(said({}, { left: ['its MCP servers', 'its hooks'] }), /not its MCP servers and its hooks/)
  assert.match(said({}, { maker: null, source: 'C:\\x' }), /From a folder on this computer/)
  // A version of a stranger under the name of a project: that comes first, and no maker is named.
  const other = 'This version isn’t in the main version of this project. Someone else may have made it.', from = { maker: null, notes: [other, 'Something else.'] }
  assert.match(said({}, from), /^This version isn’t in the main version of this project\. Someone else may have made it\n/); assert.doesNotMatch(said({}, from), /From |Something else/)
  assert.equal(a.stranger(plan({}, from)), other); assert.equal(a.stranger(plan({}, { notes: ['Something else.'] })), undefined)
})
