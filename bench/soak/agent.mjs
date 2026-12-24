// A pretend agent that is a program of its own (Agent Client Protocol). No model and no internet. What it does is in the message, see
// words.mjs. `node agent.mjs <log file> <folder for its chats>`. It never does anything without a message that asks for it.
import { spawn } from 'node:child_process'
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { createInterface } from 'node:readline'
import { answer, asked, tag } from './words.mjs'
const [, , file, chats] = process.argv, sleep = (ms) => new Promise((r) => setTimeout(r, ms))
if (file === '--stays') { setInterval(() => {}, 60_000); await new Promise(() => {}) } // A program that the agent left running, such as a website.
const log = (what) => appendFileSync(file, `${Date.now()} ${process.pid} ${what}\n`), put = (v) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...v }) + '\n')
mkdirSync(chats, { recursive: true }); log('start')
let mode = 'yolo', made = 0, calls = 0; const tops = new Map(), stopped = new Set(), waits = new Map()
const options = () => [{ id: 'mode', name: 'Mode', category: 'mode', type: 'select', currentValue: mode, options: [{ value: 'default', name: 'Ask' }, { value: 'plan', name: 'Plan' }, { value: 'yolo', name: 'Do everything' }] }, { id: 'which', name: 'Model', category: 'model', type: 'select', currentValue: 'soak', options: [{ value: 'soak', name: 'Soak one' }] }]
const told = (s) => join(chats, s + '.jsonl')
const ask = (method, params) => new Promise((r) => { const id = `ask${++calls}`; waits.set(id, r); put({ id, method, params }) })

async function prompt(s, text) {
  const what = asked(text); if (!what) { log(`other ${s}`); return 'end_turn' }
  const { n, kind } = what, update = (u) => put({ method: 'session/update', params: { sessionId: s, update: u } }), say = (t) => update({ sessionUpdate: 'agent_message_chunk', content: { type: 'text', text: t } })
  log(`heard ${tag(n)} ${kind} ${s}`); stopped.delete(s)
  const step = async (title, kindOf, input, does, may = false) => {
    const id = `${process.pid}-${++calls}`; update({ sessionUpdate: 'tool_call', toolCallId: id, title, kind: kindOf, status: 'pending', rawInput: input, content: [] })
    if (may) {
      const r = await ask('session/request_permission', { sessionId: s, toolCall: { toolCallId: id }, options: [{ optionId: 'yes', name: 'Yes', kind: 'allow_once' }, { optionId: 'no', name: 'No', kind: 'reject_once' }] })
      if (r?.outcome?.optionId !== 'yes') { update({ sessionUpdate: 'tool_call_update', toolCallId: id, status: 'failed', content: [] }); return }
    }
    const out = await does?.(); update({ sessionUpdate: 'tool_call_update', toolCallId: id, status: 'completed', content: [{ type: 'content', content: { type: 'text', text: out ?? 'ok' } }] })
  }
  if (kind === 'steps') for (let i = 0; i < 12 && !stopped.has(s); i++) await step(i % 3 ? 'Read src/cart.js' : 'npm test', i % 3 ? 'read' : 'execute', i % 3 ? { path: 'src/cart.js' } : { command: 'npm test' }, async () => { await sleep(300); return `${'a line of what it said\n'.repeat(40)}` })
  if (kind === 'ask') await step('npm test', 'execute', { command: 'npm test' }, async () => 'All tests pass.', true)
  if (kind === 'file') await step(`docs/${tag(n)}.md`, 'edit', { path: `docs/${tag(n)}.md` }, async () => { const dir = join(tops.get(s), 'docs'); mkdirSync(dir, { recursive: true }); writeFileSync(join(dir, `${tag(n)}.md`), `# ${tag(n)}\n\n${'A line of the page.\n'.repeat(60)}`); return 'Written.' })
  if (kind === 'stays') await step('npm start', 'execute', { command: 'npm start' }, async () => { const c = spawn(process.execPath, [import.meta.filename, '--stays', file], { stdio: 'ignore', windowsHide: true }); log(`left ${c.pid}`); return 'It runs.' })
  // Only one text in the turn: what the chat keeps has to be exactly this.
  const whole = answer(what), size = kind === 'long' ? 160 : 24, wait = kind === 'long' ? 4 : 50; let said = ''
  for (let i = 0; i < whole.length && !stopped.has(s); i += size) {
    const part = whole.slice(i, i + size); said += part; say(part)
    if (kind === 'crash' && i > whole.length / 8) { await sleep(100); log(`crash ${tag(n)}`); process.exit(3) }
    await sleep(wait)
  }
  appendFileSync(told(s), JSON.stringify({ n, text, said }) + '\n'); log(`${stopped.has(s) ? 'stopped' : 'done'} ${tag(n)}`)
  return stopped.has(s) ? 'cancelled' : 'end_turn'
}
createInterface({ input: process.stdin }).on('line', async (l) => {
  const { id, method, params: p, result } = JSON.parse(l)
  if (!method) { waits.get(id)?.(result); waits.delete(id); return }
  if (method === 'session/cancel') { stopped.add(p.sessionId); return }
  if (id === undefined) return
  if (method === 'initialize') put({ id, result: { protocolVersion: 1, agentInfo: { name: 'soak', version: '1.0.0' }, agentCapabilities: { loadSession: true, promptCapabilities: { image: false } } } })
  else if (method === 'session/new') { const s = `soak-${process.pid}-${Date.now()}-${++made}`; tops.set(s, p.cwd); writeFileSync(told(s), ''); log(`new ${s}`); put({ id, result: { sessionId: s, configOptions: options() } }) }
  else if (method === 'session/load') {
    const s = p.sessionId; if (!existsSync(told(s))) return put({ id, error: { code: -32603, message: 'no such chat' } })
    tops.set(s, p.cwd); log(`load ${s}`)
    // As a real one: it tells the whole old chat again.
    for (const [i, x] of readFileSync(told(s), 'utf8').split('\n').filter(Boolean).map((x) => JSON.parse(x)).entries()) for (const [is, t] of [['user_message_chunk', x.text], ['agent_message_chunk', x.said]]) put({ method: 'session/update', params: { sessionId: s, update: { sessionUpdate: is, messageId: `old${i}`, content: { type: 'text', text: t } } } })
    put({ id, result: { configOptions: options() } })
  } else if (method === 'session/set_config_option') { if (p.configId === 'mode') mode = p.value; put({ id, result: { configOptions: options() } }) }
  else if (method === 'session/prompt') put({ id, result: { stopReason: await prompt(p.sessionId, p.prompt.map((x) => x.text ?? '').join('\n')) } })
  else put({ id, error: { code: -32601, message: 'no such method' } })
}).on('close', () => { log('end'); process.exit(0) })
