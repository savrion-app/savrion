import type { Tokens } from 'marked'
import { useState } from 'react'
import { createPortal } from 'react-dom'
import { B, Dialog, Menu } from './kit/kit'
import { trust } from './md'
import { shownName } from './shown'
import { shell } from './store'
import { copyTable } from './table'

/// What an answer only needs now and then.

/// Asks before a website opens that you never went to from here.
export const AskSite = ({ href, close }: { href: string; close: () => void }) => createPortal(<Dialog label="Open this website?" className="ask" close={close}><h2>Open this website?</h2><p className="addr">{shownName(href)}</p>
  <div className="acts"><B data-first h={34} onClick={close}>Cancel</B><B h={34} onClick={() => { trust(href); close(); shell()?.openUrl(href) }}>Open</B></div></Dialog>, document.querySelector('.app') ?? document.body)

const toTable = (t: Tokens.Table, how: 'excel' | 'chat') => void copyTable(t, how)
/// Both ways to copy a table, also for the right click.
export const tableItems = (t: Tokens.Table) => [
  { t: 'Copy the table', sub: 'For Excel, Word or a mail', icon: 'copy', do: () => toTable(t, 'excel') }, { t: 'Copy as text', sub: 'Stays straight in WhatsApp, Slack and Teams', icon: 'message-square', do: () => toTable(t, 'chat') }] as const
/// The button next to a table. Its menu lies outside the chat, where nothing cuts it off.
export function CopyTable({ t }: { t: Tokens.Table }) {
  const [at, setAt] = useState<{ left: number; top: number } | null>(null)
  return <><B k="gho" h={26} icon="copy" lab="Copy the table" className="table-c" aria-haspopup="menu" aria-expanded={!!at} onClick={(e) => { const r = e.currentTarget.getBoundingClientRect(); setAt(at ? null : { left: r.left, top: r.bottom + 4 }) }} />
    {at && createPortal(<Menu className="at" label="Copy the table" style={at} items={[...tableItems(t)]} close={() => setAt(null)} />, document.querySelector('.app') ?? document.body)}</>
}
