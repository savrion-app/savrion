import { arrived, place, remove } from './beside'
import { editingQueue } from './chat-parts'
import { saveBeforeMove, takeBackDraft } from './composer'
import { editing, lastWords } from './editkept'
import { Menu } from './kit/kit'
import type { WinSaid } from './link'
import { search, toggle } from './nav'
import { hearNews } from './news'
import { comeBack, noteShut, shutList } from './putaway'
import { agentPrefs, elsewhere, isEarly, keep, mine, sAny, seen, shell, shelved, sTask, sWorld, useSignal, wins, world } from './store'
import { bringBack, short } from './tasks'
import { keyOf, reread } from './theme'
import type { Id, Task } from './types'
import { act, cols, fits, go, medium, nextTask, openTask, say, sUi, sView, togglePanel, ui, vacate, view, type View } from './ui'

/// Windows with one chat: what the desktop window says about them, and what you can do with them. The same file works in the main
/// window and in those windows, where `mine` is the chat. The desktop side is chats.rs.

const readyToMove = (id: Id) => {
  if (!editing.saved(id)) { say('Couldn’t save the draft in this chat', { bad: true }); return false }
  if (!editingQueue(id)) return true
  say('Finish editing the queued message before moving or closing this chat')
  return false
}
const boxOf = (id: Id) => {
  const out: Record<string, string> = {}, k = 'draft:' + id
  for (let i = 0; i < localStorage.length; i++) { const n = localStorage.key(i)!; if (n === k || n.startsWith(k + ':')) out[n] = localStorage.getItem(n)! }
  return out
}
/// The text of files too: the main window reads it as soon as this one is gone. The desktop window doesn't wait for ever.
const filesKept = async () => { const f = lastWords.write?.(true); return !f || Promise.race([f, new Promise<boolean>((y) => setTimeout(y, 2000, false))]) }
// The native close button can be pressed while a paste or a page capture is still saving.
async function handOver(attempt: number) {
  const send = shell()?.windows
  if (!send || !mine) return
  try {
    const [, saved, files] = await Promise.all([act.save?.(), saveBeforeMove(mine), filesKept()])
    if (saved && files) {
      if (!readyToMove(mine)) return await send({ do: 'blocked', attempt })
      await send({ do: 'done', attempt, draft: boxOf(mine) })
      return
    }
  } catch { /* Leave the draft with this window. */ }
  await send({ do: 'blocked', attempt }).catch(() => {})
  say('Couldn’t save your draft. Keep this window open and try again.', { bad: true })
}
export function hear(h: WinSaid) {
  if (h.is === 'list') {
    wins.all = h.all; if (!mine) keep.set('windows', h.all.length ? h.all : null)
    const v = view(); if (!mine && 'task' in v && elsewhere(v.task)) vacate()
    wins.s.fire(); sWorld.fire(); sUi.fire()
  } else if (h.is === 'close') {
    void handOver(h.attempt)
  } else if (h.is === 'news') hearNews(h.news)
  else if (h.is === 'left') {
    // Shared storage can arrive later. If copying fails use the handover in memory.
    try {
      if (h.draft) {
        const previous = boxOf(h.task)
        for (const [k, v] of Object.entries(h.draft)) if (previous[k] !== v) localStorage.setItem(k, v)
        for (const k of Object.keys(previous)) if (!(k in h.draft)) localStorage.removeItem(k)
      }
      takeBackDraft(h.task)
    } catch {
      const kept = takeBackDraft(h.task, h.draft ?? undefined)
      say(kept ? 'Your draft is in this window. Keep it open until you can save.' : 'Couldn’t read this draft. Check the message before sending.', { bad: true })
    }
    editing.back(h.task, h.draft)
    try { for (const k of ['panel', 'panelW']) localStorage.removeItem(`${k}:${h.task}`) } catch { /* Optional layout preferences. */ }
    const t = world.tasks.get(h.task)
    if (t?.deleted) say(`“${short(t.title)}” is deleted`, { undo: () => void bringBack([t]) })
    else if (h.then === 'beside') arrived(h.task)
    else if (h.then === 'nothing') noteShut([{ id: h.task, how: 'window' }])
    else if (h.then === 'open') { go({ at: 'chat', task: h.task }); setTimeout(() => act.focus?.()) }
  } else {
    const { go: g } = h, t = g.task ? world.tasks.get(g.task) : undefined
    if (g.view) go(g.view); else if (g.search) { if (!search.open) toggle(true) } else if (t && !t.deleted) openTask(t); else if (g.auto) go({ at: 'auto', id: g.auto }); else if (g.new) { go({ at: 'new' }); setTimeout(() => act.focus?.()) }
  }
}

/// `mouse`: it was dragged out, so the window comes where the pointer is.
export async function popOut(id: Id, mouse = false) {
  // A first message that waits for its agent is only in this window. It can go once it is a real chat.
  if (isEarly(id)) return
  const w = shell()?.windows, t = world.tasks.get(id); if (!w || !t) return
  if (elsewhere(id)) return void w({ do: 'open', task: id })
  // First this window lets go of it, with everything that stands in its box. So the chat is never open twice.
  if (!(await saveBeforeMove(id)) || elsewhere(id) || !readyToMove(id)) return
  wins.all = [...wins.all, { task: id, top: false, narrow: false }]
  const v = view(), was = v
  if (cols().includes(id)) remove(id, true)
  const now = view(); if ('task' in now && now.task === id) vacate()
  wins.s.fire(); sUi.fire()
  await new Promise((r) => setTimeout(r))
  await w({ do: 'open', task: id, mouse }).catch(() => { wins.all = wins.all.filter((x) => x.task !== id); wins.s.fire(); go(was); say('This window couldn’t open', { bad: true }) })
}
// Wait before the desktop starts its short close timeout.
const back = async (then: 'open' | 'beside' | 'nothing') => {
  if (mine && await saveBeforeMove(mine) && readyToMove(mine)) void shell()?.windows?.({ do: 'leave', then })
}
/// Ctrl Shift N: out of the main window, and from its own window back into it.
export const ownKey = (t: Task | undefined) => { if (mine) back('open'); else if (t) void popOut(t.id) }
/// Ctrl W: the side panel, then this side, then this window. The main window never closes with it.
export function closeKey() {
  if (document.querySelector('.panel') && (medium() ? ui.over === 'panel' : ui.panel)) return togglePanel()
  const v = view(); if (mine) void back('nothing'); else if (cols().length && 'task' in v) remove(v.task)
}

/// Ctrl Shift T: the chat you closed or put away last comes back where it was. Again: the one before that.
export async function reopenKey() {
  const all = shutList(), v = view()
  for (let x = all.pop(); x; x = all.pop()) {
    const t = world.tasks.get(x.id), here = 'task' in v && (v.task === x.id || cols().includes(x.id))
    // Deleted, already back, or open again: then it's about the one before it.
    if (!t || t.deleted || (x.how === 'away' ? !shelved(t) : here || wins.all.some((w) => w.task === x.id))) continue
    keep.set('shut', all.length ? all : null)
    if (shelved(t) && !(await comeBack([t]))) return noteShut([x])
    if (x.how === 'window' && !mine && shell()?.windows) return popOut(t.id)
    if (x.how === 'beside' && !mine && v.at === 'chat' && fits() > 1) place(t.id, x.at); else openTask(t)
    return
  }
  keep.set('shut', null); say('No closed chat to open again')
}

/// The three dots of a window with one chat.
export function OwnMenu({ close, more }: { close: () => void; more: () => void }) {
  useSignal(wins.s)
  const me = wins.all.find((w) => w.task === mine), w = shell()?.windows
  return <Menu className="end" style={{ minWidth: 'min(300rem, calc(100vw - 16px))' }} label="This window" close={close} items={[
    { t: 'Back to the main window', icon: 'undo-2', r: keyOf('own'), do: () => back('open') }, { t: 'Put beside the main chat', icon: 'panel-right', do: () => back('beside') }, null,
    { t: 'Stay on top', icon: me?.top ? 'check' : 'pin', on: !!me?.top, do: () => void w?.({ do: 'top', on: !me?.top }) }, { t: me?.narrow ? 'Make wide' : 'Make narrow', icon: 'panel-left', do: () => void w?.({ do: 'narrow', on: !me?.narrow }) }, null,
    { t: 'Next that needs you', icon: 'arrow-down', r: keyOf('next'), do: nextTask },
    { t: 'This task…', icon: 'ellipsis', do: more }, null, { t: 'Close window', icon: 'x', r: 'Ctrl W', do: () => void back('nothing') }]} />
}

// ---------- what all windows have together

// Every window keeps its choices in the same place, and hears here when another one changed something.
addEventListener('storage', (e) => {
  if (e.key === 'settings') reread()
  else if (e.key === 'seen') { const was = seen.all; seen.all = keep.get('seen', was); for (const id in seen.all) if (was[id] !== seen.all[id]) sTask(id).fire(); sAny.fire() }
  else if (e.key === 'zoom') { ui.zoom = keep.get('zoom', 1); shell()?.window.zoom(ui.zoom); sUi.fire() }
  else if (e.key === 'detail') { ui.detail = keep.get('detail', ui.detail); sUi.fire() }
  else if (e.key === 'agents-off' || e.key === 'agent-models' || e.key === 'agent-efforts' || e.key === 'agent-favourites') { agentPrefs.off = keep.get('agents-off', []); agentPrefs.model = keep.get('agent-models', {}); agentPrefs.effort = keep.get('agent-efforts', {}); agentPrefs.fav = keep.get('agent-favourites', []); agentPrefs.s.fire() }
})
// The last used chat is the one whose window you came to last.
addEventListener('focus', () => { const v = view(); if ('task' in v && world.tasks.has(v.task)) keep.set('recent', [{ id: v.task, at: new Date().toISOString() }, ...keep.get<{ id: Id; at: string }[]>('recent', []).filter((x) => x.id !== v.task)].slice(0, 8)) })

// ---------- what stands in Alt Tab and the taskbar

const HIDDEN = /[\u061C\u200B\u200E\u200F\u202A-\u202E\u2060-\u206F\uFEFF]/g
/// The name of a chat can come from an issue or a message: one line, without signs that turn the order around, and short.
export function headOf(name: string) {
  const s = [...name.replace(HIDDEN, '').replace(/[\s\p{Cc}]+/gu, ' ').trim()], n = s.length > 60 ? s.slice(0, 59).join('').trimEnd() + '…' : s.join('')
  return n ? `${n} - Savrion` : 'Savrion'
}
const PAGES: Partial<Record<View['at'], string>> = { new: 'New task', overview: 'Overview', autos: 'Automations', auto: 'Automations', plugins: 'Plugins', pulls: 'Pull requests', issues: 'Issues', settings: 'Settings' }
export const headNow = (v: View) => headOf('task' in v ? world.tasks.get(v.task)?.title ?? '' : v.at === 'pull' ? `Pull request #${v.number}` : PAGES[v.at] ?? '')
let head = ''
const name = (n: string) => { if (n !== head) { head = n; document.title = n; void shell()?.windows?.({ do: 'title', text: n }) } }
if (!mine) { const look = () => name(headNow(view())); sView.sub(look); sAny.sub(look); sWorld.sub(look); look() }

if (mine) {
  // A delayed restart waits for typing here too, even without the main window's sidebar.
  void import('./updates').then((m) => m.begin())
  const id = mine
  const look = () => {
    const t = world.tasks.get(id)
    name(headOf(t?.title ?? ''))
    // Deleted, here or somewhere else. The main window says so, with Undo. A moment later, so that the engine has heard it.
    if (world.ready && (!t || t.deleted)) setTimeout(() => { const t = world.tasks.get(id); if (!t || t.deleted) void shell()?.windows?.({ do: 'leave', then: 'nothing' }) }, 500)
  }
  sTask(id).sub(look); sWorld.sub(look); look()
}
