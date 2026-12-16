import type { AgentKind, Body, Event, OldProject, Problem, Project, Reply, Request, SaidLine, Task, World } from './types'

/// Chats of other programs, the search in what was said, and Later, for the demo and the tests. ?old: 14 projects of Claude Code and Codex are
/// on this computer, also with ?empty. ?oldnone: none. ?oldslow: looking takes long. ?oldbad: it can't be read.
/// ?later (with ?full): some tasks are pinned, put away and archived. ?many chats say a lot.
type Made = { world: World; on: (k: string) => boolean; events: Map<string, Event[]>; task: (p: Project | null, title: string, agent?: AgentKind, o?: Partial<Task>) => Task; project: (name: string, folder: string) => Project; ev: (t: Task, b: Body) => void; set: (t: Task, c: Partial<Task>) => void; left: (n: number) => void; wait: (ms: number) => Promise<void> }
const day = 864e5, ago = (d: number) => new Date(Date.now() - d * day).toISOString()
const all: [string, number, number, number, boolean?][] = [['tidepool', 212, 72, 0.1], ['coach-app', 97, 0, 1.2], ['docs-site', 41, 20, 3], ['lane-timer', 38, 0, 15], ['parent-app', 12, 22, 24], ['waitlist-api', 29, 0, 50], ['old-shop', 9, 0, 270, true], ['week-planner', 8, 4, 40], ['invoice-mailer', 11, 0, 61], ['photo-sorter', 0, 18, 70], ['swim-results', 16, 0, 75], ['notes', 21, 0, 90], ['weather-widget', 4, 1, 120], ['tiny-tools', 7, 0, 200]]
const said: [string, string][] = [['Since winter time started, every lesson shows an hour too late.', 'Dates are saved without a time zone, so winter time moves them by an hour. I saved the time zone of the school with every lesson.'], ['The reminder goes out too early. It should be the evening before.', 'It now goes out at 18:00 the evening before, also in winter time.'], ['Why does the build take so long?', 'Most of the time goes to two old plugins. Without them it takes 9 seconds.'], ['Make the export open in Excel without strange signs.', 'The file now starts with the mark that Excel looks for, so é and ü stay what they are.']]
const no = (text: string) => { throw { kind: 'other', text, detail: null } satisfies Problem }

export function chatsDemo(d: Made) {
  const here = new Map<string, number>(); let copying = 0
  const found = (): OldProject[] => d.on('oldnone') || (d.on('empty') && !d.on('old')) ? [] : all.map(([name, claude, codex, last, gone]) => ({ key: name, name: d.on('long') ? `${name} of a customer with a very long name that never ends and then some more` : name, folder: name === 'notes' ? null : `C:\\Projects\\${name}`, gone: !!gone, claude, codex, here: here.get(name) ?? 0, last: ago(last) }))
  const put = (t: Task, p: Partial<Task['put']>) => d.set(t, { put: { ...t.put, ...p } })
  return {
    fill() {
      if (!d.on('later')) return
      const p = d.world.projects[0], [a, b, c] = d.world.tasks.filter((t) => t.state !== 'question' && t.state !== 'failed')
      if (a) a.put = { pinned: true }
      const at = (title: string, where: Project | null, agent: AgentKind, o: Partial<Task>) => { const t = d.task(where, title, agent, { state: 'answered', works: 'folder', since: ago(2), created: ago(3), ...o }); d.ev(t, { type: 'message.user', data: { id: t.id + 'm', text: title, files: [] } }); d.ev(t, { type: 'message.agent', data: { id: t.id + 'a', text: 'Done. Look at it when you have time.' } }) }
      const tomorrow = new Date(Date.now() + day); tomorrow.setHours(9, 0, 0, 0)
      at('Import school holidays', p, 'claude', { put: { pinned: false, later: { at: ago(0.2), until: tomorrow.toISOString(), limit: null, ci: false } } })
      at('Screenshots for the guide', p, 'claude', { put: { pinned: false, later: { at: ago(1), until: new Date(tomorrow.getTime() + 8 * day).toISOString(), limit: null, ci: false } } })
      at('Clearer error texts', p, 'codex', { put: { pinned: false, later: { at: ago(0.1), until: new Date(Date.now() + 5.4e6).toISOString(), limit: '5 hours', ci: false } } })
      at('Week view without internet', p, 'codex', { put: { pinned: false, later: { at: ago(0.1), until: null, limit: null, ci: true } } })
      at('Waitlist emails', null, 'claude', { works: 'alone', put: { pinned: false, later: { at: ago(4), until: null, limit: null, ci: false } } })
      at('Try a faster test runner', p, 'claude', { put: { pinned: false, archived: ago(5) } })
      at('Old calendar widget', p, 'claude', { put: { pinned: false, archived: ago(12) } })
      void [b, c]
    },
    async answer(r: Request, t: Task | undefined): Promise<Reply | null> {
      switch (r.cmd) {
        case 'old.look': {
          if (d.on('oldslow')) await d.wait(2500)
          if (d.on('oldbad')) no('Savrion can’t open the folder of Claude Code. Another program may have it locked.')
          const projects = found()
          return { is: 'old', old: { projects, programs: projects.length ? ['claude', 'codex'] : [], skipped: projects.length ? { empty: 12, helpers: 340, doubles: 3, broken: 1 } : { empty: 0, helpers: 0, doubles: 0, broken: 0 }, left: copying } }
        }
        case 'old.bring': {
          if (d.on('oldslow')) await d.wait(1200)
          let chats = 0, projects = 0
          for (const o of found().filter((x) => r.args.keys.includes(x.key))) {
            const n = o.claude + o.codex, was = here.get(o.key) ?? 0
            if (was === n) continue
            const have = d.world.projects.find((p) => p.folder === o.folder), p = o.gone || !o.folder ? null : have ?? (projects++, d.project(o.name, o.folder))
            if (p && !have) p.used = o.last
            for (let i = was; i < n; i++) {
              const agent = i < o.claude ? 'claude' : 'codex', [ask, says] = said[i % said.length], at = new Date(Date.parse(o.last) - i * 0.4 * day).toISOString()
              const t = d.task(p, i < said.length ? ask : `${ask.replace(/[.?]$/, '')} (${i + 1})`, agent as AgentKind, { state: 'answered', works: p ? 'folder' : 'alone', since: at, created: at, setting: r.args.setting, put: { pinned: false, from: { agent: agent as AgentKind, folder: o.folder ?? '', gone: o.gone, on: false } } })
              d.events.set(t.chat, [{ type: 'message.user', data: { id: t.id + 'm', text: ask, files: [] } }, { type: 'message.agent', data: { id: t.id + 'a', text: says } }].map((b, k) => ({ ...b, seq: k + 1, at, task: t.id, chat: t.chat, helper: null })) as Event[]); t.seq = 2
            }
            here.set(o.key, n); chats += n - was
          }
          copying = chats
          void (async () => { while (copying > 0) { await d.wait(120); copying = Math.max(0, copying - 60); d.left(copying) } })()
          return { is: 'brought', chats, projects }
        }
        case 'said.find': {
          const plain = (s: string) => s.toLowerCase().normalize('NFD').replace(/\p{M}/gu, ''), words = plain(r.args.text).match(/[\p{L}\p{N}]+/gu) ?? [], out: SaidLine[] = []
          for (const x of d.world.tasks) if (!x.deleted) for (const e of d.events.get(x.chat) ?? []) {
            const text = e.helper ? '' : e.type === 'message.user' || e.type === 'message.agent' ? e.data.text : '', low = plain(text).match(/[\p{L}\p{N}]+/gu) ?? []
            if (!words.length || !words.every((w) => low.some((l) => l.startsWith(w)))) continue
            const one = text.split(/(?<=[.!?])\s+|\n+/).find((s) => plain(s).includes(words[0] ?? '')) ?? text
            out.push({ task: x.id, chat: x.chat, seq: e.seq, at: e.at, mine: e.type === 'message.user', text: one.replace(/[*`#]/g, '').trim() })
          }
          return { is: 'said', said: out.sort((a, b) => b.at.localeCompare(a.at)).slice(0, r.args.limit), fresh: copying === 0 }
        }
        case 'task.pin': put(t!, { pinned: r.args.pinned }); return { is: 'task', task: t! }
        case 'task.archive': d.set(t!, { put: { ...t!.put, archived: r.args.archived ? new Date().toISOString() : null, ...(r.args.archived && { later: null }) }, ...(r.args.archived && ['working', 'starting', 'question'].includes(t!.state) && { state: 'stopped', question: null }) }); return { is: 'task', task: t! }
        case 'task.later': {
          const l = r.args.later
          if (l?.until && Date.parse(l.until) <= Date.now()) no('That moment has already passed.')
          const until = l?.until ?? (l?.limit ? d.world.agents.find((a) => a.kind === t!.agent)?.limits.find((x) => x.name === l.limit)?.resets ?? null : null)
          put(t!, { later: l ? { at: new Date().toISOString(), until, limit: l.limit ?? null, ci: !!l.ci } : null, archived: null }); return { is: 'task', task: t! }
        }
        case 'task.send': if (t?.put.from && !t.put.from.on) put(t, { from: { ...t.put.from, on: true } }); if (t?.put.archived) put(t, { archived: null }); return null
      }
      return null
    },
  }
}
