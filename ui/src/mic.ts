import { Signal } from './store'

/// Speaking a message, for the message box: whether this computer can, and in which box it goes on. The rest is in dictation.ts,
/// which is read once the first screen is there.
export const mic = {
  /** There is a microphone, and the program that writes it down. */ can: false,
  /** The box it goes on in: the id of its draft. */ at: null as string | null,
  /** What it does there. `card`: the first time, or a download. `busy`: it listens or writes down. `trouble`: it says what went wrong. */ is: null as 'card' | 'busy' | 'trouble' | null,
  /** Starts in this box, or stops there. `give` puts the words in it. `key`: by its key, which can be held down. */ press: undefined as ((id: string, give: (words: string) => void, key?: boolean) => void) | undefined,
  /** The box goes away. What was said so far still comes. */ leave: undefined as (() => void) | undefined,
  s: new Signal(),
}

/// Words that were spoken, made to fit between what stands before and after the cursor.
export function fitted(before: string, words: string, after: string) {
  const w = words.trim()
  if (!w) return ''
  return (/[^\s([{"'“‘/]$/.test(before) ? ' ' : '') + w + (/^[^\s.,;:!?)\]}"'”’]/.test(after) ? ' ' : '')
}
