// What the first start says about each agent, without a browser.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createServer } from 'vite'

const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const f = await vite.ssrLoadModule('/src/firstrun-facts.ts')
const label = await vite.ssrLoadModule('/src/startup-label.ts'), { placed } = await vite.ssrLoadModule('/src/term-place.ts')
const agent = (o = {}) => ({ kind: 'claude', version: '3.4.1', found: true, signed_in: true, models: [{ id: 'opus', name: 'Opus 5.5', efforts: [], default: true }, { id: 'sonnet', name: 'Sonnet 5.5', efforts: [], default: false }], limits: [], estimates: [], ...o })
const acp = (o = {}, a = {}) => agent({ kind: 'opencode', version: null, signed_in: null, models: [], acp: { name: 'OpenCode', command: null, on: false, trouble: null, asks_first: true, ...a }, ...o })

test('every way an agent can stand', () => {
  assert.equal(f.standOf(agent()), 'ready')
  assert.equal(f.standOf(agent({ signed_in: null })), 'ready', 'unknown until it runs counts as ready')
  assert.equal(f.standOf(agent({ signed_in: false })), 'signin')
  assert.equal(f.standOf(agent({ found: false, version: null })), 'install')
  assert.equal(f.standOf(agent({ version: null })), 'silent', 'installed, but its check failed')
  assert.equal(f.standOf(acp({ found: false })), 'install')
  assert.equal(f.standOf(acp()), 'off')
  assert.equal(f.standOf(acp({}, { on: true, trouble: 'It started, but it didn’t answer.' })), 'trouble')
  assert.equal(f.standOf(acp({ version: '1.2' }, { on: true })), 'ready')
  assert.equal(f.standOf(acp({ found: false }, { command: 'gemini --acp', on: true })), 'trouble', 'your own command is never "not installed"')
})
test('what a ready agent has, and who pays for it', () => {
  assert.equal(f.lineOf(agent()), 'Opus 5.5 and Sonnet 5.5, with your Claude plan')
  assert.equal(f.lineOf(agent({ key: { plan: false, used: true, chosen: true } })), 'Opus 5.5 and Sonnet 5.5, paid per use with your API key')
  assert.equal(f.lineOf(agent({ kind: 'codex', models: [{ id: 'g', name: 'GPT-6.2 Sol', efforts: [], default: true }] })), 'GPT-6.2 Sol, with your ChatGPT plan')
  const many = agent({ models: ['A', 'B', 'C', 'D', 'E'].map((n) => ({ id: n, name: n, efforts: [], default: false })) })
  assert.equal(f.modelsOf(many), 'A, B and 3 more'); assert.equal(f.modelsOf(agent({ models: [] })), 'Opus, Sonnet and Haiku', 'before it answered')
})
test('what a missing agent needs is one plain sentence, with one way to get it', () => {
  const codex = agent({ kind: 'codex', found: false, version: null })
  assert.match(f.lineOf(codex, 'install', 'Win32'), /choose Windows/)
  assert.match(f.lineOf(codex, 'install', 'MacIntel'), /follow the instructions for macOS/); assert.match(f.lineOf(codex, 'install', 'Linux x86_64'), /for Linux/)
  for (const os of ['MacIntel', 'Linux x86_64', '']) { assert.doesNotMatch(f.lineOf(codex, 'install', os), /Windows/); assert.doesNotMatch(label.installHint(os), /Windows/) }
  assert.equal(label.installHint('Win32'), 'Choose Windows, then check again here.')
  assert.equal(f.getIt.claude.label, 'Get Claude Code'); assert.match(f.getIt.claude.page, /^https:\/\/\S+#install-claude-code$/, 'the step itself: the page begins with what a computer needs')
  assert.equal(f.getIt.opencode.command, 'npm i -g opencode-ai@latest')
  assert.ok(f.optional(acp()) && f.optional(acp({ found: false })) && !f.optional(agent({ found: false, version: null })))
  for (const s of ['ready', 'signin', 'install', 'silent', 'trouble', 'off']) assert.ok(f.standWords[s])
  for (const k of ['claude', 'codex', 'opencode']) { const x = f.factsOf(agent({ kind: k })); assert.ok(x.install && x.signin && x.models && x.pays && x.offline, k) }
  assert.deepEqual(f.shownAgents([agent(), agent({ kind: 'fake' })]).map((a) => a.kind), ['claude'])
})
test('Claude Code says that it needs a paid plan before you install it or sign in', () => {
  const none = agent({ found: false, version: null }), out = agent({ signed_in: false })
  assert.match(f.lineOf(none), /paid Claude plan or an API account/); assert.match(f.lineOf(out), /free plan doesn’t include Claude Code/)
  for (const s of ['install', 'signin']) assert.doesNotMatch(f.lineOf(agent({ kind: 'codex' }), s, 'Win32'), /paid|free plan/, 'nobody checked that for Codex')
})
test('an old Claude Code is not called missing', () => {
  const old = agent({ found: false, version: null, old: 'npm i -g @anthropic-ai/claude-code@latest' }), none = agent({ found: false, version: null })
  assert.equal(f.standOf(old), 'install'); assert.equal(f.wordOf(old), 'needs an update'); assert.match(f.lineOf(old), /too old\. Install or update Claude Code/)
  assert.equal(f.wordOf(none), 'isn’t installed yet'); assert.doesNotMatch(f.lineOf(none), /old|update/)
  assert.ok(!f.outdated(agent({ old: 'claude update' })), 'an older one that still starts is found')
})
test('a terminal that starts again keeps its place in a split', () => {
  assert.deepEqual(placed(['a', 'b', 'c'], 'n', { instead: 'b' }), ['a', 'n', 'c'])
  assert.deepEqual(placed(['a'], 'n', { instead: 'a' }), ['n']); assert.deepEqual(placed(['a', 'b'], 'n', { split: true }), ['a', 'b', 'n']); assert.deepEqual(placed(['a', 'b'], 'n', {}), ['n'])
})
test('examples need no folder, and name the project when there is one', () => {
  assert.equal(f.examplesFor(null).length, 3); assert.ok(f.examplesFor(null).every((x) => !/folder|project/i.test(x.text)))
  assert.match(f.examplesFor('tidepool')[0].text, /tidepool/)
})
test.after(() => vite.close())
