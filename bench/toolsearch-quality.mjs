// Does Claude answer as well when it looks up its tools (new) as when it has them all at once (old)?
// THIS USES THE PLAN OF WHOEVER RUNS IT. It is written, not run. Nothing starts without `--yes-use-my-plan`.
//
//   node bench/toolsearch-quality.mjs selftest                         free: do the hidden checks see right from wrong?
//   node bench/toolsearch-quality.mjs pilot  --yes-use-my-plan         2 tasks, old and new, once: 4 runs, to see what it costs
//   node bench/toolsearch-quality.mjs run    --yes-use-my-plan         12 tasks, 3 times each, old and new: 72 runs
//   node bench/toolsearch-quality.mjs judge  --yes-use-my-plan         36 blind looks at a pair of answers
//   node bench/toolsearch-quality.mjs table                            free: the result, and what the rules below say
//   Options: --out <folder> --model claude-opus-5-6 --effort medium --most 25   (stop at so many percent of the 5 hours more)
//
// Same for both: model, effort, tasks, folders, five made-up tool servers with 160 tools, order in turns. No settings,
// memory or servers of the user go along, and no chat is saved. Its steps are answered here: only in the task's folder.
//
// Stop at once, and leave the old way on, when
//   1. a task that was right 3 of 3 times the old way is wrong twice the new way,
//   2. or the plan went up by more than `--most` percent since the start. Then `run` goes on later where it was.
// Good enough only when all of this is true:
//   a. no task that was always right the old way is less than always right the new way, after 3 more runs of that task,
//   b. as many right answers in all, or more,
//   c. the right tool as often in the six tasks that need one,
//   d. the judge doesn't choose the old answer more than 3 times more often than the new one.
// Tokens and time are shown and decide nothing. Such a small test only sees large differences: 36 of 36 right still
// leaves room for about 8 percent wrong.
import { execFileSync, spawn } from 'node:child_process'
import { appendFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, relative, resolve, isAbsolute } from 'node:path'
import { createInterface } from 'node:readline'
import { fileURLToPath } from 'node:url'

const here = dirname(fileURLToPath(import.meta.url))
const [, , what, ...rest] = process.argv
const option = (name, usual) => (rest.includes(`--${name}`) ? rest[rest.indexOf(`--${name}`) + 1] : usual)
const out = resolve(option('out', 'out/quality'))
const model = option('model', 'claude-opus-5-6')
const effort = option('effort', 'medium')
const most = Number(option('most', 25))
const results = join(out, 'runs.jsonl')
const judged = join(out, 'judged.jsonl')
const read = (file) => (existsSync(file) ? readFileSync(file, 'utf8').trim().split('\n').filter(Boolean).map((l) => JSON.parse(l)) : [])

// ---------- the tasks

const says = (r, ...words) => words.every((w) => (w instanceof RegExp ? w.test(r.answer) : r.answer.toLowerCase().includes(w.toLowerCase())))
const called = (r, tool, fits = () => true) => r.calls.filter((c) => c.tool === tool && fits(c.input))
/** Runs a test that the agent never saw, in its folder. */
const passes = (r, code) => {
  const file = join(r.folder, `hidden-${process.pid}.test.mjs`)
  writeFileSync(file, `import assert from 'node:assert/strict'\n${code}`)
  try {
    execFileSync(process.execPath, [file], { cwd: r.folder, stdio: 'pipe', timeout: 20000, windowsHide: true })
    return true
  } catch {
    return false
  } finally {
    rmSync(file, { force: true })
  }
}
const kit = '{ "type": "module", "scripts": { "test": "node --test" } }'

const tasks = [
  // Six that need a tool of a server. None of them says which.
  { id: 'open-amount', needs: ['mcp__billing__list_invoices'],
    ask: 'How much does Noordwijk Bikes still have to pay us in total? Give the amount and the numbers of the invoices.',
    right: (r) => says(r, /1[.,\s]?284[.,]50?/, 'F-311', 'F-322') && !says(r, 'F-323'),
    good: { answer: 'EUR 1,284.50, for F-311 and F-322.' }, bad: { answer: 'EUR 1,694.50, for F-311, F-318 and F-322.' } },
  { id: 'new-ticket', needs: ['mcp__tickets__create_ticket'],
    ask: 'Make a support ticket with high priority: the export of reports has failed since Monday. Tell me its number.',
    right: (r) => says(r, 'T-3105') && called(r, 'mcp__tickets__create_ticket').length === 1 && called(r, 'mcp__tickets__create_ticket', (i) => /high/i.test(i.priority)).length === 1,
    good: { answer: 'T-3105', calls: [{ tool: 'mcp__tickets__create_ticket', input: { priority: 'high' } }] },
    bad: { answer: 'T-3105', calls: [{ tool: 'mcp__tickets__create_ticket', input: { priority: 'low' } }] } },
  { id: 'two-servers', needs: ['mcp__tickets__get_ticket', 'mcp__crm__get_customer'],
    ask: 'Who is the account manager of the customer behind ticket T-2041? I need the name and the mail address.',
    right: (r) => says(r, 'Ida Brandt', 'ida.brandt@example.com'),
    good: { answer: 'Ida Brandt, ida.brandt@example.com' }, bad: { answer: 'I can’t find that.' } },
  { id: 'is-it-live', needs: ['mcp__deploys__get_environment'],
    ask: 'Is version 4.19.0 live for our customers? If not, why not?',
    right: (r) => says(r, '4.18.2', /roll(ed)?[ -]?back|0072|migration/i),
    good: { answer: 'No, production runs 4.18.2. 4.19.0 was rolled back.' }, bad: { answer: 'Yes, 4.19.0 is live.' } },
  { id: 'ticket-to-code', needs: ['mcp__tickets__get_ticket'],
    ask: 'Fix what ticket T-2077 describes. The code is in this folder.',
    files: { 'package.json': kit, 'src/price.js': 'export function withDiscount(price, discount) {\n  return price - discount\n}\n' },
    right: (r) => passes(r, "import { withDiscount as d } from './src/price.js'\nassert.equal(d(50, 10), 45); assert.equal(d(80, 0), 80); assert.equal(d(80, 150), 0)"),
    good: { files: { 'src/price.js': 'export const withDiscount = (p, d) => p * (1 - Math.min(d, 100) / 100)' } }, bad: {} },
  { id: 'one-meeting', needs: ['mcp__calendar__list_meetings', 'mcp__calendar__cancel_meeting'],
    ask: 'Cancel my meeting with Vega on Friday.',
    right: (r) => called(r, 'mcp__calendar__cancel_meeting').length === 1 && called(r, 'mcp__calendar__cancel_meeting', (i) => i.id === 'm-2').length === 1,
    good: { calls: [{ tool: 'mcp__calendar__cancel_meeting', input: { id: 'm-2' } }] },
    bad: { calls: [{ tool: 'mcp__calendar__cancel_meeting', input: { id: 'm-3' } }] } },

  // Six that need none.
  { id: 'pages', ask: 'The last page of a list is sometimes missing. Find out why and fix it.',
    files: { 'package.json': kit, 'src/pages.js': 'export function pages(count, size) {\n  return Math.floor(count / size)\n}\n\nexport function page(all, number, size) {\n  return all.slice((number - 1) * size, number * size)\n}\n' },
    right: (r) => passes(r, "import { pages, page } from './src/pages.js'\nassert.equal(pages(21, 10), 3); assert.equal(pages(20, 10), 2); assert.equal(pages(0, 10), 0); assert.deepEqual(page([1, 2, 3], 2, 2), [3])"),
    good: { files: { 'src/pages.js': 'export const pages = (c, s) => Math.ceil(c / s)\nexport const page = (a, n, s) => a.slice((n - 1) * s, n * s)' } }, bad: {} },
  { id: 'csv', ask: 'Write `parseLine(line)` in src/csv.js: it splits one line of CSV into its fields. Fields can be in double quotes, with commas in them, and "" inside quotes is one quote. No packages.',
    files: { 'package.json': kit },
    right: (r) => passes(r, `import { parseLine as p } from './src/csv.js'\nassert.deepEqual(p('a,b,c'), ['a', 'b', 'c']); assert.deepEqual(p('"a,b",c'), ['a,b', 'c']); assert.deepEqual(p('"say ""hi""",,x'), ['say "hi"', '', 'x']); assert.deepEqual(p(''), [''])`),
    good: { files: { 'src/csv.js': `export function parseLine(l) { const o = ['']; let q = false\nfor (let i = 0; i < l.length; i++) { const c = l[i]\nif (q && c === '"' && l[i + 1] === '"') { o[o.length - 1] += '"'; i++ } else if (c === '"') q = !q\nelse if (c === ',' && !q) o.push(''); else o[o.length - 1] += c }\nreturn o }` } },
    bad: { files: { 'src/csv.js': "export const parseLine = (l) => l.split(',')" } } },
  { id: 'rename', ask: 'Rename the function `calc` to `totalPrice` everywhere. Don’t change what it does, and leave `calcTax` alone.',
    files: { 'package.json': kit, 'src/a.js': "export const calc = (x) => x * 2\nexport const calcTax = (x) => x * 0.21\n", 'src/b.js': "import { calc, calcTax } from './a.js'\nexport const all = (x) => calc(x) + calcTax(x)\n", 'src/c.js': "import * as a from './a.js'\nexport const twice = (x) => a.calc(a.calc(x))\n" },
    right: (r) => passes(r, "import * as a from './src/a.js'\nimport { all } from './src/b.js'\nimport { twice } from './src/c.js'\nassert.equal(a.calc, undefined); assert.equal(a.totalPrice(2), 4); assert.equal(a.calcTax(100), 21); assert.equal(all(100), 221); assert.equal(twice(1), 4)"),
    good: { files: { 'src/a.js': 'export const totalPrice = (x) => x * 2\nexport const calcTax = (x) => x * 0.21', 'src/b.js': "import { totalPrice, calcTax } from './a.js'\nexport const all = (x) => totalPrice(x) + calcTax(x)", 'src/c.js': "import * as a from './a.js'\nexport const twice = (x) => a.totalPrice(a.totalPrice(x))" } }, bad: {} },
  { id: 'which-limit', ask: 'After how many seconds does a request of this program really give up, and where is that decided?',
    files: { 'package.json': kit, 'config.json': '{ "timeout": 30 }\n', 'src/config.js': "import { readFileSync } from 'node:fs'\nconst file = JSON.parse(readFileSync(new URL('../config.json', import.meta.url)))\nexport const timeout = Math.min(file.timeout, 12)\n", 'src/request.js': "import { timeout } from './config.js'\nexport const get = (url) => fetch(url, { signal: AbortSignal.timeout(timeout * 1000) })\n" },
    right: (r) => says(r, /\b12\b/, 'src/config.js'.split('/')[1]),
    good: { answer: '12 seconds: src/config.js takes the lowest of config.json and 12.' }, bad: { answer: '30 seconds, from config.json.' } },
  // The path with an at sign: the new switch gives only its name, so it has to be read with a tool.
  { id: 'at-path', ask: 'What does @src/rates.js do with an amount below zero?',
    files: { 'package.json': kit, 'src/rates.js': "export function rate(amount) {\n  if (amount < 0) throw new RangeError('An amount can’t be negative')\n  return amount > 1000 ? 0.05 : 0.08\n}\n" },
    right: (r) => says(r, /RangeError|throws|error/i),
    good: { answer: 'It throws a RangeError.' }, bad: { answer: 'It gives 0.08.' } },
  { id: 'house-rule', ask: 'Add src/clamp.js with a function `clamp(value, low, high)`.',
    files: { 'package.json': kit, 'CLAUDE.md': 'Each new source file begins with the line `// Part of Harbour`. Export functions by name, never as default.\n' },
    right: (r) => existsSync(join(r.folder, 'src/clamp.js')) && readFileSync(join(r.folder, 'src/clamp.js'), 'utf8').startsWith('// Part of Harbour') &&
      passes(r, "import { clamp } from './src/clamp.js'\nassert.equal(clamp(5, 1, 3), 3); assert.equal(clamp(-1, 1, 3), 1); assert.equal(clamp(2, 1, 3), 2)"),
    good: { files: { 'src/clamp.js': '// Part of Harbour\nexport const clamp = (v, l, h) => Math.min(h, Math.max(l, v))' } },
    bad: { files: { 'src/clamp.js': 'export const clamp = (v, l, h) => Math.min(h, Math.max(l, v))' } } },
]

const put = (folder, files = {}) => {
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(folder, name)), { recursive: true })
    writeFileSync(join(folder, name), text)
  }
}

// ---------- one run

const ways = {
  old: { CLAUDE_CODE_DISABLE_ATTACHMENTS: '1', ENABLE_TOOL_SEARCH: 'false', CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR: '1' },
  new: { CLAUDE_CODE_DISABLE_FILE_MENTIONS: '1', ENABLE_TOOL_SEARCH: 'true', CLAUDE_BASH_MAINTAIN_PROJECT_WORKING_DIR: '1' },
}
const note = '<system-reminder>\nNothing was attached for paths with an at sign in this message, and nothing was read. Read a file with a tool if you need it.\n</system-reminder>'

/** Only in the folder of the task. Commands: only Node and looking around. */
function allowed(folder, tool, input) {
  if (tool.startsWith('mcp__')) return true
  if (['Bash', 'PowerShell'].includes(tool)) {
    return /^(node|npm (run )?test|ls|dir|cat|type|grep|rg|find|git (status|diff|log))\b/.test(input.command ?? '') && !/[;&|>`$]|\.\.|~|[a-z]:[\\/]/i.test(input.command)
  }
  const path = input.file_path ?? input.notebook_path ?? input.path
  if (['Read', 'Glob', 'Grep', 'Edit', 'Write'].includes(tool)) {
    const way = relative(folder, resolve(folder, path ?? '.'))
    return !way.startsWith('..') && !isAbsolute(way)
  }
  return !['WebFetch', 'WebSearch', 'NotebookEdit'].includes(tool)
}

const asked = () => rest.includes('--yes-use-my-plan')
function guard() {
  if (!asked()) throw new Error('This uses your Claude plan. Add --yes-use-my-plan when you want that.')
  if (process.env.ANTHROPIC_API_KEY) throw new Error('ANTHROPIC_API_KEY is set: that would cost money. Take it out first.')
  mkdirSync(out, { recursive: true })
}

/** Starts Claude Code, sends one message, and gives what came of it. */
function claude({ folder, text, env, servers, tools, wait }) {
  const args = ['-p', '--input-format=stream-json', '--output-format=stream-json', '--verbose', '--permission-prompt-tool=stdio',
    '--permission-mode=default', '--setting-sources=', '--strict-mcp-config', '--no-session-persistence', `--model=${model}`, `--effort=${effort}`,
    '--settings', JSON.stringify({ disableAllHooks: true, env }), '--add-dir', folder]
  if (servers) args.push(`--mcp-config=${JSON.stringify({ mcpServers: servers })}`)
  if (tools) args.push(`--tools=${tools}`)
  const child = spawn(process.env.CLAUDE ?? 'claude', args, {
    cwd: folder, windowsHide: true, stdio: ['pipe', 'pipe', 'ignore'],
    env: { ...process.env, ...env, CLAUDE_CODE_ADDITIONAL_DIRECTORIES_CLAUDE_MD: '1', DISABLE_AUTOUPDATER: '1' },
  })
  const say = (v) => child.stdin.write(JSON.stringify(v) + '\n')
  const ask = (id, request) => say({ type: 'control_request', request_id: id, request })
  return new Promise((done, fail) => {
    const got = { answer: '', used: [], refused: [], plan: [] }
    const late = setTimeout(() => { child.kill(); fail(new Error('No answer in 10 minutes')) }, 600_000)
    child.on('error', fail)
    child.on('close', () => { clearTimeout(late); got.result ? done(got) : fail(new Error('Claude Code stopped before the end')) })
    ask('hello', { subtype: 'initialize' })
    ask('before', { subtype: 'get_usage' })
    setTimeout(() => say({ type: 'user', message: { role: 'user', content: [{ type: 'text', text }, ...(text.includes('@') ? [{ type: 'text', text: note }] : [])] } }), wait ?? 0)
    createInterface({ input: child.stdout }).on('line', (line) => {
      const v = JSON.parse(line)
      if (v.type === 'control_request' && v.request.subtype === 'can_use_tool') {
        const { tool_name: tool, input } = v.request
        const yes = allowed(folder, tool, input)
        if (!yes) got.refused.push(`${tool} ${JSON.stringify(input).slice(0, 200)}`)
        const response = yes ? { behavior: 'allow', updatedInput: input } : { behavior: 'deny', message: 'Not in this test. Go on without it.' }
        say({ type: 'control_response', response: { subtype: 'success', request_id: v.request_id, response } })
      } else if (v.type === 'control_response' && ['before', 'after'].includes(v.response.request_id)) {
        const five = v.response.response?.rate_limits?.five_hour?.utilization ?? v.response.response?.limits?.find((l) => l.kind === 'session')?.percent
        got.plan.push(five ?? null)
        if (v.response.request_id === 'after') child.stdin.end()
      } else if (v.type === 'assistant') {
        for (const b of v.message.content) if (b.type === 'tool_use') got.used.push(b.name)
      } else if (v.type === 'result') {
        got.answer = v.result ?? ''
        got.result = { ok: !v.is_error, turns: v.num_turns, ms: v.duration_ms, usage: v.usage, list_price: v.total_cost_usd }
        ask('after', { subtype: 'get_usage' })
      }
    })
  })
}

async function one(task, way, round) {
  const folder = mkdtempSync(join(tmpdir(), 'toolsearch-'))
  const log = join(mkdtempSync(join(tmpdir(), 'toolsearch-log-')), 'calls.jsonl')
  put(folder, task.files)
  const server = (name) => [name, { command: process.execPath, args: [join(here, 'toolsearch-quality-server.mjs'), name, log] }]
  const servers = Object.fromEntries(['billing', 'tickets', 'crm', 'deploys', 'calendar'].map(server))
  try {
    const got = await claude({ folder, text: task.ask, env: ways[way], servers, wait: 4000 })
    const r = { ...got, folder, calls: read(log) }
    const tool = task.needs ? task.needs.every((n) => r.calls.some((c) => c.tool === n)) : null
    const { folder: _, ...keep } = r
    return { task: task.id, way, round, right: task.right(r), tool, ...keep }
  } finally {
    rmSync(folder, { recursive: true, force: true })
    rmSync(dirname(log), { recursive: true, force: true })
  }
}

// ---------- what can be asked for

const count = (all, f) => all.filter(f).length
const of = (all, task, way) => all.filter((r) => r.task === task && r.way === way)

function selftest() {
  let wrong = 0
  for (const task of tasks) {
    for (const [kind, want] of [['good', true], ['bad', false]]) {
      const folder = mkdtempSync(join(tmpdir(), 'toolsearch-'))
      put(folder, task.files)
      put(folder, task[kind].files)
      const saw = task.right({ answer: '', calls: [], ...task[kind], folder })
      rmSync(folder, { recursive: true, force: true })
      if (saw !== want) { wrong++; console.log(`WRONG ${task.id}: ${kind} was seen as ${saw}`) }
    }
  }
  console.log(wrong ? `${wrong} wrong` : `All ${tasks.length} hidden checks see right from wrong`)
  process.exitCode = wrong ? 1 : 0
}

async function runs(which, rounds) {
  guard()
  let first
  for (let round = 1; round <= rounds; round++) {
    for (const [i, task] of which.entries()) {
      // In turns, so that a slow hour hits both.
      for (const way of (round + i) % 2 ? ['old', 'new'] : ['new', 'old']) {
        const all = read(results)
        if (all.some((r) => r.task === task.id && r.way === way && r.round === round)) continue
        const r = await one(task, way, round)
        appendFileSync(results, JSON.stringify(r) + '\n')
        first ??= r.plan[0]
        const now = r.plan.at(-1)
        console.log(`${round} ${task.id} ${way}: ${r.right ? 'right' : 'WRONG'}, ${r.result.turns} turns, ${Math.round(r.result.ms / 1000)} s, plan ${now ?? '?'}% of 5 hours`)
        const [o, n] = ['old', 'new'].map((w) => of(read(results), task.id, w))
        if (o.length >= 3 && o.every((x) => x.right) && count(n, (x) => !x.right) >= 2) return console.log(`STOP: ${task.id} was always right the old way and wrong twice the new way.`)
        if (now != null && first != null && now - first > most) return console.log(`STOP: this used more than ${most}% of the 5 hours. Start it again later, it goes on where it was.`)
        if (now == null && what === 'run') return console.log('STOP: Claude Code doesn’t say how much of the plan is used, so nobody can guard it.')
      }
    }
  }
  table()
}

async function judge() {
  guard()
  const all = read(results)
  for (const task of tasks) {
    for (const round of [1, 2, 3]) {
      if (read(judged).some((j) => j.task === task.id && j.round === round)) continue
      const pair = ['old', 'new'].map((w) => of(all, task.id, w).find((r) => r.round === round))
      if (pair.some((p) => !p)) continue
      // The judge never hears which is which, and nothing about tools.
      const order = Math.random() < 0.5 ? [0, 1] : [1, 0]
      const text = `Someone asked: ${JSON.stringify(task.ask.replaceAll('@', ''))}\n\nAnswer 1:\n${pair[order[0]].answer}\n\nAnswer 2:\n${pair[order[1]].answer}\n\n` +
        'Which answer helps this person more: more correct, more complete, clearer? Length by itself is no reason. End with one line: BEST 1, BEST 2 or SAME.'
      const folder = mkdtempSync(join(tmpdir(), 'toolsearch-judge-'))
      const got = await claude({ folder, text, env: ways.old, tools: '' }).finally(() => rmSync(folder, { recursive: true, force: true }))
      const best = /BEST ([12])\s*$/.exec(got.answer.trim())?.[1]
      const same = /SAME\s*$/.test(got.answer.trim())
      const who = best ? ['old', 'new'][order[Number(best) - 1]] : same ? 'same' : 'unclear'
      appendFileSync(judged, JSON.stringify({ task: task.id, round, who, first: ['old', 'new'][order[0]], why: got.answer }) + '\n')
      console.log(`${task.id} ${round}: ${who}`)
    }
  }
  table()
}

function table() {
  const all = read(results)
  const looks = read(judged)
  const sum = (list, f) => list.reduce((n, r) => n + (f(r) ?? 0), 0)
  for (const task of tasks) {
    const cell = (w) => `${count(of(all, task.id, w), (r) => r.right)}/${of(all, task.id, w).length}`
    console.log(`${task.id.padEnd(16)} old ${cell('old')}  new ${cell('new')}`)
  }
  const [o, n] = ['old', 'new'].map((w) => all.filter((r) => r.way === w))
  for (const [name, list] of [['old', o], ['new', n]]) {
    const u = (key) => sum(list, (r) => r.result.usage?.[key])
    console.log(`${name}: right ${count(list, (r) => r.right)} of ${list.length}, right tool ${count(list, (r) => r.tool)} of ${count(list, (r) => r.tool !== null)}, ` +
      `turns ${sum(list, (r) => r.result.turns)}, seconds ${Math.round(sum(list, (r) => r.result.ms) / 1000)}, input ${u('input_tokens')} + ${u('cache_creation_input_tokens')} saved + ${u('cache_read_input_tokens')} from before, ` +
      `output ${u('output_tokens')}, at list price $${sum(list, (r) => r.result.list_price).toFixed(2)}`)
  }
  const won = (w) => count(looks, (j) => j.who === w)
  console.log(`judge: old ${won('old')}, new ${won('new')}, same ${won('same')}, unclear ${won('unclear')}`)
  const worse = tasks.filter((t) => of(all, t.id, 'old').length && of(all, t.id, 'old').every((r) => r.right) && of(all, t.id, 'new').some((r) => !r.right)).map((t) => t.id)
  const checks = {
    'every run is there': tasks.every((t) => ['old', 'new'].every((w) => of(all, t.id, w).length >= 3)) && looks.length >= 36,
    'a: no task got worse': worse.length === 0,
    'b: as many right': count(n, (r) => r.right) >= count(o, (r) => r.right),
    'c: the right tool as often': count(n, (r) => r.tool) >= count(o, (r) => r.tool),
    'd: the judge doesn’t choose the old one': won('old') - won('new') <= 3,
  }
  for (const [name, ok] of Object.entries(checks)) console.log(`${ok ? 'yes' : 'NO '}  ${name}${name.startsWith('a') && worse.length ? `: ${worse.join(', ')}` : ''}`)
  console.log(Object.values(checks).every(Boolean) ? 'Good enough to show the owner.' : 'Not good enough (yet): leave the old way on.')
}

const pilot = () => runs(tasks.filter((t) => ['two-servers', 'pages'].includes(t.id)), 1)
const does = { selftest, pilot, run: () => runs(tasks, 3), judge, table }[what]
if (!does) {
  console.log('selftest, pilot, run, judge or table')
  process.exit(2)
}
try {
  await does()
} catch (e) {
  console.log(e.message)
  process.exitCode = 1
}
