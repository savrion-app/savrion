// Signing in to an online server, and the list of services: what they say, without a browser.
import assert from 'node:assert/strict'
import fs from 'node:fs'
import { test } from 'node:test'
import { createServer } from 'vite'

Object.assign(globalThis, { localStorage: { getItem: () => null, setItem() {} }, addEventListener() {}, matchMedia: () => ({ matches: false, addEventListener() {} }) })
const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
test.after(() => vite.close())
const m = await vite.ssrLoadModule('/src/plugs.ts'), c = await vite.ssrLoadModule('/src/catalogue.ts')
const at = '2026-12-22T12:00:00Z', ask = { is: 'sign_in', how: 'x' }, works = { is: 'works' }
const of = (agent, o = {}) => ({ agent, from: { is: 'savrion' }, stuck: null, never: false, off: false, runs: 'https://mcp.notion.com/mcp', names: [], seen: null, ...o })
const item = (...l) => m.merge([{ id: 'server:notion', kind: 'server', name: 'notion', about: '', of: l, brings: [], everywhere: true, here: null, added: true }])[0]
const seen = (state, sign) => ({ seen: { state, at, sign } })

test('each state of a sign-in has its own words and its own next step', () => {
  for (const [sign, word, next] of [[null, 'Not connected', 'Connect'], ['expired', 'Sign-in expired', 'Sign in again'], ['refused', 'Access refused', 'Try again']]) {
    const it = item(of('claude', seen(ask, sign)))
    assert.equal(m.stateOf(it).t, word); assert.equal(m.issue(it), 'sign_in'); assert.equal(m.signHelp[word].do, next)
    assert.deepEqual(m.toSign(it).map((x) => x.agent), ['claude'])
  }
  const both = item(of('claude', seen(works, 'in')), of('codex', seen(ask, 'expired')))
  assert.equal(m.stateOf(both).t, 'Sign-in expired', 'the one that needs you counts')
  assert.deepEqual(m.toSign(both).map((x) => x.agent), ['codex']); assert.deepEqual(m.signedIn(both).map((x) => x.agent), ['claude'])
  assert.equal(m.stateOf(item(of('claude', seen(works, 'in')))).t, 'Connected')
  assert.equal(m.stateOf(item(of('claude', seen(works)))).t, 'Works', 'one that never asked for a sign-in isn’t called connected')
  // Data from before there were sign-ins has no `sign`.
  assert.equal(m.stateOf(item(of('claude', { seen: { state: ask, at } }))).t, 'Not connected')
})

test('Savrion only offers a sign-in that it can start', () => {
  for (const o of [{ from: { is: 'account' }, stuck: 'x' }, { from: { is: 'project' } }, { runs: 'npx -y x' }, { never: true }, { off: true }]) assert.equal(m.toSign(item(of('claude', { ...seen(ask), ...o }))).length, 0, JSON.stringify(o))
})

test('of the page you see only where it is', async () => {
  const s = await vite.ssrLoadModule('/src/plugsign.ts')
  assert.equal(s.signHost('https://auth.notion.example/authorize?state=SECRET'), 'auth.notion.example'); assert.equal(s.signHost('nonsense'), ''); assert.equal(s.waitingFor('server:notion'), null)
})

test('the list of services is whole', () => {
  const { items } = JSON.parse(fs.readFileSync(new URL('../../catalogue/services.json', import.meta.url), 'utf8')), groups = new Set(c.groups.map(([g]) => g))
  assert.ok(items.length >= 40); assert.equal(new Set(items.map((x) => x.id)).size, items.length)
  const names = items.map((x) => m.nameFor(x)); assert.equal(new Set(names).size, names.length, 'two would get the same name')
  for (const x of items) {
    const say = (ok, t) => assert.ok(ok, `${x.id}: ${t}`)
    say(x.kind === 'server' && groups.has(x.group) && x.name && x.maker && x.about, 'its words'); say(!/[.!]$/.test(x.about) && !/[.!]$/.test(x.needs ?? ''), 'the window puts the full stop')
    say(/^https:\/\//.test(x.docs) && /^\d{4}-\d\d-\d\d$/.test(x.checked), 'where and when its address was read'); say(/^[a-z0-9][a-z0-9-]{0,59}$/.test(m.nameFor(x)), 'its name')
    say(['browser', 'none', 'key'].includes(x.signin), 'how you sign in'); say(x.signin !== 'key' || x.add.names?.length && x.needs, 'a key needs its name and a word about it')
    say(x.runs === 'online' ? /https:\/\/\S/.test(x.add.text) && x.licence === null : /^(npx -y|uvx) /.test(x.add.text) && x.licence, 'online, or a program with a licence')
    say(x.by === 'official' || x.by === 'community' && x.licence && x.updated && /^Not made by /.test(x.needs), 'a community one says so')
    for (const u of x.used ?? []) say(u.n > 0 && /^https:\/\//.test(u.from) && u.at, 'a number has a source and a date')
    say(!/\bmcp\b/i.test(`${x.about} ${x.needs ?? ''}`), 'no word that only programmers know')
  }
  assert.deepEqual(items.filter((x) => x.recommended).map((x) => x.recommended).sort(), [2, 4, 6, 8])
})
