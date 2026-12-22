import { useEffect } from 'react'
import { agentName, sAny, useSignal, world } from './store'
import type { Task, TaskState } from './types'
import { speak, spoken, sSpeak } from './ui'

/// What to read out when a task gets here. Only what you'd want to know while you are elsewhere: a question, a failure and
/// something that is ready or answered. `was`: its state before, none for one that just came.
export function newsOf(t: Task, was: TaskState | undefined) {
  const who = agentName(t.agent), s = t.state
  if (t.deleted || s === was) return null
  switch (s) {
    case 'ready': return `${t.title} is ready`
    case 'failed': return `${t.title} failed`
    case 'question': return `${who} asks you something in ${t.title}`
    // Only after work: a chat from another program comes in answered, and undoing changes can turn done into answered.
    case 'done': case 'answered': return t.queue.some((q) => q.offline) ? null : was === 'working' || was === 'starting' || was === 'question' ? (s === 'done' ? `${who} finished ${t.title}` : `${who} answered in ${t.title}`) : null
    default: return null
  }
}

export function Speak() {
  useSignal(sSpeak)
  useEffect(() => {
    const was = new Map<string, TaskState>()
    const look = (first: boolean) => {
      const said: string[] = []
      for (const t of world.tasks.values()) {
        const now = first ? null : newsOf(t, was.get(t.id))
        if (now) said.push(now)
        was.set(t.id, t.state)
      }
      if (said.length) speak(said.join('. '))
    }
    // This can come after the engine told how everything stands, and that is no news either way.
    let first = !world.ready
    if (!first) look(true)
    return sAny.sub(() => { look(first); first = false })
  }, [])
  return <div className="hidden" aria-live="polite">{spoken}</div>
}
