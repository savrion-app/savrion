import type { BackLook, Body, Event, FileChange, Problem, Reply, Request, Task } from './types'

/// The pretend engine for going back in a chat, a new chat from a message, the summary for another agent, and going on after a
/// limit. ?backodd: files that can be yours, one that can't go back, and an agent that can't forget.

type File = FileChange & { diff: string }
type Kit = {
  on: (k: string) => boolean; events: Map<string, Event[]>; files: Map<string, File[]>; tasks: () => Task[]; wait: (ms: number) => Promise<void>; id: (p: string) => string
  ev: (t: Task, b: Body) => void; set: (t: Task, c: Partial<Task>) => void; put: (t: Task, f: File[]) => void; add: (t: Task) => void; stop: (t: Task) => void
}
export function backDemo(k: Kit) {
  const kept = new Map<string, File[]>(), no = (text: string): never => { throw { kind: 'other', text, detail: null } satisfies Problem }
  const at = (t: Task, message: string) => { const l = k.events.get(t.chat)!, i = l.findIndex((e) => e.type === 'message.user' && e.data.id === message); return i < 0 ? no('This message isn’t in this chat anymore.') : { l, i } }
  const said = (l: Event[]) => l.filter((e) => e.type === 'message.user').length
  const works = (t: Task) => ['working', 'starting', 'question'].includes(t.state)
  const look = (t: Task, message: string): BackLook => {
    const { l, i } = at(t, message), all = (k.files.get(t.id) ?? []).map((f) => f.path), merged = l.slice(i).some((e) => e.type === 'merge.done'), n = l.slice(i).filter((e) => e.type === 'step.started' && e.data.step.kind === 'command').length
    return {
      messages: said(l.slice(i)), busy: works(t), agent: t.agent, forgets: k.on('backodd') ? 'told' : i < 2 ? 'fresh' : 'cut',
      undo: merged ? null : k.on('backodd') ? { back: all.slice(0, 2), part: all.slice(2, 3), left: [{ path: 'data/orders.db', why: 'Another program has it open. Close that, and try again.' }], maybe: all.slice(1, 2) } : { back: all, part: [], left: [], maybe: [] },
      stay: merged ? 'This work was merged after this message, so the files stay as they are now.' : null,
      notes: n ? [n === 1 ? '1 command ran after this message. What it did outside the files stays.' : `${n} commands ran after this message. What they did outside the files stays.`] : [],
    }
  }
  const copyOf = (l: Event[], chat: string, task: string): Event[] => l.map((e) => ({ ...e, chat, task }))
  return { async answer(r: Request, t?: Task): Promise<Reply | null> {
    if (!t) return null
    switch (r.cmd) {
      case 'task.back.look': await k.wait(120); return { is: 'back', look: look(t, r.args.message) }
      case 'task.back': {
        const x = look(t, r.args.message), { l, i } = at(t, r.args.message), from = t.chat, chat = k.id('c'), was = k.files.get(t.id) ?? []
        if (works(t)) { k.stop(t); await k.wait(200) }
        let cut = i; while (cut && ['snapshot', 'chat.point'].includes(l[cut - 1].type)) cut--
        k.events.set(chat, copyOf(l.slice(0, cut), chat, t.id)); kept.set(from, was)
        const back = r.args.files && x.undo ? [...x.undo.back, ...x.undo.part].filter((p) => !r.args.leave?.includes(p)) : []
        k.set(t, { chat, seq: cut, state: 'answered', queue: [], question: null, problem: null, now: null, kept: [...(t.kept ?? []), { id: from, at: new Date().toISOString(), text: (l[i] as Event & { type: 'message.user' }).data.text, messages: x.messages, files: back.length }] })
        if (back.length) k.put(t, was.filter((f) => !back.includes(f.path)))
        k.ev(t, { type: 'chat.back', data: { kept: from, messages: x.messages, undo: r.args.files ? { back, part: [], left: x.undo?.left ?? [], maybe: [] } : null, forgets: x.forgets, brought: false, problem: null } })
        return { is: 'task', task: structuredClone(t) }
      }
      case 'task.back.undo': {
        const p = (t.kept ?? []).find((x) => x.id === r.args.kept) ?? no('This part is back already.'), l = k.events.get(t.chat)!, b = l.findLastIndex((e) => e.type === 'chat.back'), fresh = l.slice(b + 1).some((e) => e.type === 'message.user'), old = t.chat
        const rest = (t.kept ?? []).filter((x) => x !== p), mine = k.files.get(t.id) ?? []; if (fresh) { kept.set(old, mine); rest.push({ id: old, at: new Date().toISOString(), text: (l.slice(b + 1).find((e) => e.type === 'message.user') as Event & { type: 'message.user' }).data.text, messages: said(l.slice(b + 1)), files: 0 }) }
        k.set(t, { chat: p.id, seq: k.events.get(p.id)!.at(-1)!.seq, kept: rest, state: 'ready' }); k.put(t, kept.get(p.id) ?? mine)
        k.ev(t, { type: 'chat.back', data: { kept: fresh ? old : null, messages: p.messages, undo: p.files ? { back: (kept.get(p.id) ?? []).map((f) => f.path), part: [], left: [], maybe: [] } : null, forgets: 'cut', brought: true, problem: null } })
        return { is: 'task', task: structuredClone(t) }
      }
      case 'task.branch': {
        const l = k.events.get(t.chat)!, upto = r.args.upto, i = upto ? l.findIndex((e) => (e.type === 'message.user' || e.type === 'message.agent') && e.data.id === upto) : l.length - 1
        if (i < 0) no('This message isn’t in this chat anymore.')
        const chat = k.id('c'), n: Task = { ...structuredClone(t), id: k.id('t'), chat, title: `${t.title} (2)`, kept: [], state: 'answered', question: null, problem: null, queue: [], created: new Date().toISOString(), since: new Date().toISOString(), now: null, merge: null, github: null }
        let cut = l[i].type === 'message.user' ? i : i + 1; if (l[cut]?.type === 'turn.done') cut++
        k.events.set(chat, copyOf(l.slice(0, cut), chat, n.id)); n.seq = cut; k.add(n); k.files.set(n.id, structuredClone(k.files.get(t.id) ?? []))
        k.ev(n, { type: 'chat.branched', data: { task: t.id, title: t.title } }); k.set(n, {})
        return { is: 'task', task: structuredClone(n) }
      }
      case 'task.handover': { await k.wait(150); const l = k.events.get(t.chat)!.filter((e) => e.type === 'message.user'), f = k.files.get(t.id) ?? []; return { is: 'text', text: `Savrion moved this task to you. Another agent worked on it until now.\n\nWhat the user asked, in their own words:\n\n${l.map((e, i) => `${i + 1}. ${(e as Event & { type: 'message.user' }).data.text}`).join('\n')}\n\nFiles that were changed:\n\n${f.map((x) => `- ${x.path}`).join('\n')}\n` } }
      case 'task.goes_on': {
        const full = t.state === 'failed' && t.problem?.kind === 'plan_limit', two = new Date(Date.now() + 2 * 3.6e6).toISOString()
        k.set(t, { goes_on: r.args.on ? { at: full ? two : null } : null }); return { is: 'task', task: structuredClone(t) }
      }
    }
    return null
  } }
}
