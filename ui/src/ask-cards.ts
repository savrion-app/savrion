import { useEffect, useRef, useState } from 'react'
import { lately, sLately } from './ask'
import { base } from './kit/more'
import { shownName } from './shown'
import { shell, Signal, useSignal } from './store'
import type { Given, Problem, Question } from './types'

/// What the cards need that ask something or say that it stopped. They come after the first screen; ask.tsx still gives these on.

/// Runs only once at a time, so that a second press does nothing until the reply is there, and what it changed is on the screen.
export function useOnce(): [boolean, (f: () => Promise<unknown>) => void] {
  const [on, setOn] = useState(false), now = useRef(false)
  return [on, (f) => { if (now.current) return; now.current = true; setOn(true); void f().finally(() => setTimeout(() => { now.current = false; setOn(false) }, 400)) }]
}

// What was chosen for the first parts, while a later part is still open. The chat, the overview and the search share it.
const begun = new Map<string, Given[]>(), sBegun = new Signal(), none: Given[] = []
export function useGiven(q: Question): [Given[], (g: Given[]) => void] {
  useSignal(sBegun)
  return [begun.get(q.id) ?? none, (g) => { begun.set(q.id, g); sBegun.fire() }]
}
export const partOf = (q: Question) => Math.min(begun.get(q.id)?.length ?? 0, q.parts.length - 1)
/// Of a tool's form: these are an answer by themselves, also where more than one can be chosen.
export const alone = (id: string) => id === 'decline' || id === 'skip'
/// All answers so far. A tool's form is refused as a whole, so then the other parts aren't asked.
export const allOf = (q: Question, given: Given[], g: Given) => (g.answers.includes('decline') ? q.parts.map(() => g) : [...given, g])
/// After an answer to a tool: it has it already, so nothing can take it back. And a page opens when you said yes to that.
/// Only our own adapter makes answers with these names; an agent can't.
export const toTool = (q: Question, g: Given) => {
  if (q.kind !== 'choice' || !q.parts[0]?.answers.some((a) => a.id === 'decline')) return
  lately.until = 0; sLately.fire()
  const url = g.answers[0] === 'open-page' ? q.parts[0].answers.find((a) => a.id === 'open-page')?.line : null
  if (url && /^https:\/\//.test(url)) shell()?.openUrl(url)
}
/// Stopped or failed: what happened, what is kept, and what you can do.
/// Why it stopped is said once. When the engine wrote it in the chat, the card doesn't repeat it.
export const halt = (who: string, doing: string | null, why?: string | null, p?: Problem | null) =>
  why ? `${who} stopped` : p?.kind === 'engine_restarted' ? p.text : `You stopped ${who}${doing ? ` while it ${doing}` : ''}`

/// The 10 seconds before a merge. Counts by itself, so that nothing else is drawn again.
export function useLeft(until: string | undefined) {
  const [, tick] = useState(0), end = until ? Date.parse(until) : 0
  useEffect(() => { if (!until) return; const t = setInterval(() => tick((n) => n + 1), 200); return () => clearInterval(t) }, [until])
  return Math.max(0, end - Date.now())
}
export const doingOf = (kind: string, file: string | null) => kind === 'edit' && file ? `wrote ${shownName(base(file))}` : kind === 'command' ? 'ran a command' : kind === 'read' ? 'was reading' : null
