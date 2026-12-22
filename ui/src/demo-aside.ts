import type { Change, Reply, Request, Task } from './types'

/// Questions on the side, a suggested next message, and going on after a restart. Like demo.ts it's never part of the real app.
/// ?guess (with ?full): the agent of “Where do we round prices?” sent a suggestion. ?guess&long: a very long one. ?asidefails: the first answer doesn't come.

type Needs = { on: (k: string) => boolean; tasks: () => Task[]; changes: (...c: Change[]) => void; used: (t: Task) => void; wait: (ms: number) => Promise<unknown>; no: (text: string) => never }
export function asideDemo({ on, tasks, changes, used, wait, no }: Needs) {
  const stopped = new Set<string>(); let again = false, failed = false
  const guess = (title: string, text: string) => { const t = tasks().find((x) => x.title.startsWith(title)); if (t) changes({ is: 'suggested', task: t.id, text }) }
  return {
    fill: () => { if (on('guess')) setTimeout(() => guess('Where do we round', on('long') ? 'Now add tests for the empty cart, the coupon that ran out and the shop that is closed, and run all of them '.repeat(3).trim() : 'Now add a test for the empty cart'), 400) },
    async answer(r: Request): Promise<Reply | null> {
      switch (r.cmd) {
        case 'again.read': return { is: 'again', on: again }
        case 'again.set': again = r.args.on; return { is: 'again', on: again }
        case 'aside.stop': stopped.add(r.args.id); return { is: 'done' }
        case 'aside.ask': {
          const { id, before } = r.args, look = async (ms: number) => { for (let i = 0; i < ms; i += 40) { if (stopped.has(id)) no('You stopped this.'); await wait(40) } }
          await look(500)
          if (on('asidefails') && !failed) { failed = true; no('The agent stopped before it answered.') }
          changes({ is: 'aside', id, add: '', doing: 'src/cart.js' }); await look(700)
          const text = before.length ? 'No. `total()` runs once per order, so one more line there costs nothing you would notice.' : 'Because `applyCoupon` ran **twice**: once when the cart opened, and once more in `total()`.\n\nThe fix leaves only the one in `total()`, so:\n\n- a coupon counts once\n- an empty cart stays at 0'
          for (let i = 0; i < text.length; i += 9) { changes({ is: 'aside', id, add: text.slice(i, i + 9), doing: null }); await look(40) }
          const t = tasks().find((x) => x.id === r.args.task); if (t) used(t)
          return { is: 'aside', text, input: 640, cached: 48_200, output: 118 }
        }
        default: return null
      }
    },
  }
}
