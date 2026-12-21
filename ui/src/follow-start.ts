import { type Draft, draftState as state, giveBack } from './composer'
import { keep, elsewhere } from './store'
import { destinationKey } from './schedule-loader'
import { keepFollowUp, recoveryList, separate, settled } from './start-recovery'
import { say } from './ui'

const { pending, unsaved, boxes, retire, joined, sameDraft, draft, store } = state
const interrupted = 'draft:interrupted'

function version() {
  try { return ['draft:new', 'draft:new:files', destinationKey, 'draft:scheduled-new'].map(k => localStorage.getItem(k)) }
  catch { return null }
}

// An accepted task can arrive while its editor is still loading. Save its text
// separately when the main key rejects it. A regular save retires the fallback.
function rescue(id: string, prior: Draft, text: string) {
  const d = unsaved.get(id), k = 'draft:' + id
  if (!text || d?.text !== text || d.files.length || d.born || boxes.has(id) || pending.has(id)) return false
  const persisted = keep.get<string>(k, '') || keep.get<string>(k + ':follow', '')
  if (persisted && persisted !== prior.text) return false
  if (!keep.set(k + ':follow', text) || !keep.set(k, null)) return false
  unsaved.delete(id)
  retire(id)
  return true
}

// Only this temporary editor belongs to the task being created. A later New task box
// writes request.next instead and must never have its contents transferred.
export function followStart() {
  const request = pending.get('new')!, first = request.first
  request.starting = true
  let follow = ''
  let accepted: { id: string; before: Draft; last: Draft } | undefined
  let recovery: ReturnType<typeof keepFollowUp> | undefined
  let saved = version()
  // The send ID: a copy kept after a crash has it, and the engine keeps it on the task it started.
  const token = request.send ?? crypto.randomUUID(), at = request.at ?? new Date().toISOString()
  const record = () => {
    if (saved && !keep.set(interrupted, { token, text: first.text, follow, context: saved.slice(1), at })) say('Check your draft before sending again if the app closes', { bad: true })
  }
  record()
  const changed = () => {
    const now = version()
    return !now || !saved || now.some((value, i) => value !== saved?.[i])
  }
  // Another window can replace the only saved copy even after our last keystroke.
  request.atRisk = () => !request.separate && changed()
  let end: (() => void) | undefined
  return {
    composing: undefined as Promise<void> | undefined,
    begin() { this.composing ??= new Promise(resolve => { end = resolve }) },
    end() { end?.(); end = undefined; this.composing = undefined },
    write(text: string) {
      if (follow === text) return
      if (accepted) {
        // The chat may still be loading. Only replace our own previous follow-up.
        follow = text
        const { id, before, last } = accepted
        if (recovery) { recovery(text); return }
        if (elsewhere(id) || boxes.has(id) || pending.has(id) || !sameDraft(draft(id), last)) {
          recovery = keepFollowUp(text, null, undefined, id)
          return
        }
        accepted.last = { ...before, text: text ? joined(before.text, text) : before.text }
        if (!store(id, accepted.last) && !rescue(id, last, accepted.last.text)) say('Couldn’t save your follow-up. Copy it before closing', { bad: true })
        return
      }
      if (pending.get('new') !== request || request.separate) return
      follow = text
      request.first = text ? { ...first, text: joined(first.text, text) } : first
      if (changed()) { say('A different draft is open. Copy your follow-up before closing', { bad: true }); return }
      const ok = store('new', request.next)
      saved = version()
      if (ok) record()
      else say('Couldn’t save your follow-up. Copy it before closing', { bad: true })
    },
    finish(task?: string) {
      if (pending.get('new') !== request) return false
      if (keep.get<{ token?: string } | null>(interrupted, null)?.token === token) keep.set(interrupted, null)
      if (task) {
        const before = draft(task)
        accepted = { id: task, before, last: before }
        if (follow) {
          if (elsewhere(task)) recovery = keepFollowUp(follow, null, undefined, task)
          else if (!giveBack(task, follow, []) && !rescue(task, before, joined(before.text, follow))) {
            if (!request.separate && !changed() && keep.get('draft:new', '') === request.first.text) {
              // Both writes failed. A retry may clear only this exact old draft.
              request.separate = true
              state.retain(task, changed)
              say('The task started. New task still holds your follow-up and the sent message. Check before sending again', { bad: true })
            } else say('Couldn’t save your follow-up. Copy it from the chat before closing', { bad: true })
          }
          accepted.last = draft(task)
        }
      }
      if (request.separate || !changed()) return false
      if (!task) separate(request.first, token, request.origin, at)
      request.separate = true
      return true
    },
  }
}

// A reply can be lost when Windows closes the renderer. Only the main window
// may split an exact snapshot. A different account or newer edit takes priority.
export function recoverInterrupted() {
  const mark = keep.get<{ token: string; text: string; follow: string; context: unknown[]; detaching?: boolean; at?: string } | null>(interrupted, null)
  if (!mark || typeof mark.token !== 'string' || !mark.token || typeof mark.text !== 'string' || typeof mark.follow !== 'string' || !Array.isArray(mark.context)) return
  const now = version()
  if (!now) return
  const d = draft('new')
  const prior = recoveryList().find(c => c?.id === mark.token)
  const detached = mark.detaching === true && now[1] === null && prior &&
    JSON.stringify(prior.files) === mark.context[0]
  if (mark.context.length !== now.length - 1 || now[3] !== null ||
      mark.context.some((value, i) => value !== now[i + 1] && !(i === 0 && detached)) ||
      d.text !== (mark.follow ? joined(mark.text, mark.follow) : mark.text)) {
    keep.set(interrupted, null)
    return
  }
  if (d.damaged) return
  // A second interruption may leave the original saved but the editor
  // unchanged. Only reuse the copy from this exact send.
  if (prior) {
    if (prior.text !== mark.text || (!detached && JSON.stringify(prior.files) !== JSON.stringify(d.files))) return
  } else {
    let where = null
    try { where = JSON.parse(String(mark.context[1])) } catch { /* no destination */ }
    const ok = separate({ text: mark.text, files: d.files }, mark.token, where, typeof mark.at === 'string' ? mark.at : null)
    settled(false, false)
    if (!ok) return
  }
  // A rollback can also fail. Detach the original files before changing the
  // text, and resume only if the matching recovery copy owns those files.
  const latest = version()
  if (!latest || latest.some((value, i) => value !== now[i])) return
  if (d.files.length && (!keep.set(interrupted, { ...mark, detaching: true }) ||
      !keep.set('draft:new:files', null))) {
    say('Couldn’t separate the messages. Check your draft and files before sending', { bad: true })
    return
  }
  if (!store('new', { text: mark.follow, files: [], texts: {}, born: null }, undefined, true)) {
    // At startup the editor has no unsaved user input. Mount the rolled-back
    // draft so its ordinary autosave cannot partially replay the failed split.
    unsaved.delete('new')
    say('Couldn’t separate the messages. Check your draft and files before sending', { bad: true })
    return
  }
  keep.set(interrupted, null)
}
