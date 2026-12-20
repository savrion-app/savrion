import assert from 'node:assert/strict'
import { test } from 'node:test'
import { stripTypeScriptTypes } from 'node:module'
import { readFileSync } from 'node:fs'

// Simulate one component's render, then commit its passive effects on demand.
// Only the TypeScript hooks are executed. Fake replies can arrive in any order.
function hook(file, name, end, extra = {}) {
  const source = readFileSync(new URL('../src/' + file, import.meta.url), 'utf8')
  const body = source.slice(source.indexOf('export function ' + name), source.indexOf(end, source.indexOf('export function ' + name)))
  const state = [], effects = [], pending = []
  let index, works
  const helpers = {
    ...extra,
    ask: req => { const r = Promise.withResolvers(); pending.push({ ...r, req }); return r.promise },
    issues: new Map(),
    useState(initial) {
      const i = index++
      if (!(i in state)) state[i] = typeof initial === 'function' ? initial() : initial
      return [state[i], value => { state[i] = typeof value === 'function' ? value(state[i]) : value }]
    },
    useRef(current) { const i = index++; return state[i] ??= { current } },
    useEffect(f, deps) {
      const i = index++
      if (effects[i] && deps.every((x,j) => x === effects[i].deps[j])) return
      works.push(() => { effects[i]?.stop?.(); effects[i] = { deps, stop: f() } })
    },
  }
  const render = Function(...Object.keys(helpers), stripTypeScriptTypes(body.replace('export function', 'function')) + '\nreturn ' + name)(...Object.values(helpers))
  return {
    render(...args) { index = 0; works = []; return render(...args) },
    commit() { works.forEach(f => f()) },
    pending,
    async reply(index, value) { pending[index].resolve(value); await new Promise(resolve => setImmediate(resolve)) },
  }
}

for (const what of ['points','project','revision','nothing']) test('no previous quote in the first render after changing ' + what, async () => {
  const q = hook('ghstart.tsx', 'useQuote', 'export async function startTask')
  const part = { is: 'issue', number: 7, picked: ['old'] }
  const initial = ['p', part, 'v1']
  q.render(...initial); q.commit()
  await q.reply(0, { is: 'quote', path: 'old', text: 'old' })
  assert.equal(q.render(...initial).quote.path, 'old')
  const args = what === 'points' ? ['p', { ...part, picked: ['new'] }, 'v1']
    : what === 'project' ? ['q', part, 'v1'] : what === 'revision' ? ['p', part, 'v2'] : ['p', null, 'v1']
  assert.equal(q.render(...args).quote, null)
})

test('late response cannot replace the selected quote', async () => {
  const q = hook('ghstart.tsx', 'useQuote', 'export async function startTask')
  const part = { is: 'issue', number: 7, picked: [] }
  q.render('p', part); q.commit()
  const next = { ...part, picked: ['new'] }
  q.render('p', next); q.commit()
  await q.reply(1, { is: 'quote', path: 'new', text: 'new' })
  await q.reply(0, { is: 'quote', path: 'old', text: 'old' })
  assert.equal(q.render('p', next).quote.path, 'new')
})

const issue = { number: 7, title: 'Rain', author: 'lee', opened: 'old', updated: 'today', url: 'https://github.com/tide/pool/issues/7' }
const hub = { project: 'p', repo: 'tide/pool', me: 'sam', issues: [issue] }
const page = { issue, text: 'Rain can damage the garden', open: true, comments: [], points: ['A', 'B'] }
const helpers = () => import('../src/issue-review.ts')

test('issue draft includes account, repository and issue identity without tying it to every update', async () => {
  const { issueScope, issueRevision } = await helpers()
  const k = issueScope(hub, issue)
  for (const change of [{me:'kim'}, {repo:'new/place'}, {project:'q'}]) assert.notEqual(issueScope({...hub,...change}, issue), k)
  for (const change of [{number:8}, {opened:'new'}]) assert.notEqual(issueScope(hub, {...issue,...change}), k)
  assert.equal(issueScope(hub, {...issue,updated:'tomorrow'}), k)
  assert.equal(issueRevision({...hub, repo:'new/place'}, 7), null)
  assert.equal(issueRevision({...hub, me:null}, 7), null)
})

test('verify missing account before asking for issue details', async () => {
  const hubs = new Map([['p', { ...hub, me:null }]])
  const calls = []
  const q = hook('github.ts', 'useIssue', '// ---------- words', { ...await helpers(), hubs, read(...args) { calls.push(args) } })
  q.render('p',7); q.commit()
  await new Promise(resolve => setImmediate(resolve))
  assert.deepEqual(calls, [['p','pulls','again']])
  assert.equal(q.pending.length, 0)
  assert.equal(q.render('p',7).problem.kind,'github_moved')
  hubs.set('p',hub)
  q.render('p',7); q.commit()
  assert.equal(q.pending[0].req.cmd,'github.issue')
})

test('outdated, moved or closed issue is held for review', async () => {
  const hubs = new Map([['p',hub]])
  for (const change of [{open:false},{issue:{...issue,updated:'new'}},{issue:{...issue,number:8}},{issue:{...issue,url:'https://github.com/tide/forest/issues/7'}}]) {
    const q = hook('github.ts', 'useIssue', '// ---------- words', { ...await helpers(), hubs })
    q.render('p',7); q.commit()
    await q.reply(0,{is:'issue', page:{...page,...change}})
    const result = q.render('p',7)
    assert.equal(result.page,null)
    assert.equal(result.problem.kind,'github_moved')
  }
})

test('user and remote points remain distinct even if text matches', async () => {
  const { classify } = await helpers()
  const points = [{text:'A',was:'A'}, {text:'A'}, {text:'old',was:'old'}, {text:'changed',was:'B'}]
  assert.deepEqual(classify(points, page.points), {picked:['A'],yours:['A','changed'],removed:true,rewritten:true})
  assert.deepEqual(classify([{text:' old ',was:'old'}], []), {picked:[],yours:[],removed:true,rewritten:false})
})

for (const [label, change] of [['repository', { repo: 'new/place' }], ['account', { me: 'kim' }]]) {
  test('no cached issue or late result after switching ' + label, async () => {
    const hubs = new Map([['p', hub]])
    const env = await helpers().catch(e => { if (e.code !== 'ERR_MODULE_NOT_FOUND') throw e; return {} })
    const q = hook('github.ts', 'useIssue', '// ---------- words', { ...env, hubs })
    q.render('p', 7); q.commit()
    await q.reply(0, { is: 'issue', page })
    assert.equal(q.render('p', 7).page.text, page.text)
    const fresh = { ...issue, url: 'https://github.com/' + (change.repo ?? hub.repo) + '/issues/7' }
    hubs.set('p', { ...hub, ...change, issues:[fresh] })
    assert.equal(q.render('p', 7).page, null)
    q.commit()
    await q.reply(1, { is: 'issue', page: { ...page, issue: fresh, text:'new' } })
    assert.equal(q.render('p', 7).page.text, 'new')
  })
}
