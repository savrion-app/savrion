import type { Id } from './types'

/// What stands next to each other once a terminal opened: at the end of a split, in the place of one that ended, or alone.
export const placed = (panes: Id[], id: Id, o: { split?: boolean; instead?: Id }): Id[] =>
  o.split ? [...panes, id] : o.instead && panes.includes(o.instead) ? panes.map((x) => (x === o.instead ? id : x)) : [id]
