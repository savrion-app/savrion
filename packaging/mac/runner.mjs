// Which kind of Mac the jobs of this run take, see .github/workflows/mac-runner.yml.
import { appendFileSync } from 'node:fs'
import { pathToFileURL } from 'node:url'

/// `jobs`: those of this run, as GitHub gives them. `waited`: minutes since the start. Gives the kind, null to wait on, or throws when
/// every kind said no. The first kind is taken as soon as it answers, and another one only after `patience`.
export function choose(jobs, labels, waited, patience) {
  const of = (label) => jobs.find((j) => j.name.endsWith(`Free (${label})`)), good = labels.filter((l) => of(l)?.conclusion === 'success')
  if (good.includes(labels[0])) return labels[0]
  const no = (l) => of(l)?.status === 'completed' && of(l).conclusion !== 'success'
  if (labels.every(no)) throw new Error(`No Mac was free: ${labels.join(', ')}`)
  return good.length && (waited >= patience || no(labels[0])) ? good[0] : null
}

async function main() {
  const { LABELS, FIXED, PATIENCE, GH_TOKEN, GITHUB_API_URL, GITHUB_REPOSITORY, GITHUB_RUN_ID, GITHUB_RUN_ATTEMPT, GITHUB_OUTPUT } = process.env, labels = JSON.parse(LABELS), start = Date.now()
  let label = FIXED
  for (let missed = 0; !label;) {
    await new Promise((r) => setTimeout(r, 15_000))
    try {
      const jobs = []
      for (let page = 1; ; page++) {
        const r = await fetch(`${GITHUB_API_URL}/repos/${GITHUB_REPOSITORY}/actions/runs/${GITHUB_RUN_ID}/attempts/${GITHUB_RUN_ATTEMPT}/jobs?per_page=100&page=${page}`, { headers: { authorization: `Bearer ${GH_TOKEN}`, accept: 'application/vnd.github+json' }, signal: AbortSignal.timeout(20_000) })
        if (!r.ok) throw Object.assign(new Error(`GitHub answered ${r.status}`), { again: true })
        const { jobs: some } = await r.json(); jobs.push(...some); if (some.length < 100) break
      }
      missed = 0; label = choose(jobs, labels, (Date.now() - start) / 60_000, Number(PATIENCE))
    } catch (e) {
      // The list can be away for a moment. That no Mac is free is an answer.
      if (!e.again && !['TimeoutError', 'TypeError'].includes(e.name) || ++missed > 20) throw e
      console.log(e.message)
    }
  }
  console.log(`${label}, after ${Math.round((Date.now() - start) / 1000)} seconds`); appendFileSync(GITHUB_OUTPUT, `label=${label}\n`)
}
if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main()
