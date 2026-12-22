import type { ReactNode } from 'react'
import { useOnline, WAITS } from './firstrun'
import { Icon } from './kit/kit'
import type { Task } from './types'
import './offline.css'

/// What a screen says while this computer has no internet, with the check and the words of the first start. It comes and goes by
/// itself. Only this check says "offline": a server that doesn't answer is something else, and then its name stands there.

/// Above the message box. The engine keeps a message for an agent that needs the internet (`task/offline.rs`), and looks by itself
/// whether there is any. One for a model on this computer goes on, and so does one for a task on another computer.
export const Offline = ({ task: t }: { task: Task }) => {
  const known = t.agent === 'claude' || t.agent === 'codex' || t.agent === 'fake'
  return useOnline() ? null : <div className="off-l" role="status"><Icon n="globe" z={14} /><span><b>You’re offline</b> {t.spot ? 'This task works on another computer, which may be out of reach now.' : known ? WAITS : 'An agent that needs the internet waits until you’re back. A model on this computer goes on.'}</span></div>
}
/// The same as a line at the top of a page.
export const OfflineRow = ({ text }: { text: ReactNode }) => (useOnline() ? null : <div className="ov-strip off-r" data-row=":offline" role="status"><span className="dim"><Icon n="globe" z={14} /></span><b>You’re offline</b><span>{text}</span></div>)
