import { Fragment, type ReactNode } from 'react'

/// Signs that you can't see, that only look like a space, or that change the order of the text. In a command, a path or a file name
/// they could hide what really happens, so there they are shown as their code.
const HIDDEN = /[\0-\x08\x0B-\x1F\x7F-\xA0\xAD\u034F\u061C\u115F\u1160\u1680\u17B4\u17B5\u180B-\u180F\u2000-\u200F\u2028-\u202F\u205F-\u206F\u2800\u3000\u3164\uFE00-\uFE0F\uFEFF\uFFA0\uFFF0-\uFFFB\uD800-\uDFFF\u{1D173}-\u{1D17A}\u{E0000}-\u{E0FFF}]/gu
const code = (c: string) => `[U+${c.codePointAt(0)!.toString(16).toUpperCase().padStart(4, '0')}]`
/// A command may have several lines. A path or a name never has.
export const shown = (text: string) => text.replace(/\r\n/g, '\n').replace(HIDDEN, code)
export const shownName = (text: string) => shown(text).replace(/[\t\n]/g, code)
/// For names you gave and for words between the text: emoji of several signs, such as ❤️ and 👩‍💻, stay whole. Nothing can hide
/// inside one. A command or a path never goes through here.
const EMOJI = new RegExp('(\\p{RGI_Emoji})', 'v')
export const shownText = (text: string) => text.split(EMOJI).map((s, i) => (i % 2 ? s : shownName(s))).join('')
/// In a diff only the signs that turn the order of the text around, because there others are common.
export const noTurns = (text: string) => text.replace(/[\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/g, code)

/// A long run of empty lines or spaces becomes a few words, so that what stands behind it comes into view.
export const runs = (text: string): ReactNode[] => text.split(/(\n(?:[ \t]*\n){3,}| {20,})/).map((s, i) => {
  if (i % 2 === 0) return s
  const n = s.split('\n').length - 2
  return s[0] === '\n' ? <Fragment key={i}>{'\n'}<em>{n} empty lines</em>{'\n'}</Fragment> : <em key={i}> {s.length} spaces </em>
})
