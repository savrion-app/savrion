import { Fragment, type ReactNode } from 'react'
import { code } from './shown'

/// In a diff only the signs that turn the order of the text around, because there others are common.
export const noTurns = (text: string) => text.replace(/[\u061C\u200E\u200F\u202A-\u202E\u2066-\u2069]/g, code)
/// A long run of empty lines or spaces becomes a few words, so that what stands behind it comes into view.
export const runs = (text: string): ReactNode[] => text.split(/(\n(?:[ \t]*\n){3,}| {20,})/).map((s, i) => {
  if (i % 2 === 0) return s
  const n = s.split('\n').length - 2
  return s[0] === '\n' ? <Fragment key={i}>{'\n'}<em>{n} empty lines</em>{'\n'}</Fragment> : <em key={i}> {s.length} spaces </em>
})
