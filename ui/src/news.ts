import type { IconName } from './kit/icons'
import type { Sign } from './kit/kit'
import { agentName, sAny, shell, world } from './store'
import { markOf, short } from './tasks'
import type { Id, Task } from './types'
import { cols, go, openTask, say, sView, told, unsayAs, view } from './ui'

/// While Savrion is in front the system shows no notification (`in_window` in shell.rs). This says it in the window instead,
/// when you can't see it there: another chat is open, or Settings, which has no sidebar.

/// `task`: `auto:` and an id for an automation. `first`: false for what was told before, so it makes no sound.
export type News = { task: Id; title: string; kind: 'asked' | 'done' | 'failed' | 'automation'; first: boolean }

const taskOf = (n: News) => world.tasks.get(n.task)
const isOpen = (n: News) => { const v = view(); return cols().includes(n.task) || ('task' in v && v.task === n.task && (v.at === 'chat' || n.kind === 'done')) || (v.at === 'auto' && n.task === 'auto:' + v.id) }
/// Really in view: not scrolled away, folded, or under something else.
const inView = (selector: string) => [...document.querySelectorAll(selector)].some((e) => { const r = e.getBoundingClientRect(), at = r.width ? document.elementFromPoint(r.x + r.width / 2, r.y + r.height / 2) : null; return !!at && e.contains(at) })
/// A question and a failure only count as seen in the overview, which shows what they say. Something finished also in the
/// sidebar: nothing waits for you then, and its row says it.
const onScreen = (n: News) => { const id = `"${CSS.escape(n.task)}"`; return isOpen(n) || inView(`[data-row=${id}]${n.kind === 'done' ? `, .side [data-key=${id}]` : ''}`) }
/// Not answered or started again in the meantime.
function holds(n: News) {
  if (n.kind === 'automation') return true
  const t = taskOf(n)
  return !!t && !t.deleted && (n.kind === 'asked' ? t.state === 'question' : n.kind === 'failed' ? t.state === 'failed' : ['ready', 'answered', 'done'].includes(t.state))
}

const came = new Map<Id, News>()
let shown: News[] = [], soon = 0
/// What comes together is said together.
export function hearNews(n: News) { came.delete(n.task); came.set(n.task, n); soon ||= window.setTimeout(tell, 500) }
const there = () => told.some((t) => t.as === 'news')
function tell() {
  soon = 0
  const fresh = [...came.values()].filter((n) => holds(n) && !onScreen(n)); came.clear()
  if (!fresh.length) return
  shown = [...(there() ? shown : []).filter((x) => holds(x) && !fresh.some((n) => n.task === x.task)), ...fresh]
  put()
  const kinds = fresh.filter((n) => n.first).map((n) => n.kind)
  if (kinds.length) shell()?.newsSound?.(kinds)
}
/// What you opened or answered goes from the message by itself.
const again = () => {
  if (!shown.length) return
  const left = there() ? shown.filter((n) => holds(n) && !isOpen(n)) : []
  if (left.length === shown.length) return
  shown = left; if (left.length) put(); else unsayAs('news')
}
sAny.sub(again); sView.sub(again)

function put() {
  const open = (f: () => void, icon: IconName = 'arrow-right') => ({ t: 'Open', icon, do: f })
  if (shown.length === 1) {
    const [n] = shown, t = taskOf(n), name = `“${short(t?.title ?? n.title)}”`, [text, mark] = wordsOf(n, t, name)
    // What happens in a task is read out already (`Speak` in frame.tsx).
    return say(text, { as: 'news', mark, mute: !!t, act: open(() => { const v = view(); if (!t) go({ at: 'auto', id: n.task.slice(5) }); else if ('task' in v && v.task === t.id) go({ at: 'chat', task: t.id }); else openTask(t) }) })
  }
  const need = shown.filter((n) => n.kind !== 'done').length, done = shown.length - need
  say(need ? `${need} ${need === 1 ? 'needs' : 'need'} you${done ? `, ${done} finished` : ''}` : `${done} chats finished`, { as: 'news', mark: need ? 'ask' : 'ready', act: open(() => go({ at: 'overview' })) })
}
function wordsOf(n: News, t: Task | undefined, name: string): [string, Sign] {
  if (!t) return [`The automation ${name} needs you`, 'warn']
  const who = agentName(t.agent)
  return [n.kind === 'asked' ? `${who} asks you something in ${name}` : n.kind === 'failed' ? `${name} failed` : t.state === 'ready' ? `${name} is ready` : t.state === 'done' ? `${who} finished ${name}` : `${who} answered in ${name}`, markOf(t)]
}
