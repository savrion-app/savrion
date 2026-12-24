import { type ReactNode, useMemo } from 'react'
import type { Token } from 'marked'
import { pictureAt } from './answerpath'
import './answerpic.css'
import { fail, loadViewer, pic, type Pic, showPictures, shows, useGone } from './files-show'
import { blocks, InFile } from './md'
import { useInk } from './ink'
import { chatPictures, picsOf } from './pictures'
import type { Row } from './rows'
import { shownName } from './shown'
import { type Chat, world } from './store'

/// Pictures that stand in the text of an answer: `![chart](chart.png)`. Only files of the task itself. One from the internet
/// stays a link, because loading it would tell its owner that you read this.

/// `of`: which text it stands in, so that a later answer with the same name shows the file as it is then.
function picIn(href: string, task: string, of: string): Pic | null {
  const path = pictureAt(href, { id: task, folder: world.tasks.get(task)?.folder }), p = path === null ? null : pic(path, task)
  return p?.src ? { ...p, src: p.src.startsWith('data:') ? p.src : `${p.src}?${encodeURIComponent(of)}` } : null
}
const bare = (src: string | null) => src?.replace(/\?.*$/, '')

/// Every picture in a text, in the order it's drawn.
const hrefs = (all: Token[]): string[] => all.flatMap((t) => {
  if (t.type === 'image') return [t.href as string]
  const x = t as { items?: Token[]; tokens?: Token[]; header?: { tokens: Token[] }[]; rows?: { tokens: Token[] }[][] }
  return [...hrefs(x.items ?? x.tokens ?? []), ...[...(x.header ?? []), ...(x.rows ?? []).flat()].flatMap((c) => hrefs(c.tokens))]
})
export const picturesIn = (text: string, task: string, of = ''): Pic[] => (text.includes('![') ? hrefs(blocks(text)).map((h) => picIn(h, task, of)).filter((p) => p !== null) : [])

/// All of a chat, each file once: yours, those of the steps and those in the answers. The viewer goes from one to the next.
export function allPictures(rows: Row[], task: string): Pic[] {
  const seen = new Set<string | undefined>()
  return rows.flatMap((r) => r.k === 'say' || r.k === 'plan' ? picturesIn(r.text, task, r.key) : r.k === 'work' ? r.items.flatMap((x) => (x.k === 'note' ? picturesIn(x.text, task, x.id) : picsOf(x, task))) : chatPictures([r], task))
    .filter((p) => shows(p) && !seen.has(bare(p.src)) && seen.add(bare(p.src)))
}
export function openInAll(chat: Chat, p: Pic) {
  const list = allPictures(chat.rows.list, chat.task), at = list.findIndex((x) => bare(x.src) === bare(p.src))
  showPictures(at < 0 ? [p] : list, Math.max(0, at))
}

/// How large each one was, so that a row that comes back keeps its height while the picture loads.
const sizes = new Map<string, [number, number]>()
function AnswerPic({ p, text, chat, live }: { p: Pic; text: string; chat: Chat; live: boolean }) {
  useGone()
  // An agent can name a picture before it made it. So one that wasn't there yet is asked for once more when the text is done.
  const now = !live && !shows(p) ? { ...p, src: p.src + '&again' } : p, src = now.src!, ink = useInk(shows(now) ? src : null, p.path)
  if (!shows(now)) return <span className="pic-no" title={shownName(p.path)}><span>{text || p.name}</span><small>{live ? 'not there yet' : 'can’t be loaded'}</small></span>
  void loadViewer()
  const wh = sizes.get(src)
  return <button type="button" className={ink ? `say-p ${ink}` : 'say-p'} title={shownName(p.path)} aria-label={`Open ${text || p.name}`} onClick={() => openInAll(chat, now)}>
    <img src={src} alt={text || p.name} width={wh?.[0]} height={wh?.[1]} draggable={false} onLoad={(e) => sizes.set(src, [e.currentTarget.naturalWidth, e.currentTarget.naturalHeight])} onError={() => fail(src)} /></button>
}

const same = (href: string) => href
/// Around the text of an agent. `of`: the row or the note it is. `live`: it's still being written.
export function WithPictures({ chat, of, live = false, children }: { chat: Chat; of: string; live?: boolean; children: ReactNode }) {
  const set = useMemo(() => ({ at: same, pic: (href: string, text: string) => { const p = picIn(href, chat.task, of); return p && <AnswerPic p={p} text={text} chat={chat} live={live} /> } }), [chat, of, live])
  return <InFile value={set}>{children}</InFile>
}
