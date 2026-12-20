// Prototype for the engine's final check before handing off a scheduled message.
// The revision includes the text and attachments. Subject is an opaque provider identity,
// distinct from the user-selected account slot. Permissions include effective rules.
type Pending = { id: string; revision: string; at: number }
type Live = {
  project: string; root: string; agent: string; account: string; subject: string; enabled: boolean; signedIn: boolean
  model: string; works: string; setting: string; afterPlan: string; permissions: string
}
const present = (v: unknown) => typeof v === 'string' && v.trim().length > 0
const modes = ['ask_me', 'on_its_own', 'automatic', 'plan_first']

export function approveDelivery(message: Pending, live: Live | null) {
  if (!live || live.enabled !== true || live.signedIn !== true) return null
  const { id, revision, at } = message
  const { project, root, agent, account, subject, model, works, setting, afterPlan, permissions } = live
  if (!Number.isSafeInteger(at) || at <= 0 || ![id, revision, agent, subject, model, permissions].every(present) ||
      !(account === '' || present(account)) || !modes.includes(setting) || !modes.includes(afterPlan)) return null
  if (works === 'alone' ? project !== '' || root !== '' : !['copy', 'folder'].includes(works) || !present(project) || !present(root)) return null
  return { version: 1, id, revision, at, project, root, agent, account, subject, model, works, setting, afterPlan, permissions }
}

export function deliveryDecision(saved: unknown, message: Pending, current: () => Live | null, now: number, sendNow = false) {
  if (!Number.isSafeInteger(now) || !saved || typeof saved !== 'object' || Array.isArray(saved)) return 'review'
  const record = saved as Record<string, unknown>
  if (record.version !== 1 || record.id !== message.id || record.revision !== message.revision ||
      !Number.isSafeInteger(message.at) || record.at !== message.at) return 'review'
  if (sendNow !== true && now < message.at) return 'wait'
  try {
    const expected = approveDelivery(message, current())
    return expected && Object.entries(expected).every(([key, value]) => Object.hasOwn(record, key) && record[key] === value)
      ? 'send' : 'review'
  } catch { return 'review' }
}

// Metadata only. For restored drafts use recoverDraft to derive the revision.
// Persist the returned pending message on review. Switching back to a previous
// account must not silently revive a cancelled approval, even after restart.
export function checkPending<T extends Pending & { approval: unknown }>(pending: T, current: () => Live | null, now: number, sendNow = false) {
  const action = deliveryDecision(pending.approval, pending, current, now, sendNow)
  return { action, pending: action === 'review' ? { ...pending, approval: null } : pending }
}

type Draft = { id: string; at: number; text: string; files: string[] }
type Read = (path: string) => Uint8Array | null

async function digest(bytes: Uint8Array<ArrayBuffer>) {
  const hash = await crypto.subtle.digest('SHA-256', bytes)
  return Array.from(new Uint8Array(hash), byte => byte.toString(16).padStart(2, '0')).join('')
}

// Simulate the engine reading actual attachments, not the editor's paste cache
// or a revision copied from disk. Retain the checked bytes across async hashing.
async function snapshot(draft: Draft, read: Read) {
  const { id, at, text } = draft
  if (typeof text !== 'string' || !Array.isArray(draft.files) || (!text.trim() && !draft.files.length)) return null
  const files = [...draft.files]
  if (!files.every(present)) return null
  const contents = files.map(path => {
    const bytes = read(path)
    if (!(bytes instanceof Uint8Array)) throw Error('Attachment unavailable')
    return new Uint8Array(bytes)
  })
  const hashes = await Promise.all(contents.map(digest))
  const revision = await digest(new TextEncoder().encode(JSON.stringify([text, files, hashes])))
  const unchanged = () => contents.every((bytes, i) => {
    const current = read(files[i])
    return current instanceof Uint8Array && current.length === bytes.length && bytes.every((b, n) => current[n] === b)
  }) && draft.id === id && draft.at === at && draft.text === text && Array.isArray(draft.files) &&
    draft.files.length === files.length && files.every((path, i) => draft.files[i] === path)
  return { message: { id, at, revision }, unchanged }
}

// Call only on explicit approval of the displayed draft and destination.
export async function approveDraft(draft: Draft, live: Live | null, read: Read) {
  try {
    const reviewed = live && { ...live }
    const checked = await snapshot(draft, read)
    return checked?.unchanged() ? approveDelivery(checked.message, reviewed) : null
  } catch { return null }
}

export async function recoverDraft<T extends Draft & { approval: unknown }>(
  pending: T, current: () => Live | null, read: Read, now: number, sendNow = false,
) {
  const review = () => ({ action: 'review' as const, pending: { ...pending, approval: null } })
  try {
    const { approval } = pending
    if (!approval) return review()
    const checked = await snapshot(pending, read)
    if (!checked) return review()
    const action = deliveryDecision(approval, checked.message, current, now, sendNow)
    if (action === 'review' || !checked.unchanged() || pending.approval !== approval) return review()
    return { action, pending }
  } catch { return review() }
}
