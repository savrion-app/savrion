import { isLocal, openHere } from './browse'
import { useEffect, useState } from 'react'
import { putText } from './composer'
import { Menu, type MenuItem } from './kit/kit'
import type { Token, Tokens } from 'marked'
import { blocks, copy, hostOf, placeOf, opens } from './md'
import { tableItems } from './mdmore'
import { selected } from './nav-more'
import { copyPicture, savePicture } from './picdo'
import { openOf } from './subagents-open'
import { chatOf, shell, world } from './store'
import { branch, goItems } from './goopen'
import { answerAt, canGoBack, editMe, goBack } from './goopen-chat'
import { act, go, say, view } from './ui'
import { shortcutLabel } from './command'
import { onWindows } from './startup-label'

/// The right click on everything that isn't a task or a project: text you selected, messages, code, links, files, changed lines
/// and boxes to type in. Where nothing fits, nothing opens. What is closest to the pointer stands first.

type Box = HTMLInputElement | HTMLTextAreaElement
const BOX = 'textarea,input:not([type=checkbox],[type=radio],[type=range])'
/// Who waits for the words of the spelling check.
let spelled: ((words: string[]) => void) | null = null, listens = false
const spells = () => { const s = shell(); if (!s?.onSpelling) return false; if (!listens) { listens = true; s.onSpelling((w) => spelled?.(w)) } return true }
/// Typing for you, so that Ctrl Z still takes it back and the box knows about it.
const type = (el: Box, what: 'insertText' | 'delete', text = '') => { el.focus(); document.execCommand(what, false, text) }

/// Goes the same way as Ctrl V, so that a picture or a long text becomes a file here too.
async function paste(el: Box) {
  el.focus()
  try {
    const d = new DataTransfer()
    for (const it of await navigator.clipboard.read()) {
      const pic = it.types.find((t) => t.startsWith('image/'))
      if (it.types.includes('text/plain')) d.setData('text/plain', await (await it.getType('text/plain')).text())
      else if (pic) d.items.add(new File([await it.getType(pic)], `picture.${pic.slice(6)}`, { type: pic }))
    }
    if (el.dispatchEvent(new ClipboardEvent('paste', { clipboardData: d, bubbles: true, cancelable: true }))) type(el, 'insertText', d.getData('text/plain'))
  } catch { say(`Press ${shortcutLabel('Ctrl V')} to paste here`) }
}
/// The wrong word around the pointer: the browser selects it, or else puts the cursor in it.
function wordAt(el: Box): [number, number] {
  const a = el.selectionStart ?? 0, b = el.selectionEnd ?? 0; if (a !== b) return [a, b]
  const from = /[\p{L}\p{M}\p{N}'’-]*$/u.exec(el.value.slice(0, a))![0].length, to = /^[\p{L}\p{M}\p{N}'’-]*/u.exec(el.value.slice(a))![0].length
  return [a - from, a + to]
}
/// `right`: what the spelling check would write instead. That comes first, because that is what you clicked for.
function inBox(el: Box, right: string[] = []): MenuItem[] {
  const a = el.selectionStart ?? 0, b = el.selectionEnd ?? 0, text = el.value.slice(a, b), [x, y] = wordAt(el), was = el.value
  return [
    ...right.map((w): MenuItem => ({ t: w, icon: 'check', do: () => { if (el.value !== was) return; el.focus(); el.setSelectionRange(x, y); type(el, 'insertText', w) } })), ...(right.length ? [null] : []),
    ...usual(el, a, b, text)]
}
function usual(el: Box, a: number, b: number, text: string): MenuItem[] {
  return [
    ...(text ? [{ t: 'Cut', r: 'Ctrl X', do: () => void navigator.clipboard.writeText(text).then(() => { el.setSelectionRange(a, b); type(el, 'delete') }, () => say('Couldn’t copy', { bad: true })) }, { t: 'Copy', icon: 'copy', r: 'Ctrl C', do: () => copy(text) } as const] : []),
    ...(el.readOnly ? [] : [{ t: 'Paste', r: 'Ctrl V', do: () => void paste(el) }]),
    ...(el.value && text !== el.value ? [{ t: 'Select all', r: 'Ctrl A', do: () => { el.focus(); el.select() } }] : []),
  ].map((x) => ({ icon: x.t === 'Cut' ? 'x' : x.t === 'Paste' ? 'arrow-down' : x.t === 'Select all' ? 'list-checks' : 'copy', ...x }) as MenuItem)
}
/// Whether the pointer is on what is selected. A click next to it is about something else.
function onSelected(e: MouseEvent) {
  const g = getSelection()
  if (!g || g.isCollapsed || !g.rangeCount || !g.toString().trim()) return false
  if (!e.clientX && !e.clientY) return true
  return [...g.getRangeAt(0).getClientRects()].some((r) => e.clientX >= r.left - 2 && e.clientX <= r.right + 2 && e.clientY >= r.top - 2 && e.clientY <= r.bottom + 2)
}
function itemsFor(e: MouseEvent): MenuItem[] {
  const el = e.target as HTMLElement, at = <T extends HTMLElement>(s: string) => el.closest<T>(s), v = view(), out: MenuItem[][] = [], chat = 'task' in v ? world.tasks.get(v.task) : undefined
  const box = at<Box>(BOX)
  if (box) return inBox(box)
  if (onSelected(e)) {
    const text = getSelection()!.toString(), s = selected()
    return [{ t: 'Copy', icon: 'copy', r: 'Ctrl C', do: () => copy(text) },
      ...(act.quote && at('[data-chat],.panel') ? [{ t: 'Ask about this', icon: 'message-square', do: () => { act.quote!(text.trim()); getSelection()?.removeAllRanges(); act.focus?.() } } as const] : []),
      ...(act.comment && s ? [{ t: s.a === s.b ? 'Comment on this line' : 'Comment on these lines', icon: 'pencil', r: 'C', do: () => { getSelection()?.removeAllRanges(); act.comment!(s.file, s.a, s.b) } } as const] : []),
      ...(act.find && text.length < 100 && !text.trim().includes('\n') ? [{ t: 'Find this', icon: 'search', r: 'Ctrl F', do: () => act.find!() } as const] : [])]
  }
  const a = at<HTMLAnchorElement>('a[href]'), named = at('[data-file]')?.dataset.file, line = at('.dl[data-l]'), path = at('[data-path]')?.dataset.path
  const shown = el.matches('.fp-in') ? (el as HTMLImageElement) : at('.say-p,.pic-t,.pic-in,.made-b,.fp-pic,button.chip-m')?.querySelector('img')
  if (shown?.naturalWidth) out.push([{ t: 'Copy the picture', icon: 'copy', do: () => void copyPicture(shown.src) }, { t: 'Save as', icon: 'arrow-down', do: () => void savePicture(shown.src) }])
  const tex = at('[data-tex]')?.dataset.tex
  if (tex) out.push([{ t: 'Copy the formula', icon: 'copy', do: () => copy(tex) }])
  if (a) out.push([...(isLocal(a.href) && shell()?.browser && chat ? [{ t: 'Open here', icon: 'globe', do: () => openHere(a.href) } as const] : []), { t: `Open ${hostOf(a.href) || 'it'} in your browser`, icon: 'external-link', do: () => shell()?.openUrl(a.href) }, { t: 'Copy link', icon: 'copy', do: () => copy(a.href) }])
  if (named) { const p = placeOf(named); out.push([{ t: p.line ? `Open at line ${p.line}` : 'Open', icon: 'eye', do: () => opens.file?.(p.path, p.line) }, { t: 'Copy path', icon: 'copy', do: () => copy(p.path) }]) }
  if (line) {
    const i = +line.dataset.l!, text = line.querySelector('span')?.textContent ?? ''
    out.push([...(act.comment && path && at('.sect') ? [{ t: 'Comment on this line', icon: 'pencil', do: () => act.comment!(path, i, i) } as const] : []), { t: 'Copy this line', icon: 'copy', do: () => copy(text) }])
  }
  if (path) out.push([...(v.at !== 'review' && chat ? [{ t: 'Read the changes', icon: 'eye', do: () => go({ at: 'review', task: chat.id, file: path }) } as const] : []), { t: 'Copy path', icon: 'copy', do: () => copy(path) }])
  const code = at('.codebox')?.querySelector('pre'), row = at('.row[data-i]'), r = row && chat ? chatOf(chat).rows.list[+row.dataset.i!] : undefined
  if (code && r) {
    const i = [...row!.querySelectorAll('.codebox pre, [data-drawn]')].indexOf(code), all = () => codeAt(r.k === 'say' || r.k === 'plan' ? r.text : '', i) ?? code.innerText
    out.push([{ t: 'Copy the code', icon: 'copy', do: () => copy(all()) }, ...(act.quote ? [{ t: 'Ask about this code', icon: 'message-square', do: () => { act.quote!(all()); act.focus?.() } } as const] : [])])
  }
  const table = at('.tablewrap'), whole = r && (r.k === 'say' || r.k === 'plan') && table && [...row!.querySelectorAll('.tablewrap')].indexOf(table)
  if (typeof whole === 'number') { const t = tables(blocks((r as { text: string }).text))[whole]; if (t) out.push([...tableItems(t)]) }
  if (r?.k === 'work') {
    const step = at('.step'), cmd = step?.querySelector('.out-c')?.textContent?.replace(/^\$ /, ''), text = at('.out')?.querySelector('pre')?.textContent, note = at('.note')
    const id = r.items.find((x) => x.k === 'step' && x.step.kind === 'command' && (cmd ? x.step.title === cmd : step?.querySelector('.line')?.getAttribute('title') === (x.step.why ?? x.step.title))), run = id?.k === 'step' ? id.step.title : undefined
    out.push([...(run ? [{ t: 'Copy the command', icon: 'copy', do: () => copy(run) } as const] : []), ...(text ? [{ t: 'Copy what it said', icon: 'copy', do: () => copy(text) } as const] : []), ...(note ? [{ t: 'Copy this text', icon: 'copy', do: () => copy(note.textContent!) } as const] : [])])
  }
  const i = row ? +row.dataset.i! : -1, main = !!chat && !chat.deleted && !openOf(chat.id).chat
  // Your own message: copy it, go back to it, and start a new chat from it. Its words as a new message is a button in the field where
  // you edit it (editme.tsx), and stands here only when that field can't open.
  const fork = chat?.spot ? null : r?.k === 'me' ? (main && canGoBack(chat, r) ? r.id : null) : (r?.k === 'say' || r?.k === 'foot') && main ? answerAt(chatOf(chat!).rows, i) : null
  if (r?.k === 'me') out.push([{ t: 'Copy your message', icon: 'copy', do: () => copy(r.text) }, ...(putText.f && !fork ? [{ t: 'Edit as a new message', icon: 'square-pen', do: () => putText.f!(r.text, r.files) } as const] : [])])
  if (r?.k === 'say' || r?.k === 'plan') out.push([{ t: r.k === 'plan' ? 'Copy the plan' : 'Copy this answer', icon: 'copy', do: () => copy(r.text, true) }, ...(act.quote ? [{ t: 'Ask about this answer', icon: 'message-square', do: () => { act.quote!(r.text); act.focus?.() } } as const] : [])])
  if (r?.k === 'me' && fork) out.push([{ t: 'Edit and send again', icon: 'pencil', // The chat is open here. Naming its file above would load it before the first message box.
    do: () => void import('./chat').then((m) => editMe(chat!, r, m.finds.chat?.open)) }, { t: 'Go back to this message…', icon: 'undo-2', do: () => goBack(chat!, r) }])
  if (r?.k === 'line' && r.raw) out.push([{ t: 'Copy the details', icon: 'copy', do: () => copy(r.raw!) }])
  // On a message only what is about that message. Everywhere else in the chat, also where nothing stands, what is about all of it.
  out.push(fork ? [{ t: 'New chat from here', icon: 'git-branch', do: () => void branch(chat!, fork, r?.k === 'me' ? r : undefined) }] : chat && v.at === 'chat' && at('[data-chat]') && !(r && ['me', 'say', 'plan'].includes(r.k)) ? goItems(chat) : [])
  return out.filter((l) => l.length).flatMap((l, i) => (i ? [null, ...l] : l))
}
/// Every table in the order it's drawn, also inside a list or a quote.
const tables = (all: Token[]): Tokens.Table[] => all.flatMap((t) => t.type === 'table' ? [t as Tokens.Table] : [...((t as { items?: Token[] }).items ?? []), ...((t as { tokens?: Token[] }).tokens ?? [])].flatMap((x) => tables([x])))
/// The code as the agent wrote it, also what is folded.
const codeAt = (text: string, n: number) => [...text.matchAll(/^( {0,3})(`{3,}|~{3,})[^\n]*\n([\s\S]*?)(?:^ {0,3}\2[`~]* *$|$(?![\s\S]))/gm)][n]?.[3].replace(/\n$/, '')

/// Belongs once in the window.
export function RightClick() {
  const [menu, setMenu] = useState<{ items: MenuItem[]; x: number; y: number; n: number } | null>(null)
  useEffect(() => {
    let n = 0
    const on = (e: MouseEvent) => {
      // A task or a project already opened its own menu.
      if (e.defaultPrevented) { setMenu(null); return }
      if ((e.target as Element).closest('.menu')) { e.preventDefault(); return }
      const key = !e.clientX && !e.clientY, r = (e.target as Element).getBoundingClientRect()
      const open = (items: MenuItem[]) => setMenu(items.length ? { items, x: key ? r.left + 20 : e.clientX, y: key ? Math.min(r.bottom, r.top + 40) : e.clientY, n: ++n } : null)
      const box = (e.target as Element).closest<Box>(BOX)
      // WebKit has a menu for this itself, with its spelling, and pasting from it needs no second yes. Two menus is one too many.
      if (box && !box.readOnly && !onWindows()) { setMenu(null); return }
      if (!box || box.readOnly || !spells()) { e.preventDefault(); open(itemsFor(e)); return }
      // The browser hears of this one. It never shows a menu of its own, but it tells the window what it would put right, a few
      // milliseconds later. The menu waits for that, so that nothing moves under your pointer.
      let done = false
      const show = (words: string[]) => { if (done) return; done = true; spelled = null; if (box.isConnected) open(inBox(box, words.slice(0, 5))) }
      spelled?.([]); spelled = show; setTimeout(show, 600, [])
    }
    addEventListener('contextmenu', on); return () => removeEventListener('contextmenu', on)
  }, [])
  // Above a dialog, such as a large picture, and a press in it leaves that dialog open.
  return menu && <div data-nested-dialog style={{ position: 'fixed', zIndex: 50 }}><Menu key={menu.n} className="at" label="What you can do here" style={{ left: menu.x, top: menu.y }} items={menu.items} close={() => setMenu(null)} /></div>
}
