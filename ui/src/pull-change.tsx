import { useLayoutEffect, useRef, useState } from 'react'
import { useOnce } from './ask'
import { hubs, sHub } from './github'
import { B, Dialog } from './kit/kit'
import { copy } from './md'
import { readDraft, saveDraft, staleDraft, type Draft } from './pull-change-draft'
import { confirmed, reviewedPull } from './pull-guard'
import { shownText } from './shown'
import { ask, shell } from './store'
import type { GitHub, PullPage } from './types'
import { say, sView, view } from './ui'

type Review = ReturnType<typeof reviewedPull>
const launchFailed = 'Couldn’t open your browser. Try again or copy the link.'
export type ChangePull = { action: 'edit' | 'close'; reviewed: Review; revision: number }

function selected(project: string, number: number) {
  const here = view()
  return here.at === 'pull' && here.project === project && here.number === number
}

export function reviewTarget(g: GitHub, page: PullPage) {
  if (!g.repo || !g.me || !selected(g.project, page.pull.number)) return null
  const r = reviewedPull(g.project, g.repo, g.me, page.pull, page.text)
  return confirmed(r, g, page.pull, page.text) ? r : null
}

export function PullChange({ change, close, refresh }: { change: ChangePull; close: () => void; refresh: () => void }) {
  const { reviewed: r, action, revision } = change
  const { project, repo, me, number } = r
  const [draft, setDraft] = useState<Draft>(() => readDraft(r) ?? { title: r.title, text: r.text, original: r })
  const [busy, once] = useOnce(), [error, errorIs] = useState('')
  const active = useRef(false), invalidated = useRef(false)
  useLayoutEffect(() => {
    active.current = true
    // Separate list events can be batched into a single render. Once the target
    // changes, an older lookup cannot become valid by switching back.
    const stop = sHub.sub(() => {
      const g = hubs.get(project), pull = g?.pulls.find(p => p.number === number)
      if (!g || !pull || !confirmed(r, g, pull, r.text)) invalidated.current = true
    })
    return () => { active.current = false; stop() }
  }, [r, project, number])
  const edit = action === 'edit', label = edit ? 'Draft changes' : 'Close on GitHub?'
  const unsaved = edit && (draft.title !== r.title || draft.text !== r.text)
  const back = () => {
    active.current = false
    if (unsaved) say('Draft kept in this window. Closing the window will clear it.', { bad: true })
    close()
  }
  const save = (d: Draft) => {
    saveDraft(r, d)
    setDraft(readDraft(r) ?? { ...d, original: r })
  }
  const open = () => once(async () => {
    const current = () => !invalidated.current && revision === sView.get() && selected(project, number)
    const changed = 'The pull request or account changed. Go back and check it again.'
    errorIs('')
    if (!current()) { errorIs(changed); return }
    try {
      const answer = await ask({ cmd: 'github.pull', args: { project, number, age: 'again' } })
      if (!active.current) return
      const g = hubs.get(project)
      if (!current() || !g || answer.is !== 'pull' || !confirmed(r, g, answer.page.pull, answer.page.text)) {
        errorIs(changed)
        if (current()) refresh()
        return
      }
    } catch { errorIs('Couldn’t check this pull request. Try again when GitHub is available.'); return }
    // Only open the verified pull. Keep the dialog for another attempt if the system declines.
    const link = shell()
    let opened = false
    try { opened = !!link && (await link.openUrl(r.url, 'inline')) !== false } catch { /* No private launch details. */ }
    if (!active.current || !current()) return
    if (!opened) errorIs(launchFailed)
    else if (!edit) close()
  })
  return <Dialog label={label} className="gh-s gh-w" close={back}>
    <h2>{label}</h2>
    <p>{repo} #{number} · {me}<br />{shownText(r.fork ?? repo)} · {shownText(r.branch)} → {shownText(r.into)}</p>
    {edit ? <>
      <p>Copy your edits, then compare and save on GitHub. Some formatting may differ.</p>
      {staleDraft(draft, r) && <p role="alert">The pull request changed. Compare this earlier draft with the latest version on GitHub.</p>}
      <input data-first className="gh-in" dir="auto" aria-label="Title" value={draft.title} onChange={(e) => save({ ...draft, title: e.target.value })} />
      <B k="gho" h={30} icon="copy" off={!draft.title.trim()} onClick={() => copy(draft.title)}>Copy title</B>
      <textarea className="gh-in" dir="auto" aria-label="Description" placeholder="Description" rows={5} value={draft.text} onChange={(e) => save({ ...draft, text: e.target.value })} />
      <B k="gho" h={30} icon="copy" off={!draft.text} onClick={() => copy(draft.text)}>Copy description</B>
      {unsaved && <p role="status"><b>Unsaved draft.</b> Closing this window will clear it.</p>}
    </> : <>
      <p dir="auto"><b>{shownText(r.title)}</b></p>
      <p>Check the account and latest changes in your browser. Choose “Close pull request” there to close it without merging.</p>
    </>}
    {error && <p role="alert">{error}</p>}
    {error === launchFailed && <B k="gho" h={30} icon="copy" onClick={() => copy(r.url)}>Copy link</B>}
    <div className="acts">
      <B data-first={!edit || undefined} k="gho" h={32} onClick={back}>{edit ? 'Back' : 'Cancel'}</B>
      <B k="pri" icon="external-link" h={32} off={busy} onClick={open}>{busy ? 'Checking GitHub' : 'Open on GitHub'}</B>
    </div>
  </Dialog>
}
