import type { ReactNode } from 'react'
import { useOnline } from './firstrun'
import { Icon } from './kit/kit'
import './offline.css'

/// What a screen says while this computer has no internet, with the check and the words of the first start. It comes and goes by
/// itself. Only this check says "offline": a server that doesn't answer is something else, and then its name stands there.

/// Above the message box. A message that is sent now isn't kept for later: the agent tries it, and stops when it can't reach its
/// servers. So this says what helps instead of promising that it waits.
export const Offline = () => (useOnline() ? null : <div className="off-l" role="status"><Icon n="globe" z={14} /><span><b>You’re offline</b> Agents need the internet to answer. Write now and send it when you’re back.</span></div>)
/// The same as a line at the top of a page.
export const OfflineRow = ({ text }: { text: ReactNode }) => (useOnline() ? null : <div className="ov-strip off-r" data-row=":offline" role="status"><span className="dim"><Icon n="globe" z={14} /></span><b>You’re offline</b><span>{text}</span></div>)
