import { helperModels, validHelper } from './helper-model'
import { tell } from './ask'
import type { Task, Queued } from './types'
import { createRoot } from 'react-dom/client'
import { accountName } from './accounts'
import { B, Dialog } from './kit/kit'
import type { Hold } from './prompt'
import { accountInfo, localTime, reviewState, scheduledDraft, scheduledStorage } from './schedule'
import { destinationKey, scheduledVersion } from './schedule-loader'
import { type Destination, type First, reviewFirst } from './schedule-approval'
import { shownName } from './shown'
import { agentName, effortName, settingName, world } from './store'
import { say } from './ui'
import { usePassed } from './schedule-time'

function destination(a: First): Destination | null {
  const project = world.projects.get(a.project), agent = world.agents.find(x => x.kind === a.agent)
  const account = accountInfo(agent, a.account ?? '')
  if ((a.project && !project) || !account || account.signed_in === false) return null
  // Resolve the exact choice again on approval. The picker's default would change the request.
  const matches = account.models.filter(m => m.id === a.model), model = matches[0]
  if (a.model === null ? account.models.some(m => m.default) : matches.length !== 1) return null
  if (a.effort === null ? model?.efforts.length : !model?.efforts.includes(a.effort)) return null
  const helper = a.subagent_model ? helperModels(a.agent, a.account ?? '').find(m => m.id === a.subagent_model)?.name : undefined
  if (a.subagent_model && !helper) return null
  return { helper, folder: project?.folder ?? '', agent: agentName(a.agent), account: accountName(a.agent, a.account ?? ''), modelName: model?.name ?? null }
}

function Actions({ hold, finish }: { hold: Hold | null; finish: (ok: boolean) => void }) {
  const passed = usePassed(hold ? Date.parse(hold.until ?? '') : undefined)
  return <>
    {hold?.until && <p>{localTime(new Date(hold.until), 'full')}</p>}
    {passed && <p role="status">That time has passed. Cancel to choose a new time.</p>}
    <div className="acts">
      <B data-first data-cancel-schedule k="gho" onClick={() => finish(false)}>Cancel</B>
      <span className="gap" />
      <B data-approve-schedule k="pri" off={passed} onClick={() => finish(true)}>{hold ? 'Schedule' : 'Send now'}</B>
    </div>
  </>
}

function confirm(a: First, where: Destination, hold: Hold | null, uncertain = false) {
  return new Promise<boolean>(resolve => {
    const host = document.body.appendChild(document.createElement('div')), root = createRoot(host)
    host.dataset.nestedDialog = ''
    const finish = (ok: boolean) => { root.unmount(); host.remove(); resolve(ok) }
    const title = hold ? 'Schedule this message?' : 'Send this message now?'
    const access = a.setting === 'plan_first' ? a.after_plan : a.setting
    const model = where.modelName && where.modelName !== a.model ? `${where.modelName} (${a.model})` : a.model ?? 'Default model'
    root.render(<Dialog className="schedule-review" label={title} close={() => finish(false)}>
      <h2>{title}</h2>
      <p className="addr" dir="ltr">{where.folder ? shownName(where.folder) : 'No folder'}</p>
      <p>{shownName(where.agent)} · {shownName(where.account)} · {shownName(model)}{a.effort && ` · ${effortName[a.effort]} effort`} · {settingName[a.setting]}</p>
      {where.helper && <p>Subagents · {shownName(where.helper)}</p>}
      {a.setting === 'plan_first' && <p>After plan approval · {access ? settingName[access] : 'Full access possible. Check your settings.'}</p>}
      {(!access || access === 'on_its_own') && <p>Full access lets the agent run anything on this computer without asking.</p>}
      {uncertain && <p role="alert">The agent may already have this message. Check the chat before sending again.</p>}
      {hold && (a.agent !== 'fake' || !!a.files.length) && <p>At that time the message will wait for your review. Open it in Overview to send it.</p>}
      {a.files.length > 0 && <p className="addr">{a.files.map(f => <span key={f} dir="ltr">{shownName(f)}<br /></span>)}</p>}
      <p>{a.works === 'copy' ? <>In a separate copy{a.from && <> from <bdi>{shownName(a.from.name)}</bdi></>}</> : a.project ? 'In the project folder' : 'Without a project'}</p>
      <p dir="auto" style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>{a.text}</p>
      {!hold && a.agent !== 'fake' && <p>Check who is signed in. Your agent uses its current sign-in.</p>}
      <Actions hold={hold} finish={finish} />
    </Dialog>)
  })
}

export async function review(a: First, hold: Hold | null) {
  if (hold && a.files.length) { say('Remove the attachments to schedule this message, or select Don’t wait'); return null }
  let cancelled = false
  const version = scheduledVersion()
  const call = await reviewFirst(a, hold, args => {
    if (!version || scheduledVersion() !== version) return null
    // The destination may have changed while this lazy module was loading.
    const owner = scheduledStorage.get<Partial<First> | null>(destinationKey, null)
    if (!owner || owner.account !== args.account || owner.project !== args.project || owner.agent !== args.agent ||
      owner.model !== args.model || owner.effort !== args.effort || owner.works !== args.works) return null
    const saved = scheduledDraft(scheduledStorage)
    if (!saved?.draft || saved.moving || saved.hold?.until !== hold?.until || saved.draft.text.trim() !== args.text ||
      saved.draft.helper?.id !== (args.subagent_model ?? undefined) ||
      (saved.draft.helper && !validHelper(saved.draft.helper, args.agent, args.account ?? '')) ||
      JSON.stringify(saved.draft.files) !== JSON.stringify(args.files)) return null
    return destination(args)
  }, async (...details) => {
    cancelled = !(await confirm(...details))
    return !cancelled
  })
  if (!call && !cancelled) say('Check the folder, account, model and time before sending', { bad: true })
  return call
}

export async function release(task: Task, q: Queued) {
  if (q.files.length) { say('Copy the text and attach the files in a new message. Then remove this reminder.'); return }
  const revision = q.schedule?.revision
  const get = () => {
    const t = world.tasks.get(task.id), row = t?.queue.find(x => x.id === q.id)
    if (!t || !row || !revision || row.schedule?.revision !== revision || row.files.length) return null
    const a: First = { text: row.text, files: row.files, project: t.project, agent: t.agent, account: t.account ?? '', model: t.model, subagent_model: t.subagent_model, effort: t.effort, setting: t.setting, after_plan: row.schedule.after_plan, works: t.works, ...(t.from && { from: { name: t.from } }) }
    const state = reviewState(t.state, row.schedule.review)
    if (state === 'busy') return null
    const where = destination(a)
    return where && { a, where, state }
  }
  const current = get()
  if (!current) { say('Check the folder, account and model before sending', { bad: true }); return }
  const before = JSON.stringify(current)
  if (!await confirm(current.a, current.where, null, current.state === 'uncertain')) return
  if (before !== JSON.stringify(get())) { say('The task changed. Review it again'); return }
  await tell({ cmd: 'queue.approve', args: { task: task.id, queued: q.id, revision: revision! } })
}
