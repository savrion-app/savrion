import { Component, type ReactNode } from 'react'
import { B, cx } from './kit/kit'
import { stayAway, tryAgain } from './part'
import { keep, shell } from './store'
import { settings } from './theme'
import { leave, messages } from './ui'

/// When one part of the window can't be drawn, the rest still works. Each part gets one of these around it, and one stands around
/// everything. Nothing here uses the parts themselves, because those may be what broke.

type Part = 'screen' | 'page' | 'side' | 'bar' | 'extra' | 'whole'
type Props = { children: ReactNode; part?: Part; name?: string; /** Something new here means another try. */ at?: string; /** Only for `extra`: closes what can't be drawn. */ off?: () => void; /** Only for `extra`: what stands there instead. */ or?: ReactNode }

const wins = () => <div className="wins">{([['Minimise', 'M0 5h10', 'minimise'], ['Maximise', 'M.5 .5h9v9h-9z', 'maximise'], ['Close', 'M.5 .5l9 9M9.5 .5l-9 9', 'close']] as const).map(([l, d, f]) =>
  <button key={l} type="button" className={cx('win', f === 'close' && 'close')} aria-label={l} tabIndex={-1} data-snap={f === 'maximise' || undefined} onClick={() => shell()?.window[f]()}><svg aria-hidden width="10" height="10" viewBox="0 0 10 10" fill="none" stroke="currentColor"><path d={d} /></svg></button>)}</div>

const bare = () => <header className="title" data-tauri-drag-region><div className="title-l" data-tauri-drag-region />{wins()}</header>

/// The last known list is drawn before the engine answers. When that is what can't be drawn, it must not come back, and neither
/// must the screen that was open when the window breaks again right away.
function again() {
  keep.set('world', null)
  if (performance.now() < 10_000) keep.set('view', null)
  location.reload()
}
const raw = (e: Error) => <details className="broke"><summary>Details</summary><pre className="raw" tabIndex={0}>{e.message}</pre></details>

export class Safe extends Component<Props, { e: Error | null }> {
  state = { e: null as Error | null }
  static getDerivedStateFromError = (e: unknown) => ({ e: e instanceof Error ? e : new Error(String(e)) })
  back?: () => void
  tried = 0
  retry = () => { this.tried++; this.setState({ e: null }) }
  componentDidCatch() {
    const { part, off } = this.props; if (part !== 'extra') return
    // What failed is forgotten here too, so that opening it again reads it again.
    if (off) { off(); tryAgain(); this.retry() } else { this.back?.(); this.back = stayAway(this.retry) }
  }
  // Another screen while all is well: a later fault starts with a first try again. The line of the messages stays until their file is
  // really there, or it would go away for a moment at each screen, and take the focus with it.
  componentDidUpdate(was: Props) { if (was.at !== this.props.at) { if (!this.state.e) this.tried = 0; else if (this.props.or) void messages().catch(() => {}); else { tryAgain(); this.setState({ e: null }) } } }
  componentWillUnmount() { this.back?.() }
  render() {
    const { e } = this.state, retry = () => { tryAgain(); this.retry() }
    if (!e) return <><Trip name={this.props.name} />{this.props.children}</>
    // The page of Linux keeps a file that it couldn't read for broken as long as the window stands. Then only loading it again helps.
    const more = this.tried > 0, press = more ? again : retry, word = (t: string) => (more ? 'Load the window again' : t)
    switch (this.props.part) {
      case 'extra': return this.props.or ?? null
      case 'bar': return <header className="title" data-tauri-drag-region><div className="title-l" data-tauri-drag-region><span className="soft">This bar can’t be shown.</span><B k="gho" h={26} onClick={press}>{word('Try again')}</B></div>{wins()}</header>
      case 'side': return <aside className="side" aria-label="Tasks" data-part="side">{settings.sidebar === 'right' && <div className="side-t" data-tauri-drag-region><b data-tauri-drag-region />{wins()}</div>}<div className="empty" role="alert"><p>Your tasks can’t be shown here. They are safe, and agents go on.</p><B onClick={press}>{word('Try again')}</B>{raw(e)}</div></aside>
      case 'page': return <main className="app first-app">{bare()}<div className="empty" role="alert"><p>This page broke. Your chats and settings are safe.</p><B k="pri" onClick={press}>{word('Open it again')}</B> <B onClick={leave}>Back</B>{raw(e)}</div></main>
      case 'whole': return <main className="app first-app">{bare()}<div className="empty" role="alert"><p>The window can’t be shown. Your chats and files are safe, and agents go on.</p><B data-first autoFocus k="pri" onClick={again}>Load the window again</B>{raw(e)}</div></main>
      default: return <div className="empty" role="alert"><p>This screen broke. Your chat and files are safe.</p><B k="pri" onClick={press}>{word('Open it again')}</B>{raw(e)}</div>
    }
  }
}
/// Lets a test break one part. The real app doesn't have this.
const Trip = ({ name }: { name?: string }) => {
  if (import.meta.env.MODE === 'demo' && name && (window as { breaks?: string }).breaks === name) throw new Error(`${name} broke`)
  return null
}
