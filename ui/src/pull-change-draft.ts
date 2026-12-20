import type { reviewedPull } from './pull-guard'

type Review = ReturnType<typeof reviewedPull>
export type Draft = { title: string; text: string; original: Review }

// The GitHub login can be cached. Do not restore private text from shared storage.
const drafts = new Map<string, { original: Review; title?: string; text?: string }>()
const key = (r: Review) => JSON.stringify([r.project, r.repo, r.me, r.number])

export function readDraft(r: Review) {
  const draft = drafts.get(key(r))
  if (!draft) return
  // Use the latest reviewed value for fields left alone. An empty edit is intentional.
  return { original: draft.original, title: draft.title ?? r.title, text: draft.text ?? r.text }
}

export function saveDraft(r: Review, draft: Draft) {
  if (key(draft.original) !== key(r)) return
  const title = draft.title === r.title ? undefined : draft.title
  const text = draft.text === r.text ? undefined : draft.text
  if (title === undefined && text === undefined) drafts.delete(key(r))
  else drafts.set(key(r), { original: draft.original, title, text })
}

export function staleDraft({ original }: Draft, r: Review) {
  return original.head !== r.head || original.into !== r.into || original.fork !== r.fork
    || original.branch !== r.branch || original.title !== r.title || original.text !== r.text
    || original.state !== r.state || original.author !== r.author
}
