import { createRoot } from 'react-dom/client'
import { B, Dialog } from './kit/kit'
import { shownName } from './shown'
import { ask } from './store'
import type { Problem } from './types'
import { onWindows } from './startup-label'
import './folder-trust.css'

type Details = { folder: string; stamp: string; programs: string[] }

function choose({ folder, programs }: Details) {
  return new Promise<boolean>((resolve, reject) => {
    const host = document.body.appendChild(document.createElement('div')), root = createRoot(host)
    host.dataset.nestedDialog = ''
    const finish = (trust?: boolean) => {
      root.unmount(); host.remove()
      if (trust === undefined) reject({ kind: 'other', text: 'You cancelled the folder choice.', detail: null } satisfies Problem)
      else resolve(trust)
    }
    const title = 'Do you trust this folder?'
    root.render(<Dialog className="folder-trust" label={title} close={() => finish()}>
      <h2>{title}</h2>
      <p className="addr" dir="ltr">{shownName(folder)}</p>
      <p>Git can run these programs with your {onWindows() ? 'Windows ' : ''}permissions. Only trust them if you know who put them here.</p>
      <ul aria-label="Programs Git can run">{programs.map((program, i) => <li key={i} dir="ltr">{shownName(program)}</li>)}</ul>
      <p>Restricting Git keeps these programs off. An agent with Full access can still run commands and change files outside this folder.</p>
      <div className="acts">
        <B k="gho" h={32} onClick={() => finish()}>Cancel</B>
        <span className="gap" />
        <B h={32} onClick={() => finish(true)}>Trust this folder</B>
        <B data-first k="pri" h={32} onClick={() => finish(false)}>Restrict Git</B>
      </div>
    </Dialog>)
  })
}

// Several calls can reach the same question together. Share one answer only for the same folder and settings.
const pending = new Map<string, Promise<void>>()
let last = Promise.resolve()
export async function decide(problem: Problem) {
  let details: Details
  try { details = JSON.parse(problem.detail ?? '') } catch { throw problem }
  if (!details || typeof details.folder !== 'string' || !details.folder || typeof details.stamp !== 'string' || !details.stamp ||
    !Array.isArray(details.programs) || !details.programs.length || !details.programs.every((p) => typeof p === 'string')) throw problem
  const { folder, stamp } = details, key = JSON.stringify([folder, stamp])
  const existing = pending.get(key)
  if (existing) { await existing; return folder }
  const answer = last.then(async () => {
    const trust = await choose(details)
    await ask({ cmd: 'project.trust', args: { folder, stamp, trust } })
  }).finally(() => pending.delete(key))
  pending.set(key, answer)
  last = answer.catch(() => {})
  await answer
  return folder
}
