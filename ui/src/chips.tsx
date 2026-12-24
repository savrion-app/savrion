import { tell } from './ask'
import { type FormEvent, useEffect, useRef, useState } from 'react'
import './chips.css'
import { Drawn, Pic as Colour } from './colour'
import { pasted, fail, loadViewer, openIn, pic, type Pic, shows, useGone } from './files-show'
import { B, count, cx, Icon, Mark } from './kit/kit'
import { base, fileIcon } from './kit/more'
import { learn } from './pics'
import { shownName } from './shown'
import { ask, Signal, useSignal } from './store'
import type { FileKind, FileLook } from './types'

/// The files that go with a message, as chips. In the box they also say how large they are, and ask for the password of a PDF.

// ---------- what the engine knows of a file

/// By the path that goes with the message. Null: it is being read.
const looks = new Map<string, FileLook | null>(), sLooks = new Signal()
const busy = new Map<string, Promise<FileLook | null>>()
/// Reads a file: what it is, and what an agent can use of it. Word becomes text, a photo of an iPhone becomes a JPEG.
export function look(file: string, password: string | null = null): Promise<FileLook | null> {
  const now = busy.get(file); if (now) return now
  looks.set(file, null); sLooks.fire()
  const x = ask({ cmd: 'file.look', args: { file, password } }).then((r) => (r.is === 'look' ? r.look : null), () => null).then((l) => {
    busy.delete(file); looks.delete(file)
    if (l) { looks.set(l.give, l); if (l.give !== l.from) learn(l.give) }
    sLooks.fire(); return l
  })
  busy.set(file, x); return x
}
/// What Savrion made takes the place of the file, and of what it made of the same file before.
export const put = (files: string[], file: string, l: FileLook) => [...new Set(files.map((f) => (f === file ? l.give : f)))].filter((f) => f === l.give || looks.get(f)?.from !== l.from)
const asks = (l?: FileLook | null) => l?.state === 'locked' || l?.state === 'wrong_password'
/// You sent the message while this was still being read, and now it needs you. Then it isn't sent yet.
export function needsYou(files: string[]) {
  const all = files.map((f) => looks.get(f)).filter((l) => l && l.state !== 'ready')
  if (all.some(asks)) setTimeout(() => document.querySelector<HTMLElement>('.box .chip-p input')?.focus(), 60)
  return all.length > 0
}

// ---------- names and icons

const paper = (c: string, lines: string) => `<path d="M3.6 4.4A2.4 2.4 0 0 1 6 2h5.7l4.7 4.6v9a2.4 2.4 0 0 1-2.4 2.4H6a2.4 2.4 0 0 1-2.4-2.4z" fill="${c}"/><path d="M11.7 2l4.7 4.6h-3.1a1.6 1.6 0 0 1-1.6-1.6z" fill="#fff" fill-opacity=".55"/>${lines}`
const drawings: Partial<Record<FileKind, string>> = {
  word: paper('blue', '<path d="M6.6 9.2h6.8M6.6 11.8h6.8M6.6 14.4h4.2" stroke="#fff" stroke-width="1.4"/>'),
  sheets: paper('green', '<path d="M6.4 9h7.2v5.8H6.4zM6.4 11.9h7.2M10 9v5.8" stroke="#fff" stroke-width="1.2"/>'),
  slides: paper('pink', '<circle cx="9.7" cy="12" r="3" stroke="#fff" stroke-width="1.3"/><path d="M9.7 12V9a3 3 0 0 1 3 3z" fill="#fff"/>'),
  pdf: paper('red', '<path d="M6.6 14.6c2.6-.8 4-3.2 3.6-5.2-.2-.9-1.3-.7-1.2.3.3 2 1.8 3.6 4.2 3.6.9 0 .9-1 0-1.1-2.3-.2-5 .8-6.6 2.4z" stroke="#fff" stroke-width="1.15"/>'),
  table: paper('teal', '<path d="M6.6 9.2h1.4M9.8 9.2h3.6M6.6 11.8h1.4M9.8 11.8h3.6M6.6 14.4h1.4M9.8 14.4h3.6" stroke="#fff" stroke-width="1.4"/>'),
}
const MADE = /(\.(?:do[ct][xm]|xl[st][xm]|p[po][ts][xm]|pdf))\.md$/i
/// The name as you know it: what Savrion made of `Offer.docx` is called `Offer.docx.md`.
/// Text you pasted has a file too, but you never gave it a name.
export const nameOf = (f: string) => { const n = base(f.replace(/\\/g, '/')); return /^pasted-text(-\d+)?\.txt$/.test(n) ? 'Pasted text' : shownName(n.replace(MADE, '$1')) }
const kinds: [RegExp, FileKind][] = [[/\.do[ct][xm]?$/i, 'word'], [/\.xl[st][xmb]?$/i, 'sheets'], [/\.p[po][ts][xm]?$/i, 'slides'], [/\.pdf$/i, 'pdf'], [/\.[ct]sv$/i, 'table'], [/\.hei[cf]$/i, 'photo']]
const kindOf = (name: string) => kinds.find(([r]) => r.test(name))?.[1]
export const FileMark = ({ name, z = 18 }: { name: string; z?: number }) => { const k = kindOf(name), d = k && drawings[k]; return k === 'photo' ? <Colour n="photo" z={z} /> : d ? <Drawn d={d} z={z} /> : <Icon n={fileIcon(name)} z={14} /> }

/// As Windows counts: 1 MB is 1024 KB.
const size = (n: number) => { const k = n / 1024, m = k / 1024; return n < 1024 ? count(n, 'byte') : k < 1000 ? `${Math.round(k)} KB` : m < 1000 ? `${m.toFixed(m < 9.95 ? 1 : 0)} MB` : `${(m / 1024).toFixed(1)} GB` }
const unit: Partial<Record<FileKind, string>> = { word: 'page', pdf: 'page', sheets: 'sheet', slides: 'slide', table: 'row' }
const facts = (l: FileLook) => [l.size !== null && size(l.size), l.count !== null && unit[l.kind] && count(l.count, unit[l.kind]!)].filter(Boolean).join(' · ')

/// A note about a page (webpoint.tsx) is a picture and a text with the same name. They count as one, and the picture stands for both.
const noteOf = (f: string) => /page-note-(\d+)\.(?:png|txt)$/.exec(f)?.[1]
const besides = (f: string, all: string[]) => f.endsWith('.txt') && !!noteOf(f) && all.some((x) => x.endsWith('.png') && noteOf(x) === noteOf(f))

/// The password goes to the engine once. It's in no draft, and gone from here as soon as you press Enter.
function Password({ name, wrong, give }: { name: string; wrong: boolean; give: (password: string) => void }) {
  const [text, setText] = useState(''), el = useRef<HTMLInputElement>(null)
  useEffect(() => { if (wrong) el.current?.focus() }, [])
  const send = (e?: FormEvent) => { e?.preventDefault(); if (text) { give(text); setText('') } }
  return <form className="chip-p" onSubmit={send}>
    <input ref={el} type="password" autoComplete="new-password" spellCheck={false} value={text} onChange={(e) => setText(e.target.value)} aria-label={`Password of ${name}`} aria-invalid={wrong || undefined} placeholder="Password" />
    <B h={26} aria-disabled={!text} onClick={() => send()}>Open</B>
  </form>
}

async function base64(b: Blob) {
  const url = await new Promise<string>((yes, no) => { const r = new FileReader(); r.onload = () => yes(r.result as string); r.onerror = r.onabort = () => no(r.error); r.readAsDataURL(b) })
  return url.slice(url.indexOf(',') + 1)
}
/// Gives the path, or null when it didn't work. `tell` then already said why.
export async function keepFile(b: Blob, name: string): Promise<string | null> {
  const r = await tell({ cmd: 'file.keep', args: { name, data: await base64(b) } })
  if (r?.is !== 'text') return null
  learn(r.text)
  if (b.type.startsWith('image/')) pasted.set(r.text, URL.createObjectURL(b))
  return r.text
}

export type ChipsProps = {
  confirmFiles?: () => void
  files: string[]; /** Pasted texts, by path. They can go back in the box as text. */ texts?: Record<string, string>; coming?: number
  /** Only in the box. */ remove?: (f: string) => void; back?: (f: string) => void; open?: (f: string, password: string) => void
  /** The pictures to go through in the viewer. */ all?: () => Pic[]
}
export function Chips({ confirmFiles, files, texts = {}, coming = 0, remove, back, open, all }: ChipsProps) {
  useGone(); useSignal(sLooks)
  if (!files.length && !coming && !confirmFiles) return null
  const view = (f: string) => openIn(all?.() ?? files.filter((x) => !texts[x]).map((x) => pic(x)).filter(shows), pic(f))
  const said = remove ? files.map((f) => looks.get(f)).filter((l): l is FileLook => !!l && (!!l.line || asks(l))) : []
  return <>
    {confirmFiles && <div role="alert" className="box-n"><span>Check your attachments. Some files couldn’t be restored.</span><B k="gho" h={26} onClick={confirmFiles}>Keep readable files</B></div>}
    <div className="chips">
      {files.filter((f) => !besides(f, files)).map((f) => {
        const l = remove && !texts[f] ? looks.get(f) : undefined, n = f.replace(/\\/g, '/'), note = noteOf(f), name = note ? `Note ${note} on the page` : l ? shownName(l.name) : nameOf(f)
        const text = texts[f], term = text && base(n).startsWith('terminal'), p = text ? null : pic(f), see = p && shows(p), title = shownName(l?.from ?? f)
        if (see) void loadViewer()
        const lost = p && p.src && !see, small = lost ? 'can’t be loaded' : l === null ? 'Reading' : !l || note ? '' : asks(l) ? 'Locked' : l.state === 'unread' ? 'Can’t be read' : facts(l)
        const inner = <>{l === null ? <Mark s="work" /> : see ? <img src={p.src!} alt="" draggable={false} onError={() => fail(p.src!)} /> : text ? <Icon n={term ? 'square-terminal' : fileIcon(n)} z={14} /> : <FileMark name={name} />}<span>{text ? `${term ? 'From the terminal' : 'Pasted text'}, ${count(text.split('\n').length, 'line')}` : name}</span>{small && <small>{small}</small>}</>
        return <span key={f} className={cx('chip', asks(l) && 'lock')}>
          {text && back ? <button type="button" className="chip-m" title="Put it back as text" onClick={() => back(f)}>{inner}</button>
            : see ? <button type="button" className="chip-m" title={title} aria-label={`Open ${name}`} onClick={() => view(f)}>{inner}</button> : <span className="chip-m" title={title}>{inner}</span>}
          {asks(l) && open && <Password key={l!.state} name={name} wrong={l!.state === 'wrong_password'} give={(w) => open(f, w)} />}
          {remove && <button type="button" className="chip-x" aria-label={`Remove ${term ? 'the text from the terminal' : text ? 'the pasted text' : name}`} title="Remove" onClick={() => { remove(f); for (const x of files) if (noteOf(f) && noteOf(x) === noteOf(f) && x !== f) remove(x) }}><Icon n="x" z={13} /></button>}
        </span>
      })}
      {coming > 0 && <span className="chip"><span className="chip-m"><Mark s="work" /><span>{coming === 1 ? 'Adding a file' : `Adding ${coming} files`}</span></span></span>}
    </div>
    {remove && <div className="chip-l" role="status">{said.map((l) => <p key={l.from}><b title={shownName(l.name)}>{shownName(l.name)}</b><span>{l.state === 'wrong_password' ? 'That isn’t the password. Try it again.' : l.state === 'locked' ? 'It has a password. Savrion uses it once to read the file and doesn’t keep it.' : l.line}</span></p>)}</div>}
  </>
}
