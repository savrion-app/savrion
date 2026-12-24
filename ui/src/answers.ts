import { useState } from 'react'
import { allOf, partOf, tell, toTool, useGiven } from './ask'
import { going } from './going'
import { hold } from './nav-more'
import type { Given, Question, Task } from './types'
import { speak } from './ui'

/// Answering a question outside its chat: in the overview and the search window.

export function useAnswers(t: Task, q: Question) {
  const [given, setGiven] = useGiven(q), [sent, setSent] = useState(false)
  const part = partOf(q)
  const keepPart = (g: Given[]) => { setGiven(g); hold() }
  const give = async (g: Given) => {
    if (sent) return
    const all = allOf(q, given, g)
    if (all.length < q.parts.length) { keepPart(all); speak(q.parts[all.length].title); return }
    // At a limit of yours: you choose the agent first, and the move answers it.
    if (t.capped?.question === q.id && g.answers[0] === 'other') return going.set({ is: 'hand', task: t.id })
    setSent(true)
    if (!await tell({ cmd: 'task.answer', args: { task: t.id, question: q.id, given: all } })) setSent(false); else toTool(q, g)
  }
  return { p: q.parts[part], part, sent, give, back: part ? () => keepPart(given.slice(0, -1)) : null }
}
/// The question in one line, the same in every list.
export const asked = (q: Question) => (q.kind === 'plan' && !noPlan(q) ? 'Start with this plan?' : q.parts[partOf(q)].title)
/// What Claude wrote is short for a plan. Then its title says so, and it can be asked for the plan again.
export const noPlan = (q: Question) => q.kind === 'plan' && q.parts[0].answers.some((a) => a.id === 'plan-again')
