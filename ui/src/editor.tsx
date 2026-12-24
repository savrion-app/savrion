import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory, undo } from '@codemirror/commands'
import { indentUnit } from '@codemirror/language'
import { Annotation, EditorState, RangeSetBuilder, type Text, Transaction } from '@codemirror/state'
import { crosshairCursor, Decoration, type DecorationSet, drawSelection, dropCursor, EditorView, highlightActiveLine, highlightActiveLineGutter, highlightSpecialChars, keymap, lineNumbers, rectangularSelection, ViewPlugin, type ViewUpdate } from '@codemirror/view'
import { type ReactNode, useEffect, useLayoutEffect, useMemo, useReducer, useRef, useState } from 'react'
import { Diff, Lines } from './diff'
import { dropDraft, draftOf, drafts, flushDrafts, keepDraft, loadDrafts, sDrafts } from './drafts'
import type { Editing } from './editing'
import { Finding, type Hit, type Look, spots } from './find'
import { type Inside, langOf, line as paintLine } from './hl'
import { B, Icon } from './kit/kit'
import { base, Over } from './kit/more'
import { lineDiff, roomOf } from './linediff'
import { CopyB } from './md'
import { openSearch } from './nav'
import { fold } from './nav-more'
import { Ghost } from './panel'
import { shownName } from './shown'
import { ask, useSignal } from './store'
import type { Tree } from './tree'
import type { Problem, Reply, Task, TextFile, TextForm } from './types'
import { nextTask, openTab, say, scale, speak, tabs, toggleSide } from './ui'
import './editor.css'

/// Changes one text file. The words and their colours come from CodeMirror and our own reader (hl.tsx), so that a file looks
/// the same as when you only read it. What you type is kept at once (drafts.ts), and it only goes in the file when you save.
/// Nothing here writes over what someone else wrote in the meantime: then you see both, and choose.

/// The colours of the lines in view. Each line keeps what the one after it starts inside of, such as a long comment.
const marks: Record<string, Decoration> = {}
const colours = (name: string) => {
  const lang = langOf(name)
  return ViewPlugin.fromClass(class {
    /// `starts[n]`: what line n + 1 starts inside of.
    starts: Inside[] = ['']; now: DecorationSet
    constructor(v: EditorView) { this.now = this.draw(v) }
    update(u: ViewUpdate) {
      if (u.docChanged) { let from = Infinity; u.changes.iterChangedRanges((a) => { from = Math.min(from, a) }); this.starts.length = Math.min(this.starts.length, u.state.doc.lineAt(Math.min(from, u.state.doc.length)).number) }
      if (u.docChanged || u.viewportChanged) this.now = this.draw(u.view)
    }
    draw(v: EditorView) {
      const b = new RangeSetBuilder<Decoration>(), doc = v.state.doc
      if (lang.text) return b.finish()
      for (const r of v.visibleRanges) {
        const first = doc.lineAt(r.from).number, last = doc.lineAt(r.to).number, from = this.starts.length
        if (from < first) { let n = from; for (const s of doc.iterLines(from, first)) this.starts[n] = paintLine(s, lang, this.starts[n++ - 1])[1] }
        for (let n = first; n <= last; n++) {
          const l = doc.line(n), [c, next] = paintLine(l.text, lang, this.starts[n - 1])
          this.starts[n] = next
          for (let i = 0; i < c.length; i += 3) if (c[i + 1] > c[i]) { const k = 'h-' + c[i + 2]; b.add(l.from + (c[i] as number), l.from + (c[i + 1] as number), (marks[k] ??= Decoration.mark({ class: k }))) }
        }
      }
      return b.finish()
    }
  }, { decorations: (p) => p.now })
}
/// From us and not from you: a newer version of the file.
const fromDisk = Annotation.define<boolean>()
/// Only what differs changes, so that the cursor and what is in view stay where they are.
function turnInto(v: EditorView, text: string, o: { keepUndo: boolean }) {
  const was = v.state.doc.toString()
  let a = 0, z = 0
  while (a < was.length && a < text.length && was[a] === text[a]) a++
  while (z < was.length - a && z < text.length - a && was[was.length - 1 - z] === text[text.length - 1 - z]) z++
  if (a === was.length && a === text.length) return
  v.dispatch({ changes: { from: a, to: was.length - z, insert: text.slice(a, text.length - z) }, annotations: [fromDisk.of(true), o.keepUndo ? isolateHistory.of('full') : Transaction.addToHistory.of(false)] })
}

/// The app keeps its own keys out of every editor (command.ts), so the ones you need while you write stand here.
const ofApp = Object.entries({ 'Mod-Shift-f': () => { tabs.focus = 'text'; openTab('files', false) }, 'Mod-p': () => openTab('files'), 'Mod-k': () => openSearch(), 'Mod-j': () => nextTask(), 'Mod-b': () => toggleSide() }).map(([key, f]) => ({ key, preventDefault: true, run: () => { f(); return true } }))

/// `unseen`: the file couldn't be read yet, so `doc` isn't what is in it, and your text always counts as not saved.
type Base = { doc: Text; state: string | null; form: TextForm; unseen?: boolean }
/// What stands in the way of a save: another version, no file anymore, or something that the engine said.
type Clash = { now: TextFile | null } | { why: string }
type Props = { t: Tree; task: Task; path: string; line?: number; ed: Editing; own: { find?: () => void }; done: () => void }
const gone = (p: Problem) => /there anymore/.test(p.text)

export default function Editor({ t, task, path, line, ed, own, done }: Props) {
  const [first, setFirst] = useState<{ text: string; base: { text: string; state: string | null; form: TextForm }; clash: Clash | null } | { problem: Problem } | null>(null)
  // Text that wasn't saved opens here by itself. It stays open when you undo that text.
  useEffect(() => { t.edits.add(path) }, [path])
  useEffect(() => {
    let on = true
    void (async () => {
      await loadDrafts()
      const d = draftOf(task.id, path)
      try {
        const a = await ask({ cmd: 'task.text', args: { task: task.id, path } })
        if (!on || a.is !== 'text_file') return
        const { file } = a
        if (d && d.text === file.text) dropDraft(task.id, path)
        // With a clash the file isn't what your text began from, so a save has to ask, also after a look at the file.
        const clash = d && d.text !== file.text && d.state !== file.state
        setFirst({ text: d?.text ?? file.text, base: clash ? { ...file, state: d.state } : file, clash: clash ? { now: file } : null })
      } catch (e) {
        const p = e as Problem
        if (!on) return
        // Your text is still here, whatever happened to the file. It can come back as it was, and then nothing is in the way.
        if (d) setFirst({ text: d.text, base: { text: '', state: d.state, form: d.form }, clash: gone(p) ? { now: null } : { why: p.text } })
        else setFirst({ problem: p })
      }
    })()
    return () => { on = false }
  }, [task.id, path])
  if (!first) return <div className="fp-g"><Ghost n={8} /></div>
  if ('problem' in first) return <div className="ft-none big"><Icon n={/secret/.test(first.problem.text) ? 'lock' : 'file-code'} z={20} /><span>{first.problem.text}</span><B onClick={done}>Back to the file</B></div>
  return <Sheet {...{ t, task, path, line, ed, own }} first={first} />
}

function Sheet({ t, task, path, line, ed, own, first }: Omit<Props, 'done'> & { first: { text: string; base: { text: string; state: string | null; form: TextForm }; clash: Clash | null } }) {
  const at = useRef<HTMLDivElement>(null), view = useRef<EditorView | null>(null), from = useRef<Base>(null!), busy = useRef<Promise<boolean> | null>(null)
  const [clash, setClash] = useState<Clash | null>(first.clash), [both, setBoth] = useState(false), [, again] = useReducer((n: number) => n + 1, 0), clashes = useRef(clash); clashes.current = clash
  useSignal(sDrafts)
  const wraps = /\.(md|markdown|mdx|txt)$/i.test(path)

  const differs = () => { const f = from.current; return f.state === null || !!f.unseen || !view.current!.state.doc.eq(f.doc) }
  /// Whether it has to be saved, and if so it's kept until then.
  const note = () => {
    const f = from.current, dirty = differs()
    // The text itself is only written out when it's kept: in a large file that takes a while, and this is after every key.
    const { doc } = view.current!.state
    if (dirty) keepDraft({ task: task.id, path, get text() { return doc.toString() }, state: f.state, form: f.form, at: Date.now() }); else dropDraft(task.id, path)
    ed.set({ dirty, ...(dirty ? { saved: 0 } : {}) })
  }
  const meet = (c: Clash | null) => { clashes.current = c; setClash(c); if (!c) setBoth(false) }

  const write = (doc: Text, state: string | null, form: TextForm): Promise<Reply> => ask({ cmd: 'task.write', args: { task: task.id, path, text: doc.toString(), form, state } })
  const save = (): Promise<boolean> => busy.current ?? (busy.current = (async () => {
    const v = view.current!, f = from.current, c = clashes.current
    // Two versions: a choice first, and no key makes it by accident.
    if (c && 'now' in c) { at.current?.closest('.fp')?.querySelector<HTMLElement>('.ed-c .b')?.focus(); speak('Choose which text to keep first'); return false }
    if (!differs()) { ed.set({ saved: Date.now() }); return true }
    ed.set({ saving: true })
    try {
      const doc = v.state.doc, a = await write(doc, f.state, f.form)
      if (a.is === 'differs') { meet({ now: a.now }); return false }
      if (a.is !== 'written') return false
      from.current = { doc, state: a.state, form: f.form }; meet(null); note(); ed.set({ saved: Date.now() }); speak('Saved')
      return true
    } catch (e) { say((e as Problem).text ?? 'That didn’t work', { bad: true, as: 'save' }); return false } finally { ed.set({ saving: false }) }
  })().finally(() => { busy.current = null }))
  /// Your text in the place of theirs. Theirs stays within reach.
  const mine = async () => {
    const c = clashes.current, f = from.current
    if (!c || !('now' in c)) return
    const { now } = c; from.current = now ? { doc: view.current!.state.toText(now.text), state: now.state, form: now.form } : { ...f, state: null }
    clashes.current = null
    if (!await save()) { if (!clashes.current) { from.current = f; meet(c) } return }
    const state = from.current.state
    say(now ? 'Your text is saved over the other one' : 'The file is there again', now ? { undo: () => void ask({ cmd: 'task.write', args: { task: task.id, path, text: now.text, form: now.form, state } }).then((a) => { if (a.is === 'written') { if (view.current && !differs()) take(now, a.state); say('The other text is back') } else say('The file changed again, so nothing was put back', { bad: true }) }, (p: Problem) => say(p.text, { bad: true })) } : {})
    view.current?.focus()
  }
  /// Their text in the place of yours. Ctrl Z brings yours back.
  const take = (now: TextFile, state = now.state) => { const v = view.current!; turnInto(v, now.text, { keepUndo: true }); from.current = { doc: v.state.doc, state, form: now.form }; meet(null); note() }
  const theirs = () => { const c = clashes.current; if (!c || !('now' in c) || !c.now) return; take(c.now); say('This is the other text now', { undo: () => { const v = view.current; if (v) { undo(v); v.focus() } } }); view.current!.focus() }

  useLayoutEffect(() => {
    const { base: b } = first, room = roomOf(b.text || first.text), seen = t.seen.get(path)
    const v = new EditorView({
      parent: at.current!,
      state: EditorState.create({ doc: b.text, extensions: [
        lineNumbers(), highlightActiveLineGutter(), highlightActiveLine(), highlightSpecialChars(), history(), drawSelection(), dropCursor(), rectangularSelection(), crosshairCursor(),
        EditorState.allowMultipleSelections.of(true), EditorState.tabSize.of(2), indentUnit.of(room), colours(path), wraps ? EditorView.lineWrapping : [],
        keymap.of([{ key: 'Mod-s', run: () => { void saveNow.current(); return true }, preventDefault: true }, ...ofApp, indentWithTab, ...historyKeymap, ...defaultKeymap.filter((k) => k.key !== 'Mod-/' && k.key !== 'Alt-ArrowLeft' && k.key !== 'Alt-ArrowRight')]),
        EditorView.contentAttributes.of({ 'aria-label': `Text of ${shownName(base(path))}`, spellcheck: wraps ? 'true' : 'false', autocorrect: 'off', autocapitalize: 'off' }),
        EditorView.updateListener.of((u) => { if (!u.docChanged) return; if (!u.transactions.some((x) => x.annotation(fromDisk))) noted.current(); again() }),
      ] }),
    })
    view.current = v; from.current = { doc: v.state.doc, state: b.state, form: b.form, unseen: !!first.clash && !('now' in first.clash && first.clash.now) }
    // As one change, so that Ctrl Z goes back to what is in the file.
    if (first.text !== b.text) turnInto(v, first.text, { keepUndo: true })
    note()
    const box = v.scrollDOM, scrolled = () => t.seen.set(path, { top: box.scrollTop, left: box.scrollLeft })
    box.className += ' scroll bare'
    if (line) { const l = v.state.doc.line(Math.min(line, v.state.doc.lines)); v.dispatch({ selection: { anchor: l.from }, effects: EditorView.scrollIntoView(l.from, { y: 'center' }) }) }
    else if (seen) { const y = v.lineBlockAtHeight(seen.top + 4); v.dispatch({ selection: { anchor: y.from }, effects: EditorView.scrollIntoView(y.from, { y: 'start' }) }) }
    box.addEventListener('scroll', scrolled, { passive: true }); v.focus()
    ed.save = () => saveNow.current()
    return () => { box.removeEventListener('scroll', scrolled); ed.save = undefined; ed.set({ dirty: false, saving: false, saved: 0 }); void flushDrafts(); v.destroy(); view.current = null }
  }, [])
  const saveNow = useRef(save), noted = useRef(note); saveNow.current = save; noted.current = note

  // Someone else can write in it. Nobody tells of that, so it's looked at while it's open, as when you only read it.
  const size = first.base.text.length
  useEffect(() => {
    let on = true, asks = false
    const look = async () => {
      if (asks || document.hidden || busy.current || !view.current) return
      asks = true
      try {
        const a = await ask({ cmd: 'task.text', args: { task: task.id, path } }), v = view.current, f = from.current, c = clashes.current
        if (!on || !v || busy.current || a.is !== 'text_file') return
        const now = a.file, use = () => { from.current = { doc: v.state.doc, state: now.state, form: now.form }; meet(null); note() }
        if (now.state === f.state) { if (c) { from.current = { doc: v.state.toText(now.text), state: now.state, form: now.form }; meet(null); note() } }
        else if (v.state.doc.toString() === now.text) use()
        else if (c && 'now' in c && c.now?.state === now.state) return
        else if (differs()) meet({ now })
        else { turnInto(v, now.text, { keepUndo: false }); use(); speak('The file changed, and this is the new text') }
      } catch (e) {
        const p = e as Problem
        if (on && view.current && !busy.current && !clashes.current) meet(gone(p) ? { now: null } : { why: p.text })
      } finally { asks = false }
    }
    const i = size < 1 << 18 ? setInterval(look, 3000) : 0, f = () => void look(), wait = setTimeout(look, 250)
    addEventListener('focus', f)
    return () => { on = false; clearInterval(i); clearTimeout(wait); removeEventListener('focus', f) }
  }, [task.id, path, size < 1 << 20 ? task.seq : 0])

  const find: Look = async function* (q) {
    const v = view.current!, doc = v.state.doc; let hits: Hit[] = [], n = 0
    for (const s of doc.iterLines()) {
      const x = ++n
      spots(fold(s), q).forEach((_, k) => hits.push({ key: `${x} ${k}`, at: x / doc.lines, n: k,
        part: () => { const v = view.current; if (!v || x > v.state.doc.lines) return null; const d = v.domAtPos(v.state.doc.line(x).from).node; return (d instanceof Element ? d : d.parentElement)?.closest('.cm-line') },
        show: () => { const v = view.current; if (v && x <= v.state.doc.lines) v.dispatch({ effects: EditorView.scrollIntoView(v.state.doc.line(x).from, { y: 'center' }) }) } }))
      if (x % 4000 === 0) { yield hits; hits = [] }
    }
    yield hits
  }
  const text = view.current?.state.doc
  const diff = useMemo(() => (both && clash && 'now' in clash && clash.now && text ? lineDiff(clash.now.text, text.toString()) : null), [both, clash, text])
  const bar = (what: ReactNode, sub: ReactNode, acts: ReactNode) => <div className="ed-c" role="alert"><Icon n="triangle-alert" z={16} /><p><b>{what}</b> {sub}</p><span className="ed-a">{acts}</span></div>
  const copies = <CopyB lab="Copy your text" text={() => view.current!.state.doc.toString()} />
  return <div className="ed" ref={(e) => { if (e) e.style.setProperty('--row', 20 * scale() + 'px') }}>
    {clash && ('why' in clash ? bar('Your text can’t be saved now.', clash.why, copies)
      : clash.now ? bar('This file changed while you were writing.', 'Your text isn’t saved yet. Which one do you want to keep?', <><B k="pri" h={26} onClick={() => void mine()}>Keep my text</B><B h={26} onClick={theirs}>Take the other text</B><B k="gho" h={26} aria-pressed={both} onClick={() => setBoth(!both)}>{both ? 'Back to my text' : 'Compare them'}</B></>)
        : bar('This file isn’t there anymore.', 'Something deleted or moved it. Your text is still here.', <><B k="pri" h={26} onClick={() => void mine()}>Save it again</B>{copies}</>))}
    {drafts.bad && ed.dirty && <p className="ed-w" role="status">There’s no room to keep this text for later. Save it before you close Savrion.</p>}
    <Finding box={() => view.current?.scrollDOM ?? null} look={find} stamp={String(text?.length ?? 0)} mine={own} />
    {both && diff !== null && <div className="fp-s scroll bare" tabIndex={0} aria-label="What is different"><p className="ed-l"><span className="pm"><u>−</u></span> only in the other text, <span className="pm"><i>+</i></span> only in yours</p><Over><Lines d={new Diff(diff, path)} /></Over></div>}
    <div ref={at} className="ed-t" hidden={both} />
  </div>
}
