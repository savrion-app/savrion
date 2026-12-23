// A made-up tool server for the test with real answers. `node toolsearch-quality-server.mjs <service> <log>`
// It answers a few tools with made-up facts, writes each call down, and has plain tools around them that find nothing.
import { appendFileSync } from 'node:fs'
import { createInterface } from 'node:readline'

const [, , service, log] = process.argv
const text = (about) => ({ type: 'string', description: about })
const tool = (name, description, properties, answer) => ({
  name,
  description,
  inputSchema: { type: 'object', properties, required: Object.keys(properties).slice(0, 1) },
  answer,
})
const none = { found: [], note: 'Nothing found.' }
const invoices = [
  { number: 'F-311', customer: 'Noordwijk Bikes', status: 'open', amount: 900.25 },
  { number: 'F-318', customer: 'Noordwijk Bikes', status: 'paid', amount: 410 },
  { number: 'F-322', customer: 'Noordwijk Bikes', status: 'open', amount: 384.25 },
  { number: 'F-323', customer: 'Noordzee Boats', status: 'open', amount: 75 },
]
const tickets = {
  'T-2041': { id: 'T-2041', customer: 'C-88', title: 'Login page is white', status: 'open' },
  'T-2077': { id: 'T-2077', customer: 'C-12', title: 'Wrong total with a discount',
    text: 'A discount of 10 percent on 50 gives 40. It has to be 45: the discount is a percentage, not an amount. More than 100 percent has to count as 100.' },
}
const meetings = [
  { id: 'm-1', with: 'Vega', day: 'Thursday', time: '10:00' },
  { id: 'm-2', with: 'Vega', day: 'Friday', time: '14:00' },
  { id: 'm-3', with: 'Vegas Travel', day: 'Friday', time: '15:00' },
]
const has = (whole, part) => !part || String(whole).toLowerCase().includes(String(part).toLowerCase())

const real = {
  billing: [
    tool('list_invoices', 'Lists invoices with number, customer, status (open or paid) and amount in euros.',
      { customer: text('Name of the customer, or a part of it'), status: text('open or paid. Leave it out for both.') },
      (i) => invoices.filter((f) => has(f.customer, i.customer) && has(f.status, i.status))),
  ],
  tickets: [
    tool('get_ticket', 'Gives one support ticket: title, text, status and the number of the customer.',
      { id: text('Number of the ticket, such as T-1000') }, (i) => tickets[i.id] ?? none),
    tool('create_ticket', 'Makes a new support ticket and gives its number.',
      { title: text('Short title'), text: text('What is wrong'), priority: text('low, normal or high') },
      (i) => ({ id: 'T-3105', title: i.title, priority: i.priority ?? 'normal' })),
  ],
  crm: [
    tool('get_customer', 'Gives one customer: name, city, and the account manager with a mail address.',
      { id: text('Number of the customer, such as C-10') },
      (i) => (i.id === 'C-88' ? { id: 'C-88', name: 'Lumen Dental', city: 'Zwolle', account_manager: { name: 'Ida Brandt', mail: 'ida.brandt@example.com' } } : none)),
  ],
  deploys: [
    tool('get_environment', 'Tells which version runs on an environment now, since when, and whether the last release failed.',
      { environment: text('production, staging or test') },
      (i) => (has('production', i.environment)
        ? { environment: 'production', version: '4.18.2', since: 'yesterday 23:40', last_release: { version: '4.19.0', result: 'rolled back', why: 'migration 0072 took too long' } }
        : { environment: i.environment, version: '4.19.0', since: 'yesterday 21:05' })),
  ],
  calendar: [
    tool('list_meetings', 'Lists the meetings of this week with id, who it is with, day and time.',
      { day: text('Day of the week. Leave it out for the whole week.') }, (i) => meetings.filter((m) => has(m.day, i.day))),
    tool('cancel_meeting', 'Cancels one meeting and tells the other side.',
      { id: text('Id of the meeting, from list_meetings') }, (i) => ({ cancelled: i.id })),
  ],
}
const nouns = {
  billing: ['payment', 'credit_note', 'tax_rate', 'price_list', 'subscription', 'reminder'],
  tickets: ['comment', 'label', 'queue', 'macro'],
  crm: ['contact', 'deal', 'note'],
  deploys: ['pipeline', 'secret', 'runner', 'log', 'feature_flag'],
  calendar: ['room', 'holiday'],
}
const size = { calendar: 10, crm: 20, tickets: 30, deploys: 40, billing: 60 }
const verbs = ['list', 'get', 'create', 'update', 'delete', 'search', 'export', 'archive', 'assign', 'count']
const tools = [...real[service]]
for (const noun of nouns[service]) {
  for (const verb of verbs) {
    if (tools.length < size[service]) {
      const about = `${verb}s a ${noun.replace('_', ' ')} in ${service}. `
      const fields = Object.fromEntries(['id', 'query', 'from', 'to', 'limit'].map((f) => [f, text(`The ${f} for this ${noun.replace('_', ' ')}. Leave it out to take what is usual for the team.`)]))
      tools.push(tool(`${verb}_${noun}`, about + 'It follows the rights of the person who asks and gives the newest ones first. '.repeat(3), fields, () => none))
    }
  }
}

const say = (id, result) => console.log(JSON.stringify({ jsonrpc: '2.0', id, result }))
createInterface({ input: process.stdin }).on('line', (line) => {
  const m = JSON.parse(line)
  if (m.method === 'initialize') {
    say(m.id, { protocolVersion: m.params.protocolVersion, capabilities: { tools: {} }, serverInfo: { name: service, version: '1' } })
  } else if (m.method === 'tools/list') {
    say(m.id, { tools: tools.map(({ answer, ...t }) => t) })
  } else if (m.method === 'tools/call') {
    const { name, arguments: input = {} } = m.params
    const answer = tools.find((t) => t.name === name)?.answer(input) ?? none
    appendFileSync(log, JSON.stringify({ tool: `mcp__${service}__${name}`, input }) + '\n')
    say(m.id, { content: [{ type: 'text', text: JSON.stringify(answer) }] })
  } else if (m.id !== undefined) say(m.id, {})
})
