import { keep, Signal } from './store'
import type { AgentKind, Effort, Id, Setting } from './types'

/// What new tasks of one project start with, from the settings of that project. What isn't here is the same as everywhere.
export type Own = { agent?: AgentKind; model?: string | null; effort?: Effort | null; setting?: Setting }
export const own = {
  all: keep.get<Record<Id, Own>>('project-starts', {}), s: new Signal(),
  of(project: Id): Own { return this.all[project] ?? {} },
  set(project: Id, o: Own) { const { [project]: _, ...rest } = this.all; this.all = Object.keys(o).length ? { ...rest, [project]: o } : rest; keep.set('project-starts', Object.keys(this.all).length ? this.all : null); this.s.fire() },
}
