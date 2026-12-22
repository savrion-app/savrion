// A small agent for speed tests (Agent Client Protocol). No model, no internet. What it does is the second word: "bench hi".
import { appendFileSync } from 'node:fs'
import { createInterface } from 'node:readline'
const log = (what) => appendFileSync(process.argv[2], `${Date.now()} ${process.pid} ${what}\n`)
log('start')
const put = (v) => process.stdout.write(JSON.stringify({ jsonrpc: '2.0', ...v }) + '\n'), sleep = (ms) => new Promise((r) => setTimeout(r, ms))
const session = 'bench' + process.pid, stopped = new Set()
const update = (u) => put({ method: 'session/update', params: { sessionId: session, update: u } })
const say = (text) => update({ sessionUpdate: 'agent_message_chunk', content: { type: 'text', text } })
const options = [{ id: 'mode', name: 'Mode', category: 'mode', type: 'select', currentValue: 'yolo', options: [{ value: 'default', name: 'Ask' }, { value: 'plan', name: 'Plan' }, { value: 'yolo', name: 'Do everything' }] }, { id: 'which', name: 'Model', category: 'model', type: 'select', currentValue: 'bench', options: [{ value: 'bench', name: 'Bench one' }] }]
const para = (n) => n % 6 === 5 ? '\n```ts\nexport function total' + n + '(items: Item[]) {\n  return items.reduce((sum, item) => sum + item.price * item.quantity, 0)\n}\n```\n\n'
  : n % 6 === 3 ? `\n- Point ${n}: the order keeps one key\n- And every retry sends **that same key** again\n\n` : `Part ${n} looks at how the order is paid, where the retry starts and what \`charge(order)\` gives back when the line drops. `
let step = 0
async function prompt(text) {
  const [, what, arg] = /bench (\w+) ?(\w*)/.exec(text) ?? []
  log('prompt ' + what)
  if (what === 'hi') return say('LEDGERMARK is the first word of this answer.')
  if (what === 'stream') {
    const end = Date.now() + 1000 * (+arg || 60)
    for (let n = 0; Date.now() < end; n++) for (const part of para(n).match(/[\s\S]{1,16}/g)) { say(part); await sleep(50); if (stopped.has(session)) return } // About 80 tokens a second.
    return say('\n\nSTREAMEND')
  }
  if (what === 'busy') { // Busy, and nothing new to read.
    say('It runs.'); update({ sessionUpdate: 'tool_call', toolCallId: 'run', title: 'Run the tests', kind: 'execute', status: 'in_progress', rawInput: { command: 'npm test' }, content: [] })
    for (const end = Date.now() + 1000 * (+arg || 60); Date.now() < end && !stopped.has(session);) await sleep(200)
    return say('Done.')
  }
  if (what === 'long') {
    for (let n = 1; n <= (+arg || 1000); n++) {
      say(`Step ${n} of ${arg || 1000}.` + (n % 5 ? '' : '\n```js\nconst step = ' + n + '\nrun(step)\n```'))
      const id = 'step' + ++step
      update({ sessionUpdate: 'tool_call', toolCallId: id, title: 'Read notes.md', kind: 'read', status: 'pending', rawInput: { path: 'notes.md' }, content: [] })
      update({ sessionUpdate: 'tool_call_update', toolCallId: id, status: 'completed', content: [{ type: 'content', content: { type: 'text', text: 'a small file' } }] })
      if (n % 20 === 0) await sleep(15)
    }
    return say('LONGTHREAD-END')
  }
  say('The repository is unchanged. This is a short, finished answer.')
}
createInterface({ input: process.stdin }).on('line', async (l) => {
  const v = JSON.parse(l), { id, method, params } = v
  if (method === 'session/cancel') return void stopped.add(session)
  if (id === undefined || !method) return
  if (method === 'initialize') put({ id, result: { protocolVersion: 1, agentInfo: { name: 'bench', version: '1.0.0' }, agentCapabilities: { loadSession: true, promptCapabilities: { image: false } } } })
  else if (method === 'session/new') put({ id, result: { sessionId: session, configOptions: options } })
  else if (method === 'session/load' || method === 'session/set_config_option') put({ id, result: { configOptions: options } })
  else if (method === 'session/prompt') { await prompt(params.prompt.map((p) => p.text ?? '').find((t) => /bench \w/.test(t)) ?? ''); put({ id, result: { stopReason: 'end_turn' } }) }
  else put({ id, error: { code: -32601, message: 'no such method' } })
}).on('close', () => process.exit(0))
