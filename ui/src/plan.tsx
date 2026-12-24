import { useEffect, useMemo, useRef, useState } from 'react'
import { planOf, usePlanEdit } from './ask-more'
import { B, cx } from './kit/kit'
import { base } from './kit/more'
import { inline, Linked } from './linked'
import { Markdown } from './md'
import { shown, shownName } from './shown'
import { type Chat, useTask } from './store'

/// A plan of the agent in the chat, step by step. While it's open you can say something about every step.
export function PlanRow({ title, text, chat }: { title: string; text: string; chat: Chat }) {
  const task = useTask(chat.task), q = task?.question, live = q?.kind === 'plan' && q.parts[0]?.line === text ? q : null
  const plan = useMemo(() => planOf(text), [text]), [e, edit] = usePlanEdit(live?.id ?? '')
  if (!plan) return <div className="say plan"><h3 dir="auto">{title}</h3><Markdown text={text} /></div>
  return <div className="say plan">
    <h3 dir="auto">{title}</h3>{plan.intro && <Markdown text={plan.intro} />}
    <ol className="psteps">{plan.steps.map((s, i) => {
      const out = live && e.out.has(i), note = live ? e.notes.get(i) ?? '' : '', writing = live && e.editing === i
      return <li key={i} className={cx('pstep', out && 'left', live && 'live')}>
        <span className="pn">{i + 1}</span>
        <span className="pt" dir="auto"><b>{inline(s.title)}</b> {inline(s.rest)}{out && <em> Left out</em>}</span>
        <span className="pr">{s.file && <code className="pf" title={shown(s.file)}>{shownName(base(s.file))}</code>}
          {live && <span className="pa">{!out && <B k="gho" h={26} icon="message-square" onClick={() => edit((x) => { x.editing = i })}>{note.trim() ? 'Edit comment' : 'Comment'}</B>}
            <B k="gho" h={26} aria-pressed={!!out} onClick={() => edit((x) => { if (!x.out.delete(i)) x.out.add(i) })}>{out ? 'Put back' : 'Leave out'}</B></span>}</span>
        {writing ? <PlanNote text={note} title={s.title} done={(t) => edit((x) => { if (t.trim()) x.notes.set(i, t); else x.notes.delete(i); x.editing = null })} />
          : note.trim() && !out ? <div className="pnote"><i>You</i><span dir="auto"><Linked text={note} /></span><B k="gho" h={24} icon="pencil" lab="Edit the comment" onClick={() => edit((x) => { x.editing = i })} /><B k="gho" h={24} icon="x" lab="Remove the comment" onClick={() => edit((x) => { x.notes.delete(i) })} /></div> : null}
      </li>
    })}</ol>
    {plan.outro && <Markdown text={plan.outro} />}
  </div>
}
function PlanNote({ text, title, done }: { text: string; title: string; done: (t: string) => void }) {
  const [t, setT] = useState(text), el = useRef<HTMLTextAreaElement>(null)
  useEffect(() => el.current?.focus(), [])
  return <div className="pnote on"><i>You</i><textarea ref={el} rows={1} dir="auto" value={t} aria-label={`Comment on “${title.replace(/`/g, '')}”`} placeholder="What should be different in this step?" onChange={(e) => setT(e.target.value)} onBlur={() => done(t)}
    onKeyDown={(e) => { if (e.nativeEvent.isComposing) return; if ((e.key === 'Enter' && !e.shiftKey) || e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); done(e.key === 'Escape' && !text ? '' : t) } }} /><small>Enter keeps it</small></div>
}
