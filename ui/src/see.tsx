import { createContext, type ReactNode, useContext, useState } from 'react'
import { openLink } from './browse'
import { B, Icon } from './kit/kit'
import { base, fileIcon } from './kit/more'
import { asksFirst, AskSite, copy } from './md'
import { shownName } from './shown'
import { shell } from './store'
import type { Id, Problem } from './types'
import { say } from './ui'
import './see.css'

/// What the viewers beside the chat share: which one a file gets, the way to its own program, and what stands there when a file
/// can't be shown. Every viewer is a file of its own that comes the first time it's needed.

export type Kind = 'pdf' | 'sound' | 'film' | 'page' | 'document' | 'table'
const kinds: [RegExp, Kind][] = [[/\.pdf$/i, 'pdf'], [/\.(mp3|wav|m4a|aac|og[ag]|opus|flac)$/i, 'sound'], [/\.(mp4|m4v|mov|webm|mkv|avi)$/i, 'film'], [/\.html?$/i, 'page'], [/\.[ct]sv$/i, 'table'],
  [/\.(docx?|docm|dot[xm]?|xlsx?|xlsm|xlsb|xlt[xm]?|pptx?|pptm|pps[xm]?|pot[xm]?|od[tsp])$/i, 'document']]
/// Null: text, code, or a picture.
export const kindOf = (path: string): Kind | null => kinds.find(([r]) => r.test(path))?.[1] ?? null
/// What really shows beside the chat here. The others get their sentence there, so their first button is better the program itself.
export const showsHere = (path: string) => { const k = kindOf(path); return !!k && !!shell()?.see && !/\.(avi|doc|dot|xls|xlsb|xlt|ppt|pps|pot|od[tsp])$/i.test(path) }
/// These are text as well, so one press goes to the text itself.
export const hasText = (k: Kind | null) => k === 'page' || k === 'table'

const program = (path: string) => (kindOf(path) === 'page' ? 'Open in your browser' : 'Open in its own program')
/// The task of the file that is shown.
export const Of = createContext<Id>('')
export const openOwn = (task: Id, path: string) => void shell()?.openEditor({ task, path, own: true }).catch((e: Problem) => say(e?.text ?? 'Couldn’t open the file', { bad: true }))
export function OwnButton({ path, quiet }: { path: string; quiet?: boolean }) {
  const task = useContext(Of), t = program(path)
  return quiet ? <B k="gho" h={26} icon="external-link" lab={t} onClick={() => openOwn(task, path)} /> : <B icon="external-link" onClick={() => openOwn(task, path)}>{t}</B>
}

/// One plain sentence in the place of a file that can't be shown, and the way to see it after all.
export const No = ({ path, children, more }: { path: string; children: ReactNode; more?: ReactNode }) =>
  <div className="ft-none big" role="status"><Icon n={/^(sound|film)$/.test(kindOf(path) ?? '') ? 'play' : fileIcon(path)} z={20} /><span>{children}</span><span className="see-a">{more}<OwnButton path={path} /></span></div>
/// A problem as the engine or the window says it.
export const saysOf = (e: unknown, or: string) => { const p = e as Problem | string | null; return (typeof p === 'object' && p?.text) || or }

export const sizeOf = (n: number | null) => n !== null && (n < 1000 ? `${n} bytes` : n < 1e6 ? `${Math.round(n / 1000)} KB` : `${(n / 1e6).toFixed(1)} MB`)
export const Foot = ({ path, add, facts, lead }: { path: string; add: () => void; facts: ReactNode[]; /** Goes before the facts. */ lead?: ReactNode }) =>
  <footer><B icon="message-square" onClick={add}>Add to message</B><B k="gho" icon="copy" onClick={() => copy(path)}>Copy path</B><span className="gap" /><small>{lead}{lead && facts.some(Boolean) && ', '}{facts.filter(Boolean).join(', ')}</small></footer>
export const nameOf = (path: string) => shownName(base(path))

/// Links in a document from outside. They go to the user's browser, and a site you never went to from here asks first, with its whole
/// address. `careful`: always ask, because a page with scripts can say that you clicked when you didn't.
export function useLinks(): [(to: string, careful?: boolean) => void, ReactNode] {
  const [ask, setAsk] = useState<string | null>(null)
  return [(to, careful) => { if (!/^(https?:\/\/|mailto:)/i.test(to) || to.length > 4000) return; if (careful || asksFirst(to)) setAsk(to); else openLink(to) }, ask && <AskSite href={ask} close={() => setAsk(null)} />]
}

/// What every viewer gets. `stamp` changes when the file did.
export type Seen = { path: string; size: number | null; stamp: string; add: () => void }
