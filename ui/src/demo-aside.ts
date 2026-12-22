import type { Change, Reply, Request, Task } from './types'

/// Questions on the side, a suggested next message. Like demo.ts it's never part of the real app.
/// ?guess (with ?full): the agent of “Where do we round prices?” sent a suggestion. ?guess&long: a very long one. ?asidefails: the first answer doesn't come.

type Needs = { on: (k: string) => boolean; tasks: () => Task[]; changes: (...c: Change[]) => void; used: (t: Task) => void; wait: (ms: number) => Promise<unknown>; no: (text: string) => never }
export function asideDemo({ on, tasks, changes }: Needs) {
  const guess = (title: string, text: string) => { const t = tasks().find((x) => x.title.startsWith(title)); if (t) changes({ is: 'suggested', task: t.id, text }) }
  return {
    fill: () => { if (on('guess')) setTimeout(() => guess('Where do we round', on('long') ? 'Now add tests for the empty cart, the coupon that ran out and the shop that is closed, and run all of them '.repeat(3).trim() : 'Now add a test for the empty cart'), 400) },
    async answer(r: Request): Promise<Reply | null> {
      switch (r.cmd) {
        default: return null
      }
    },
  }
}
