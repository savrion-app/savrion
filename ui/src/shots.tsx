import { openInAll } from './answerpic'
import { Icon } from './kit/kit'
import { picsOf, Thumb } from './pictures'
import type { Item, Row } from './rows'
import { type Chat } from './store'

/// So many from tools stay in sight under folded work: an agent can look at the same page a hundred times. Unfolded, and large,
/// all of them are there.
const FEW = 6

/// Pictures that the agent made, looked at or got from a tool, small. A click shows one large, with the other pictures of the
/// chat. `folded`: of all the steps together. Then the page in the browser tab shows as it was at the end, not once for each click.
export function Shots({ of, chat, folded }: { of: (Item | Row)[]; chat: Chat; folded?: boolean }) {
  const page = of.findLast((x) => x.k === 'step' && x.step.kind === 'page' && x.state === 'ok' && x.step.file)
  const early = new Set(folded ? of.flatMap((x) => (x.k === 'step' ? x.pics?.files ?? [] : [])).slice(0, -FEW) : [])
  const list = of.filter((x) => !(folded && x.k === 'step' && x.step.kind === 'page') || x === page).flatMap((x) => picsOf(x, chat.task)).filter((x) => !early.has(x.path))
  const why = folded ? [] : of.flatMap((x) => (x.k === 'step' ? x.pics?.why : x.k === 'pics' ? x.why : null) ?? [])
  if (!list.length && !why.length) return null
  return <div className="shots">
    {list.map((p, i) => <Thumb key={i} p={p} open={() => openInAll(chat, p)} />)}
    {why.map((t) => <span key={t} className="pic-no" title={t}><Icon n="image" z={14} /><span>{t}</span></span>)}
  </div>
}
