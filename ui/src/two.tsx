import './two.css'
import { tell, unanswered } from './ask'
import { place } from './beside'
import type { Also, Choice } from './composer'
import { AgentLogo, B } from './kit/kit'
import type { Hold } from './prompt'
import { scheduledVersion } from './schedule-loader'
import { spots } from './spots'
import { agentName, elsewhere, keep, modelLabel, useWorld, world } from './store'
import type { Call, Problem, Project, WorksIn } from './types'
import { fits, go, say } from './ui'
import { atBranch, setBegins } from './works'

/// Asking two agents at once: the same message starts two ordinary tasks, one for each, that open side by side.
/// The engine has no compare of its own yet, so nothing here is more than two tasks.

type First = Extract<Call, { cmd: 'task.start' }>['args']
const named = (c: Also) => modelLabel(c.agent, c.model, null) || agentName(c.agent)

/// Above the box, while two are chosen: one quiet line with what will happen, what it costs, and the way back to one.
export function TwoLine({ first, also, project, works, drop }: { first: Choice; also: Also; project?: Project; works: WorksIn; drop: () => void }) {
  useWorld()
  return <div className="mode-l two-r" role="status">
    <span className="two-l"><AgentLogo a={first.agent} z={16} /><AgentLogo a={also.agent} z={16} /></span>
    <span><b>Starts 2 tasks</b>{named(first)} and {named(also)}, so it costs as two{works === 'folder' && project ? '. Both change this folder' : ''}</span>
    <B k="gho" icon="x" lab="Ask only one" onClick={drop} />
  </div>
}

/// Starts both. What one of them can't, it says by itself; the other goes on. Gives true when at least one started.
/// 'unsure': no answer came, because Savrion restarted, so both may have started all the same. `args.send` is the number of the first.
/// `here`: you're still on the page you sent it from. Otherwise both wait in the sidebar, and you stay where you went.
export async function startTwo(said: First, also: Also & { account: string | null }, hold: Hold | null | undefined, here: () => boolean): Promise<boolean | 'unsure'> {
  if (hold || scheduledVersion() !== null) { say('A message for later starts one task. Remove the second agent in the model menu first'); return false }
  if (spots.to) { say('Two agents at once only works on this computer. Remove the second one in the model menu, or choose this computer under the box'); return false }
  const args = atBranch(said), { subagent_model: _, ...rest } = args
  // Each has a number of its own, so that a start the engine kept is found again.
  const lost: Also[] = [], start = (a: First, who: Also) => tell({ cmd: 'task.start', args: { ...a, send: a.send ?? crypto.randomUUID() } }, undefined, (p: Problem) => { if (unanswered(p)) lost.push(who); else say(p.text, { bad: true }) })
  const [x, y] = await Promise.all([start(args, { agent: args.agent, model: args.model, effort: args.effort }), start({ ...rest, ...also, send: undefined }, also)])
  const ids = [x, y].flatMap((r) => (r?.is === 'task' ? [(world.tasks.has(r.task.id) || world.tasks.set(r.task.id, r.task), r.task.id)] : []))
  if (!ids.length) { if (lost.length) say('Savrion restarted while it started these. Your message is kept under New task, so it isn’t sent twice'); return lost.length ? 'unsure' : false }
  keep.set('project', args.project); setBegins(args.project, null)
  // One started and the other gave no answer: it may be there too, so it isn't sent again by itself.
  if (lost.length) say(`Savrion restarted while ${named(lost[0])} started. Look in the sidebar before you ask it again`)
  if (!here() || elsewhere(ids[0])) { if (!lost.length) say(ids[1] ? 'Both started. They’re in the sidebar' : 'It started. It’s in the sidebar'); return true }
  go({ at: 'chat', task: ids[0] })
  // Next to each other when there is room. In a narrow window the other one waits in the sidebar.
  if (ids[1]) { if (fits() > 1 && !elsewhere(ids[1])) setTimeout(() => place(ids[1])); else say(`${agentName(also.agent)} works on it too, in the sidebar`) }
  return true
}
