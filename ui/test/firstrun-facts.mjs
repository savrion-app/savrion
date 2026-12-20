// What the first start says about each agent, without a browser.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { createServer } from 'vite'

const vite = await createServer({ configFile: false, server: { middlewareMode: true, ws: false, watch: null }, appType: 'custom', logLevel: 'error', optimizeDeps: { noDiscovery: true } })
const f = await vite.ssrLoadModule('/src/firstrun-facts.ts')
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
  assert.match(f.lineOf(agent({ kind: 'codex', found: false, version: null })), /choose Windows/)
  assert.equal(f.getIt.claude.label, 'Get Claude Code'); assert.match(f.getIt.claude.page, /^https:\/\//)
  assert.equal(f.getIt.opencode.command, 'npm i -g opencode-ai@latest')
  assert.ok(f.optional(acp()) && f.optional(acp({ found: false })) && !f.optional(agent({ found: false, version: null })))
  for (const s of ['ready', 'signin', 'install', 'silent', 'trouble', 'off']) assert.ok(f.standWords[s])
  for (const k of ['claude', 'codex', 'opencode']) { const x = f.factsOf(agent({ kind: k })); assert.ok(x.install && x.signin && x.models && x.pays && x.offline, k) }
  assert.deepEqual(f.shownAgents([agent(), agent({ kind: 'fake' })]).map((a) => a.kind), ['claude'])
})
test('examples need no folder, and name the project when there is one', () => {
  assert.equal(f.examplesFor(null).length, 3); assert.ok(f.examplesFor(null).every((x) => !/folder|project/i.test(x.text)))
  assert.match(f.examplesFor('tidepool')[0].text, /tidepool/)
})
test.after(() => vite.close())
