import { workDemo } from './demo-work'
import type { Change, FileChange, Problem, Reply, Request, Task, TermInfo, TreeEntry, World } from './types'

/// The files and the terminals of the recording. Like demo.ts it's never part of the real app.
/// ?manyfiles has a folder with 100,000 files. ?noshell can't open a terminal. ?seefiles=<names> has files of other kinds in `files/`, which only the
/// server of test/see.mjs can give. The names stand between commas.

type File = FileChange & { diff: string }
type Needs = { on: (k: string) => boolean; world: World; send: (...c: Change[]) => void; files: (t: Task) => File[]; path: (s: string) => string }
const bad = (text: string, detail: string | null = null): Problem => ({ kind: 'other', text, detail })

export const LIST = `.github/workflows/ci.yml .gitignore .env README.md package.json pnpm-lock.yaml tsconfig.json vite.config.ts
docs/architecture.md docs/pricing.md docs/start-night.png docs/release.md design/week-crossed.png design/week-hidden.png design/logo.svg design/reference.png
payments/README.md payments/charge.ts payments/currency.ts payments/retry.ts payments/webhook.ts payments/index.ts payments/retry.test.ts payments/refund.ts payments/invoice/number.ts payments/invoice/pdf.ts payments/invoice/lines.ts
src/main.tsx src/style.css src/app/App.tsx src/app/routes.ts src/app/planner.ts src/app/planner.test.ts src/app/notices.ts src/app/Week.tsx src/app/WeekDay.tsx src/app/Lesson.tsx src/app/Settings.tsx src/app/calendar/export.ts src/app/calendar/ics.ts
src/lib/money.ts src/lib/money.test.ts src/lib/date.ts src/lib/db.ts src/lib/mail.ts src/lib/log.ts src/ui/Button.tsx src/ui/Dialog.tsx src/ui/Field.tsx src/ui/Menu.tsx src/ui/Table.tsx
server/index.ts server/session.ts server/health.ts server/limits.ts migrations/0001_start.sql migrations/0002_coaches.sql migrations/0003_lessons.sql migrations/0004_prices.sql
scripts/seed.ts scripts/backup.ps1 tests/checkout.spec.ts tests/planner.spec.ts tests/login.spec.ts
node_modules/react/index.js node_modules/react/package.json node_modules/vite/package.json dist/index.html dist/assets/index-4f2a.js`.split(/\s+/)

const README = `# Tidepool

Lessons, coaches and payments for swimming schools. A school plans its week here, and parents book and pay.

![The start screen at night](docs/start-night.png)

## Start

1. Install with \`pnpm install\`
2. Make the database with \`pnpm run migrate\`
3. Start with \`pnpm dev\` and open [localhost:5173](http://localhost:5173)

| Part | What it does |
| --- | --- |
| \`src/app\` | Everything you see |
| \`payments\` | Charges, refunds and invoices |
| \`server\` | The API and the sessions |

## Payments

A charge that fails is tried again **once**. Read more in [the prices](docs/pricing.md) or look at [retry.ts](payments/retry.ts).

- [x] Cards
- [x] iDEAL
- [ ] Direct debit

\`\`\`ts
const charge = await retry(() => stripe.charge(order), { key: order.id })
\`\`\`
`
const CODE = `import { db } from '../lib/db'
import { addWeeks, startOfWeek } from '../lib/date'
import type { Coach, Lesson, Week } from './types'

/// Everything a coach sees of one week, in the order of the day.
export async function planWeek(coach: Coach, day = new Date()): Promise<Week> {
  const from = startOfWeek(day), to = addWeeks(from, 1)
  const lessons = await db.lessons.between(coach.id, from, to)

  return {
    from,
    to,
    lessons: lessons.sort((a, b) => a.starts.getTime() - b.starts.getTime()),
    free: freeHours(coach, lessons),
  }
}

/// The hours in which nothing is planned yet.
function freeHours(coach: Coach, lessons: Lesson[]): number[] {
  const taken = new Set(lessons.map((l) => l.starts.getHours()))
  const out: number[] = []
  for (let h = coach.opens; h < coach.closes; h++) {
    if (!taken.has(h)) out.push(h)
  }
  return out
}

/// Moves a lesson, and tells everyone who booked it.
export async function move(lesson: Lesson, starts: Date) {
  if (starts < new Date()) throw new Error('This time has passed already')
  const clash = await db.lessons.at(lesson.coach, starts)
  if (clash) throw new Error(\`\${clash.title} is already planned then\`)

  await db.lessons.update(lesson.id, { starts })
  for (const booking of await db.bookings.of(lesson.id)) {
    await notify(booking.parent, \`\${lesson.title} moved to \${starts.toLocaleString()}\`)
  }
}

async function notify(parent: string, text: string) {
  const address = await db.parents.mail(parent)
  if (!address) return
  await db.outbox.add({ to: address, text, at: new Date() })
}

const ROOM = 12
export const isFull = (l: Lesson) => l.bookings >= ROOM
export const left = (l: Lesson) => Math.max(0, ROOM - l.bookings)
`
const SQL = `create table lessons (
  id uuid primary key default gen_random_uuid(),
  coach uuid not null references coaches (id),
  title text not null,
  starts timestamptz not null, -- in the time of the school
  price integer not null check (price >= 0)
);
create index lessons_by_coach on lessons (coach, starts);
`

const SEEN = (new URLSearchParams(location.search).get('seefiles') ?? '').split(',').filter(Boolean).map((n) => 'files/' + n)

export function panelDemo({ on, world, send, files, path }: Needs) {
  const own = new Map<string, string>(), extra = new Map<string, string[]>(), gone = new Map<string, Set<string>>(), watched = new Map<string, string>()
  const all = (t: Task) => {
    const ch = files(t), l = new Set([...SEEN, ...(t.works === 'alone' ? [] : LIST).map((x) => (on('long') ? path(x) : x)), ...ch.filter((f) => f.state !== 'removed').map((f) => f.path), ...(extra.get(t.id) ?? [])])
    for (const f of ch) if (f.state === 'removed') l.delete(f.path); else if (f.from) l.delete(f.from)
    for (const x of gone.get(t.id) ?? []) l.delete(x)
    return l
  }
  const many = Array.from({ length: on('manyfiles') ? 100_000 : 0 }, (_, i): TreeEntry => ({ name: `lesson-${String(i).padStart(6, '0')}.ts`, folder: false, link: false, ignored: false, size: 400 }))
  const quiet = (p: string) => /^(node_modules|dist|\.env)(\/|$)/.test(p)
  function entries(t: Task, folder: string): TreeEntry[] {
    if (on('manyfiles') && folder === 'generated') return many
    const at = folder ? folder + '/' : '', dirs = new Set<string>(), out: TreeEntry[] = []
    if (on('manyfiles') && !folder) dirs.add('generated')
    for (const p of all(t)) if (p.startsWith(at) && p !== at) { const rest = p.slice(at.length), i = rest.indexOf('/'); if (i > 0) dirs.add(rest.slice(0, i)); else out.push({ name: rest, folder: false, link: false, ignored: quiet(p), size: (window as { sizes?: Record<string, number> }).sizes?.[p] ?? 300 + p.length * 97 }) }
    const order = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name, 'en', { sensitivity: 'base' })
    return [...[...dirs].map((name) => ({ name, folder: true, link: false, ignored: quiet(at + name), size: null })).sort(order), ...out.sort(order)]
  }
  /// What the agent changed so far, in its place between the lines of the recording.
  function text(t: Task, p: string): string {
    const mine = own.get(`${t.id} ${p}`)
    if (mine !== undefined) return mine
    const f = files(t).find((x) => x.path === p), base = (/\.md$/i.test(p) ? README : /\.sql$/.test(p) ? SQL : /\.json$/.test(p) ? JSON.stringify({ name: 'tidepool', private: true, type: 'module', scripts: { dev: 'vite', test: 'vitest', lint: 'eslint .' } }, null, 2) + '\n' : /\.svg$/.test(p) ? '<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10" /></svg>\n' : /gitignore$/.test(p) ? 'node_modules\ndist\n.env\n' : CODE).split('\n')
    if (f) {
      const out = f.state === 'added' ? [] : base; let n = 0
      for (const l of f.diff.split('\n')) { const m = /^@@ -\d+(?:,\d+)? \+(\d+)/.exec(l); if (m) n = +m[1]; else if (n && (l[0] === '+' || l[0] === ' ')) { while (out.length < n - 1) out.push(''); out[n - 1] = l.slice(1); n++ } }
      return out.join('\n')
    }
    return base.join('\n')
  }
  const work = workDemo({ on, send, all, text, quiet,
    put: (t, p, s) => { gone.get(t.id)?.delete(p); if (!all(t).has(p)) extra.set(t.id, [...(extra.get(t.id) ?? []), p]); if (!p.endsWith('/')) own.set(`${t.id} ${p}`, s); look(); wrote(t, p) },
    drop: (t, p) => { own.delete(`${t.id} ${p}`); (gone.get(t.id) ?? gone.set(t.id, new Set()).get(t.id)!).add(p); look(); wrote(t, p) } })
  // Files that a window shows. `times`: how often each was written, so that a test can write one again at the same size.
  const shown = new Map<string, string>(), times = new Map<string, number>()
  const fileAt = (t: Task, p: string) => (all(t).has(p) ? { time: String(times.get(`${t.id} ${p}`) ?? 0), size: (window as { sizes?: Record<string, number> }).sizes?.[p] ?? 300 + p.length * 97 } : null)
  const wrote = (t: Task, p: string) => { const k = `${t.id} ${p}`; times.set(k, (times.get(k) ?? 0) + 1); if (shown.has(k)) { shown.set(k, text(t, p)); send({ is: 'file_at', task: t.id, path: p, at: fileAt(t, p) }) } }
  const look = () => { for (const [k, was] of watched) { const [id, folder] = [k.slice(0, k.indexOf(' ')), k.slice(k.indexOf(' ') + 1)], t = world.tasks.find((x) => x.id === id); if (!t) continue; const e = entries(t, folder), now = e === many ? 'many' : JSON.stringify(e); if (now !== was) { watched.set(k, now); send({ is: 'tree', task: id, folder, entries: e }) } } for (const [k, was] of shown) { const i = k.indexOf(' '), t = world.tasks.find((x) => x.id === k.slice(0, i)), p = k.slice(i + 1); if (t && text(t, p) !== was) wrote(t, p) } }

  // ---------- a pretend shell

  type Shell = { info: TermInfo; out: string; at: number; line: string; run: number; home: string; old: string[]; back: number }
  const shells = new Map<string, Shell>(), bytes = (s: string) => new TextEncoder().encode(s).length; let n = 0
  const C = { red: '\x1b[31m', green: '\x1b[32m', yellow: '\x1b[33m', blue: '\x1b[34m', dim: '\x1b[90m', bold: '\x1b[1m', off: '\x1b[0m', under: '\x1b[4m' }
  const say = (s: Shell, data: string) => {
    const at = s.at + bytes(s.out); s.out += data
    if (s.out.length > 1 << 20) { const cut = s.out.length - (1 << 20); s.at += bytes(s.out.slice(0, cut)); s.out = s.out.slice(cut) }
    send({ is: 'term_output', term: s.info.id, at, data })
  }
  const prompt = (s: Shell) => say(s, `PS ${s.home}> `)
  const lint = `\r\n> tidepool@2.3.0 lint\r\n> eslint src server payments\r\n\r\n${C.under}${'src/app/planner.ts'}${C.off}\r\n  src/app/planner.ts:18:5  ${C.red}error${C.off}    'taken' is never used          ${C.dim}no-unused-vars${C.off}\r\n  src/app/planner.ts:34:11 ${C.yellow}warning${C.off}  Unexpected await in a loop     ${C.dim}no-await-in-loop${C.off}\r\n\r\n${C.red}${C.bold}2 problems (1 error, 1 warning)${C.off}\r\n\r\n`
  const says: Record<string, (s: Shell, rest: string) => string> = {
    ls: () => `\r\n    Folder: src\r\n\r\n${['app', 'lib', 'ui'].map((x) => `${C.blue}${x}${C.off}`).join('\r\n')}\r\nmain.tsx\r\nstyle.css\r\n\r\n`,
    echo: (_, r) => r.replace(/^["']|["']$/g, '') + '\r\n',
    'pnpm lint': () => lint, 'pnpm test': () => `\r\n${C.green} ✓${C.off} src/lib/money.test.ts ${C.dim}(6 tests)${C.off} 12ms\r\n${C.green} ✓${C.off} src/app/planner.test.ts ${C.dim}(14 tests)${C.off} 48ms\r\n\r\n${C.bold} Tests${C.off}  ${C.green}20 passed${C.off} (20)\r\n\r\n`,
    'pnpm dev': () => `\r\n  ${C.green}${C.bold}VITE${C.off}${C.green} v8.0.0${C.off}  ready in 312 ms\r\n\r\n  ${C.green}➜${C.off}  Local:   http://localhost:5173/\r\n  ${C.green}➜${C.off}  Docs:    https://example.com/docs\r\n\r\n`,
    colors: () => [30, 90].map((b) => Array.from({ length: 8 }, (_, i) => `\x1b[${b + i}mcolour${i}\x1b[0m`).join(' ')).join('\r\n') + '\r\n' + Array.from({ length: 8 }, (_, i) => `\x1b[${40 + i}m  ${i}  \x1b[0m`).join('') + '\r\n' + Array.from({ length: 40 }, (_, i) => `\x1b[38;2;${i * 6};120;${255 - i * 6}m█\x1b[0m`).join('') + '\r\n',
    wide: () => '日本語 のテスト ✓ 👍 é ü\r\n' + 'x'.repeat(300) + '\r\n',
    count: (_, r) => Array.from({ length: +r || 100 }, (_, i) => `row ${i + 1}\r\n`).join(''),
  }
  async function run(s: Shell, cmd: string) {
    const me = ++s.run, c = cmd.trim(); if (c) s.old.push(c); s.back = s.old.length
    if (c === 'cls' || c === 'clear') { say(s, '\x1b[H\x1b[2J\x1b[3J'); return prompt(s) }
    if (/^exit\b/.test(c)) { s.info = { ...s.info, alive: false, code: +(c.slice(5) || 0) }; return send({ is: 'term', term: s.info }) }
    if (c === 'flood') { for (let i = 0; i < 60 && s.run === me; i++) { say(s, Array.from({ length: 600 }, (_, k) => `\x1b[3${k % 8}mline ${i * 600 + k}\x1b[0m of a program that has a lot to say\r\n`).join('')); await new Promise((r) => setTimeout(r, 4)) } return prompt(s) }
    if (c === 'sleep') { await new Promise((r) => setTimeout(r, 60_000)); if (s.run === me) prompt(s); return }
    const k = Object.keys(says).find((x) => c === x || c.startsWith(x + ' '))
    if (c) { await new Promise((r) => setTimeout(r, 30)); if (s.run !== me) return; say(s, k ? says[k](s, c.slice(k.length + 1)) : `${C.red}${c.split(' ')[0]}: This isn’t the name of a command. Check how it’s spelled and try again.${C.off}\r\n`) }
    if (k === 'pnpm dev') return
    prompt(s)
  }
  function type(s: Shell, data: string) {
    const d = data.replace(/\x1b\[20[01]~/g, '')
    if (d === '\x1b[A' || d === '\x1b[B') { s.back = Math.max(0, Math.min(s.old.length, s.back + (d === '\x1b[A' ? -1 : 1))); const w = s.old[s.back] ?? ''; say(s, '\b \b'.repeat(s.line.length) + w); s.line = w; return }
    if (d.startsWith('\x1b')) return
    for (const ch of d) {
      if (ch === '\r') { const l = s.line; s.line = ''; say(s, '\r\n'); void run(s, l) } else if (ch === '\x7f') { if (s.line) { s.line = s.line.slice(0, -1); say(s, '\b \b') } }
      else if (ch === '\x03') { s.run++; s.line = ''; say(s, '^C\r\n'); prompt(s) } else if (ch === '\x0c') { say(s, `\x1b[H\x1b[2JPS ${s.home}> ${s.line}`) }
      else if (ch >= ' ') { s.line += ch; say(s, ch) }
    }
  }

  /// The chat in the agent's own terminal: a drawing of one, which says back what you type. `busy` keeps drawing, `/exit` leaves.
  const drawAgent = (s: Shell, t: Task) => {
    const who = s.info.shell, w = Math.min(s.info.cols - 2, 74), row = (x: string, plain = x) => `${C.dim}│${C.off} ${x}${' '.repeat(Math.max(0, w - 4 - plain.length))} ${C.dim}│${C.off}\r\n`
    say(s, `\r\n${C.dim}╭${'─'.repeat(w - 2)}╮${C.off}\r\n${row(`${C.bold}${who}${C.off}`, who)}${row(t.works === 'copy' ? 'In this task’s own copy' : 'In your folder')}${C.dim}╰${'─'.repeat(w - 2)}╯${C.off}\r\n\r\n${C.dim}The chat so far${C.off}\r\n\r\n${C.bold}>${C.off} ${t.title}\r\n\r\n${C.green}●${C.off} The change is in place and the tests pass.\r\n\r\n${C.dim}${'─'.repeat(w)}${C.off}\r\n${C.bold}>${C.off} `)
  }
  const typeAgent = (s: Shell, data: string) => { for (const ch of data.replace(/\x1b\[(20[01]~|[IO])/g, '')) {
    if (ch === '\x7f') { if (s.line) { s.line = s.line.slice(0, -1); say(s, '\b \b') } continue }
    if (ch !== '\r') { if (ch >= ' ') { s.line += ch; say(s, ch) } continue }
    const l = s.line.trim(), me = ++s.run; s.line = ''
    if (l === '/exit') { shells.delete(s.info.id); world.terms = world.terms.filter((x) => x.id !== s.info.id); return send({ is: 'term_gone', id: s.info.id }) }
    if (l === '/clear' || l === '/resume') { s.info = { ...s.info, same: l === '/resume' }; send({ is: 'term', term: s.info }) }
    if (l.startsWith('break')) { s.info = { ...s.info, alive: false, code: 3 }; return send({ is: 'term', term: s.info }) }
    if (l === 'busy') { let k = 0; const tick = () => { if (s.run !== me || !shells.has(s.info.id)) return; say(s, `\r${C.yellow}✻${C.off} Working… ${C.dim}(${(++k / 5).toFixed(0)}s)${C.off}`); setTimeout(tick, 200) }; say(s, '\r\n\r\n'); tick(); return }
    say(s, `\r\n\r\n${C.green}●${C.off} You said: ${l}\r\n\r\n${C.bold}>${C.off} `)
  } }

  const done: Reply = { is: 'done' }, shell = (id: string) => { const s = shells.get(id); if (!s) throw bad('This terminal is gone.'); return s }
  return {
    look, work,
    /// The agent or a command makes or deletes a file that Git doesn't count yet.
    touch: (title: string, p: string, away = false) => { const t = world.tasks.find((x) => x.title.startsWith(title))!; if (away) (gone.get(t.id) ?? gone.set(t.id, new Set()).get(t.id)!).add(p); else extra.set(t.id, [...(extra.get(t.id) ?? []), p]); look(); wrote(t, p) },
    say: (data: string) => { for (const s of shells.values()) say(s, data) },
    answer(r: Request, t?: Task): Reply | Promise<Reply> | null {
      const did = work.answer(r, t)
      if (did) return did
      switch (r.cmd) {
        case 'task.tree': {
          const { folder } = r.args, e = entries(t!, folder)
          if (folder && !e.length && !all(t!).has(folder + '/')) throw bad('This folder isn’t there anymore.', folder)
          watched.set(`${t!.id} ${folder}`, e === many ? 'many' : JSON.stringify(e)); return { is: 'tree', folder, entries: e }
        }
        case 'task.tree.close': for (const k of [...watched.keys()]) { const at = `${t!.id} ${r.args.folder}`; if (k === at || k.startsWith(r.args.folder ? at + '/' : at)) watched.delete(k) } return done
        case 'task.file.watch': shown.set(`${t!.id} ${r.args.path}`, text(t!, r.args.path)); return { is: 'file_at', at: fileAt(t!, r.args.path) }
        case 'task.file.close': shown.delete(`${t!.id} ${r.args.path}`); return done
        case 'task.read': {
          const p = r.args.path
          if (/(^|\/)\.env/.test(p)) throw bad('This file holds secrets, so Savrion doesn’t show it.', p)
          if (/\.(png|jpe?g|gif|zip|exe)$/.test(p)) throw bad('This isn’t a text file.', p)
          if (!all(t!).has(p) && !p.startsWith('generated/') && !/\.(ts|tsx|md|sql)$/.test(p)) throw bad('This file isn’t there anymore', p)
          if (gone.get(t!.id)?.has(p)) throw bad('This file isn’t there anymore.', p)
          return { is: 'text', text: text(t!, p) }
        }
        case 'task.document': return fetch('/see/document/' + r.args.path).then(async (a) => { if (!a.ok) throw bad(await a.text()); return { is: 'text', text: await a.text() } })
        case 'term.open': {
          if (on('noshell')) throw bad('Savrion can’t open a terminal.', 'CreateProcess failed: 2')
          const info: TermInfo = { id: `sh${++n}`, task: t!.id, shell: r.args.runs ? 'Command Prompt' : 'PowerShell', cols: r.args.cols, rows: r.args.rows, alive: true, code: null, began: new Date().toISOString() }
          const s: Shell = { info, out: '', at: 0, line: '', run: 0, home: `C:\\Savrion\\copies\\${t!.id}`, old: [], back: 0 }; shells.set(info.id, s); world.terms = [...world.terms, info]
          send({ is: 'term', term: info }); setTimeout(() => prompt(s), 20); return { is: 'term', term: info }
        }
        case 'task.terminal': {
          if (on('nointerm')) throw bad('Savrion can’t read Claude Code’s own copy of this chat, so what you say in the terminal couldn’t come back here. Go on here.')
          const info: TermInfo = { id: `sh${++n}`, task: t!.id, shell: t!.agent === 'codex' ? 'Codex' : 'Claude Code', cols: r.args.cols, rows: r.args.rows, alive: true, code: null, began: new Date().toISOString(), agent: true, ...(t!.agent === 'codex' ? {} : { same: true }) }
          const s: Shell = { info, out: '', at: 0, line: '', run: 0, home: '', old: [], back: 0 }; shells.set(info.id, s); world.terms = [...world.terms, info]
          send({ is: 'term', term: info }); setTimeout(() => drawAgent(s, t!), 60); return { is: 'term', term: info }
        }
        case 'term.attach': { const s = shell(r.args.term); return { is: 'term_text', at: s.at, data: s.out } }
        case 'term.input': { const s = shell(r.args.term); if (!s.info.alive) throw bad('This terminal has ended.'); (s.info.agent ? typeAgent : type)(s, r.args.data); return done }
        case 'term.ack': return done
        case 'term.resize': { const s = shell(r.args.term); s.info = { ...s.info, cols: r.args.cols, rows: r.args.rows }; send({ is: 'term', term: s.info }); return done }
        case 'term.close': shells.delete(shell(r.args.term).info.id); world.terms = world.terms.filter((x) => x.id !== r.args.term); send({ is: 'term_gone', id: r.args.term }); return done
      }
      return null
    },
  }
}
