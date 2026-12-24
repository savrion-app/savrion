import { type RefObject, useEffect, useRef, useState } from 'react'
import { dropDraft, loadDrafts, sDrafts } from './drafts'
import { Editing, isEditing } from './editing'
import { B, Dialog } from './kit/kit'
import { base } from './kit/more'
import { piece } from './part'
import { shownName } from './shown'
import { useSignal } from './store'
import type { Tree } from './tree'
import { say } from './ui'
import { shortcutLabel } from './command'

/// The buttons above an open file that belong to changing it. The editor itself is large, so it's only read when you want it.
export const Editor = piece(() => import('./editor').then((m) => m.default))

/// Whether this file is open to change, with what its header needs.
export function useEditing(t: Tree, path: string, can: boolean) {
  const ed = useRef<Editing>(null) as RefObject<Editing>
  ed.current ??= new Editing()
  useSignal(sDrafts); useSignal(ed.current.sig)
  useEffect(() => { void loadDrafts() }, [])
  const on = can && isEditing(t, path)
  return { ed: ed.current, on, begin: () => { t.edits.add(path); t.sig.fire() }, end: () => { t.edits.delete(path); dropDraft(t.task, path); t.sig.fire() } }
}
export type EditingNow = ReturnType<typeof useEditing>

export function EditButtons({ e, path, off }: { e: EditingNow; path: string; off: boolean }) {
  const [asks, setAsks] = useState(false), { ed } = e, [, fresh] = useState(0)
  // "Saved" stands there for a moment.
  useEffect(() => { if (!ed.saved) return; const i = setTimeout(() => fresh((n) => n + 1), 1600); return () => clearTimeout(i) }, [ed.saved])
  if (!e.on) return off ? null : <B k="gho" h={26} icon="pencil" lab="Change this file" onMouseEnter={() => void Editor.wait()} onClick={e.begin} />
  const just = !ed.dirty && Date.now() - ed.saved < 1500
  return <>
    {/* The Save button shows it, so the words are only for a screen reader and leave the room to the name. */}
    <span className={ed.dirty ? 'hidden' : 'fp-ed'} role="status">{ed.dirty ? 'Not saved' : just ? 'Saved' : ''}</span>
    {ed.dirty && <B k="pri" h={26} off={ed.saving} title={`Save, ${shortcutLabel('Ctrl S')}`} onClick={() => void ed.save?.()}>Save</B>}
    <B k="gho" h={26} onClick={() => (ed.dirty ? setAsks(true) : e.end())}>Done</B>
    {asks && <Dialog label="Save your text?" className="ask" close={() => setAsks(false)}>
      <h2>Save your text?</h2><p>What you changed in {shownName(base(path))} isn’t in the file yet.</p>
      <div className="acts"><B h={32} onClick={() => { setAsks(false); e.end(); say('Your changes are thrown away') }}>Don’t save</B><B data-first k="pri" h={32} onClick={() => { setAsks(false); void ed.save?.().then((ok) => { if (ok) e.end() }) }}>Save</B></div>
    </Dialog>}
  </>
}
