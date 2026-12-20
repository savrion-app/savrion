import type { ReactNode } from 'react'
import { cx } from './kit'

/// When there is nothing to show: one short title, at most one line of help, and the one thing to do next.
/// `page` fills a whole page and stands in its middle; `low` is a quiet line in a list, such as a search without a result.
export const Empty = ({ t, help, act, k, live }: { t: ReactNode; help?: ReactNode; act?: ReactNode; k?: 'page' | 'low'; live?: boolean }) =>
  <div className={cx('blank', k)} role={live ? 'status' : undefined}><b className="blank-t" dir="auto">{t}</b>{help && <p className="blank-h">{help}</p>}{act && <div className="blank-a">{act}</div>}</div>
