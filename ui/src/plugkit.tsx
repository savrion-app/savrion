import type { ReactNode } from 'react'
import { cx, Icon } from './kit/kit'

/// What the pages on the Plugins screen are made of.

/// A group of the page, as in Settings: a grey heading, then rows split by hairlines.
export const Sec = ({ t, act, children }: { t: string; act?: ReactNode; children: ReactNode }) => <section className="pl-sec" aria-label={t}><div className="pl-sh"><h3>{t}</h3>{act}</div>{children}</section>
/// A row: what it is on the left, in two lines, and a value or a control on the right.
export const Ln = ({ t, note, children, open, kv, ctl }: { t: ReactNode; note?: ReactNode; children?: ReactNode; open?: () => void; kv?: boolean; ctl?: boolean }) => {
  const inside = <><span className="pl-lt"><b>{t}</b>{note && <small>{note}</small>}</span>{children}{open && <Icon n="chevron-right" z={14} className="pl-go" />}</>
  return open ? <button type="button" className={cx('pl-ln to', kv && 'kv')} onClick={open}>{inside}</button> : <div className={cx('pl-ln', kv && 'kv', ctl && 'ctl')}>{inside}</div>
}
