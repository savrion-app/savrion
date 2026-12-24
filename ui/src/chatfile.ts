import { base } from './kit/kit'
import { called } from './plain'
import type { Item, Row } from './rows'
import { shownName } from './shown'

/// A whole chat as one Markdown file that anybody can read, and what is taken out of it first. Read only when someone saves or copies a chat.

/// `folder`: where the task works. `homes`: folders of the user that are known, such as the one with Savrion's own data.
export type From = { title: string; agent: string; model: string; project: string; at: Date; id: string; folder?: string | null; homes: string[]; busy: boolean }

// ---------- what doesn't go along

const HID = '[hidden]'
/// They begin as keys of well-known services do.
const KEYS = /(?<![\w-])(?:sk-(?=[\w-]*\d)[\w-]{12,}|[spr]k_(?:live|test)_\w{8,}|gh[pousr]_\w{16,}|github_pat_\w{16,}|glpat-[\w-]{12,}|xox[a-z]-[\w-]{8,}|AKIA[A-Z\d]{12,}|AIza[\w-]{20,}|whsec_[\w+/=]{12,}|npm_\w{20,}|hf_\w{16,}|dop_v1_\w{16,}|eyJ[\w-]{8,}\.[\w-]+(?:\.[\w-]*)?)/g
const NAMED = /(?<![\w.-])([\w.-]{0,40}?(?:key|secret|token|passwd|password|passphrase|pwd|credential)s?["']?[ \t]{0,3}[=:][ \t]{0,3}["'`]?)([^\s"'`,;]{5,})/gi
/// A value behind a name such as API_KEY. Code that only reads one, such as `token = getToken()`, stays as it is.
const value = (name: string, v: string) => {
  if (/^[[<{$(]|[({]|^(?:process|os|env)\./.test(v)) return false
  const digit = /\d/.test(v), odd = digit || /[^A-Za-z.]/.test(v)
  return /^[A-Z][A-Z\d_]*["']?[ \t]*=/.test(name) ? odd || v.length >= 16 : /pass|pwd/i.test(name) ? odd : digit && /[A-Za-z]/.test(v) && v.length >= 16 && !/[\\/]/.test(v)
}
const plain = (s: string) => s.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
/// The user's own folder in every way it's written: C:\Users\sam, C:\\Users\\sam, /c/Users/sam, /home/sam.
const USER = String.raw`(?!(?:Public|Default|All Users|Shared)(?![\w-]))[^\s\\/:*?"<>|'\x60,;()[\]]+`
const HOMES = [String.raw`(?<![A-Za-z\d])[A-Za-z]:[\\/]{1,2}Users[\\/]{1,2}`, String.raw`(?<![\w.:/~-])(?:/mnt)?/[a-z]/Users/`, String.raw`(?<![\w.:/~-])/(?:Users|home)/`, String.raw`\\{2,4}wsl(?:\$|\.localhost)\\{1,2}[\w.-]+\\{1,2}home\\{1,2}`].map((s, i) => new RegExp(s + USER, i ? 'g' : 'gi'))
/// C:\Users\sam from any folder below it. Known ones first, because a name can have a space in it.
const homeIn = (folder: string) => /^[A-Za-z]:[\\/]+Users[\\/]+[^\\/]+(?=[\\/]|$)|^\/(?:Users|home)\/[^/]+(?=\/|$)/i.exec(folder)?.[0]
const anyway = (folder: string) => folder.split(/[\\/]+/).filter(Boolean).map(plain).join(String.raw`[\\/]{1,2}`)

export function safe(text: string, from: Pick<From, 'id' | 'folder' | 'homes'>): string {
  const homes = [...new Set([...from.homes, from.folder ?? ''].flatMap((f) => homeIn(f) ?? []))]
  let out = text
    .replace(/-----BEGIN [A-Z ]{0,30}PRIVATE KEY-----(?:[\w+/=\s\\:,-]{0,20000}?-----END [A-Z ]{0,30}PRIVATE KEY-----|(?:\s*[\w+/=]{16,})*)/g, HID)
    .replace(/\b([a-z][a-z\d+.-]{1,20}:\/\/)[^\s/:@]{0,200}:[^\s/@]{1,400}@/gi, `$1${HID}@`)
    .replace(KEYS, HID)
    .replace(/\b(Bearer|Basic)([ \t]+)(?=[\w+/.=-]*\d)[\w+/.=-]{16,}/gi, `$1$2${HID}`)
    .replace(NAMED, (all, name: string, v: string) => (value(name, v) ? name + HID : all))
  // Files of the project by their place in it, as the chat shows them.
  if (from.folder) out = out.replace(new RegExp(`(?<![\\w])${/^[\\/]/.test(from.folder) ? '/' : ''}${anyway(from.folder)}[\\\\/]{1,2}(?=[^\\s\\\\/])`, 'gi'), '')
  if (from.id) out = out.replace(new RegExp(String.raw`(?:(?<![A-Za-z\d])[A-Za-z]:|(?<![\w.:~-])(?=/))[^\r\n"'\x60<>|*?:]{0,300}?[\\/]copies[\\/]{1,2}${plain(from.id)}[\\/]{1,2}`, 'gi'), '')
  for (const h of homes) out = out.replace(new RegExp(`(?<![\\w])${h[0] === '/' ? '/' : ''}${anyway(h)}(?![\\w-])`, 'gi'), '~')
  for (const h of HOMES) out = out.replace(h, '~')
  return out
}

// ---------- the words

const day = (d: Date) => new Intl.DateTimeFormat('en-GB', { day: 'numeric', month: 'long', year: 'numeric' }).format(d)
const when = (at: string) => { const d = new Date(at); return Number.isNaN(+d) ? '' : `, ${day(d)} at ${new Intl.DateTimeFormat('en-GB', { hour: '2-digit', minute: '2-digit' }).format(d)}` }
/// Between code marks, also when the text has those itself.
const code = (s: string) => { const t = shownName(s.replace(/\s+/g, ' ').trim()), n = Math.max(0, ...[...t.matchAll(/`+/g)].map((m) => m[0].length)), q = '`'.repeat(n + 1); return n ? `${q} ${t} ${q}` : q + t + q }
/// A code block that was never closed, such as in an answer that was cut off, would take in the rest of the chat.
export function closed(text: string): string {
  let open = ''
  for (const l of text.split('\n')) { const m = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(l); if (!m) continue; if (!open) { if (m[1][0] !== '`' || !m[2].includes('`')) open = m[1] } else if (m[1][0] === open[0] && m[1].length >= open.length && !m[2].trim()) open = '' }
  return open ? `${text.trimEnd()}\n${open}` : text.trim()
}
const ENDS = { run: ' (still busy)', ok: '', fail: ' (failed)', cut: ' (cut off)', not: ' (not done)' }
const DID: Partial<Record<Extract<Item, { k: 'step' }>['step']['kind'], string>> = { edit: 'Changed ', read: 'Read ', command: 'Ran ' }
function item(x: Item): string {
  switch (x.k) {
    case 'note': return `\n${closed(x.text)}\n`
    case 'step': { const s = x.step, what = s.kind === 'edit' ? s.file ?? s.title : called(s), of = s.kind === 'page' || s.kind === 'make' || (s.kind === 'web' && !/^https?:/.test(what)) ? shownName(what) : (DID[s.kind] ?? '') + code(what); return `- ${s.why ? `${shownName(s.why)}: ` : ''}${of}${ENDS[x.state]}` }
    case 'helper': return `- Subagent: ${shownName(x.title)}${ENDS[x.state]}`
    // Its thinking isn't part of what was said.
    case 'think': return ''
  }
}
const names = (files: string[]) => files.map((f) => `\`${shownName(base(f.replace(/\\/g, '/')))}\``).join(', ')

export function chatFile(rows: Row[], from: From): string {
  const out: string[] = [`# ${shownName(from.title)}`, `${[from.project && `Project ${shownName(from.project)}`, `with ${from.agent}${from.model && from.model !== from.agent ? ` (${from.model})` : ''}`].filter(Boolean).join(', ').replace(/^w/, 'W')}. Saved from Savrion on ${day(from.at)}.${from.busy ? ` ${from.agent} was still working, so its last answer may be missing.` : ''}`]
  // One heading for all that the agent says and does until you speak again.
  let says = false
  const agent = () => { if (!says) { says = true; out.push(`## ${from.agent}`) } }
  for (const r of rows) switch (r.k) {
    case 'me': says = false; out.push('---', `## You${when(r.at)}`); if (r.text.trim()) out.push(closed(r.text)); if (r.files.length) out.push(`Files: ${names(r.files)}`); break
    case 'say': if (r.text.trim()) { agent(); out.push(closed(r.text)) } break
    case 'plan': agent(); out.push(`### ${shownName(r.title)}`, closed(r.text)); break
    case 'work': { const t = r.items.map(item).filter(Boolean).join('\n').replace(/\n{3,}/g, '\n\n').trim(); if (t) { if (!r.own) agent(); else out.push('Your own checks:'); out.push(t) } break }
    case 'line': { const t = shownName(`${r.soft} ${r.text}`.trim()); if (t) out.push(`*${t.replace(/([*_`\\])/g, '\\$1')}*`); if (r.icon === 'note' && r.raw) out.push(closed(r.raw)); break }
    case 'pics': if (r.files.length) { agent(); out.push(`Pictures: ${names(r.files)}`) } break
    // Getting the copy ready and the times under an answer say nothing about the talk.
    case 'ready': case 'foot': break
  }
  return safe(out.join('\n\n') + '\n', from)
}

/// The name that the window to save starts with: the title, without signs that a file name can't have.
export function fileName(title: string, from: Pick<From, 'id' | 'folder' | 'homes'>): string {
  const t = [...safe(title, from).replace(/[\u061C\u200B-\u200F\u202A-\u202E\u2060-\u206F\uFEFF]/g, '').replace(/[<>:"/\\|?*\p{Cc}]+/gu, ' ').replace(/\s+/g, ' ').trim()].slice(0, 80).join('').replace(/^\.+|[. ]+$/g, '')
  return `${!t || /^(?:con|prn|aux|nul|com\d|lpt\d)(?:\.|$)/i.test(t) ? `Chat ${t}`.trim() : t}.md`
}
