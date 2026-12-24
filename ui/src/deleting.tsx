import { ago, B, count, Dialog, Icon, Mark } from './kit/kit'
import { Pm } from './kit/more'
import { shownName } from './shown'
import { busy, stoppable, world } from './store'
import { ask, drop, left } from './tasks'
import { day } from './tasks-more'
import type { Task } from './types'
import { go } from './ui'

/// Asks before tasks are deleted that have work in them: what goes, what stays, and that you can take it back.
export function DeletingDialog({ asking }: { asking: Task[] }) {
  // What the agent did since the question came up counts too.
  const ts = asking.map((t) => world.tasks.get(t.id)).filter((t): t is Task => !!t && !t.deleted), t = ts[0], close = () => ask([])
  if (!t) return null
  const one = ts.length === 1, works = ts.filter(busy).length, lost = ts.filter(left), n = lost.reduce((s, x) => s + x.lines.files, 0), folder = shownName(world.projects.get(t.project)?.folder ?? '')
  const title = one ? `Delete “${t.title}”?` : `Delete ${count(ts.length, 'task')}?`, long = ago(t.created)
  const state = one ? `It started ${long === 'now' ? 'just now' : `${long} ago`}${works ? ' and is working now' : ''}. Nothing in it is merged.` : `${works ? `${works === ts.length ? 'All of them are' : works === 1 ? 'One of them is' : `${works} of them are`} working now. ` : ''}${lost.length === 1 ? 'One has' : `${lost.length} have`} changes that aren’t merged.`
  return <Dialog label={title} close={close} className="going">
    <h2 dir="auto" title={title}>{title}</h2><p>{state}</p>
    <h3>This goes</h3>
    <dl>
      <div><Mark s="warn" z={16} /><dt>Changes not merged</dt><dd>In {count(n, 'file')} <Pm a={lost.reduce((s, x) => s + x.lines.added, 0)} d={lost.reduce((s, x) => s + x.lines.removed, 0)} /></dd>{one && <B k="gho" onClick={() => { close(); go({ at: 'review', task: t.id }) }}>See them</B>}</div>
      <div><Icon n="message-square" /><dt>{one ? 'The chat' : 'The chats'}</dt><dd className={one ? undefined : 'names'} dir="auto" title={one ? undefined : ts.map((x) => x.title).join('\n')}>{one ? 'With everything you and the agent wrote' : ts.map((x) => x.title).join(', ')}</dd></div>
      <div><Icon n="layers" /><dt>{one ? 'Its copy of the code' : 'Their copies of the code'}</dt><dd>{one ? 'The agent worked in it' : 'The agents worked in them'}</dd></div>
    </dl>
    <h3>This stays</h3>
    <dl><div><Icon n="folder" /><dt>{one || new Set(ts.map((x) => x.project)).size === 1 ? 'Your own folder' : 'Your own folders'}</dt><dd title={folder}>{one ? `This task never touched ${folder}` : 'These tasks never touched that'}</dd></div></dl>
    <div className="going-u"><Icon n="history" /><span><b>You can undo this until {day(Date.now())}</b><small>Find {one ? 'it' : 'them'} with Search and bring {one ? 'it' : 'them'} back.</small></span></div>
    <div className="acts"><B h={32} onClick={() => { close(); void drop(ts) }}>{ts.some(stoppable) ? 'Stop and delete' : one ? 'Delete the task' : `Delete ${count(ts.length, 'task')}`}</B><B data-first k="pri" h={32} keys="Esc" onClick={close}>Keep {one ? 'it' : 'them'}</B></div>
  </Dialog>
}
