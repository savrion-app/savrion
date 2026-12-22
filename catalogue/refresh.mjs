/// The catalogue of Plugins: skills, plugins and services that people can add. It is an index, so nothing of others is in here
/// but names, links and numbers. The app reads the files that were built into it and never asks the internet for a list.
///
///   node catalogue/refresh.mjs              the numbers (installs, stars) and the last update, with their date
///   node catalogue/refresh.mjs --versions   also the newest version of each skill. Says what changed: read that before you commit it.
///
/// Entries are added and removed by hand. This only fills in what it can prove. With GITHUB_TOKEN it asks GitHub faster.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url)), today = new Date().toISOString().slice(0, 10), versions = process.argv.includes('--versions')
const files = fs.readdirSync(here).filter((f) => f.endsWith('.json')).map((f) => ({ f: path.join(here, f), data: JSON.parse(fs.readFileSync(path.join(here, f), 'utf8')) }))
const items = files.flatMap((x) => x.data.items), wrong = []
const wait = (ms) => new Promise((f) => setTimeout(f, ms))

// ---------- where numbers come from: each one is a page that anyone can open

const CLAUDE = 'https://raw.githubusercontent.com/anthropics/claude-plugins-official/refs/heads/stats/stats/plugin-installs.json'
const SKILLS_SH = 'https://www.skills.sh/'
const repoOf = (i) => i.add?.files?.repo ?? /^https:\/\/github\.com\/([^/]+\/[^/]+)/.exec(i.source ?? '')?.[1]

async function claudeInstalls() {
  const j = await (await fetch(CLAUDE)).json()
  return { at: j.generated_at.slice(0, 10), of: new Map(j.plugins.map((p) => [p.plugin, p.unique_installs])) }
}
/// Its public page. Its API is only for sites of its own host, and its robots.txt asks to leave that alone.
async function skillsSh() {
  const page = (await (await fetch(SKILLS_SH)).text()).replaceAll('\\"', '"'), of = new Map()
  for (const [, repo, id, n] of page.matchAll(/"source":"([^"]+)","skillId":"([^"]+)","name":"[^"]+","installs":(\d+)/g)) of.set(`${repo}/${id}`.toLowerCase(), +n)
  if (of.size < 100) throw new Error('skills.sh looks different now')
  return { at: today, of }
}
async function github(repos) {
  const of = new Map(), token = process.env.GITHUB_TOKEN, head = { accept: 'application/vnd.github+json', 'user-agent': 'savrion-catalogue', ...(token && { authorization: `Bearer ${token}` }) }
  for (let i = 0; i < repos.length;) {
    let q = 'fork:true'
    while (i < repos.length && `${q} repo:${repos[i]}`.length < 250) q += ` repo:${repos[i++]}`
    for (let t = 0; ; t++) {
      const r = await fetch(`https://api.github.com/search/repositories?per_page=100&q=${encodeURIComponent(q)}`, { headers: head })
      if (r.ok) { for (const x of (await r.json()).items) of.set(x.full_name.toLowerCase(), { stars: x.stargazers_count, pushed: x.pushed_at.slice(0, 10), archived: x.archived }); break }
      if (t > 3 || r.status === 422) throw new Error(`GitHub: ${r.status} for ${q}`)
      await wait(20_000)
    }
    if (!token) await wait(6500)
  }
  return of
}

// ---------- the version of a skill, and what it can do

const RUN = /\.(ps1|sh|bash|py|js|mjs|cjs|ts|cmd|bat|exe|rb|pl|php|vbs|jar)$/i
/// The same as in crates/engine/src/plugins/skills: what is over it can't be added.
const MOST = { files: 400, bytes: 15 << 20, one: 5 << 20 }
const tmp = path.join(os.tmpdir(), `savrion-catalogue-${process.pid}`)
const git = (...a) => execFileSync('git', ['-c', 'core.symlinks=false', '-c', 'core.longpaths=true', '-c', 'core.autocrlf=false', '-c', 'core.hooksPath=/dev/null', ...a], { encoding: 'utf8', windowsHide: true, stdio: ['ignore', 'pipe', 'pipe'], maxBuffer: 1 << 28, env: { ...process.env, GIT_TERMINAL_PROMPT: '0' } })

function newest(repo, all) {
  const to = path.join(tmp, repo.replace('/', '__')), paths = [...new Set(all.flatMap((i) => i.add.files.paths))]
  git('clone', '-q', '--depth', '1', '--filter=blob:none', '--no-checkout', `https://github.com/${repo}.git`, to)
  git('-C', to, 'sparse-checkout', 'set', '--no-cone', ...paths.map((p) => `/${p}/`))
  git('-C', to, 'checkout', '-q')
  const commit = git('-C', to, 'rev-parse', 'HEAD').trim()
  const tree = git('-C', to, 'ls-tree', '-r', '-z', 'HEAD').split('\0').filter(Boolean).map((l) => ({ mode: l.slice(0, 6), p: l.slice(l.indexOf('\t') + 1) }))
  for (const i of all) {
    let n = 0, bytes = 0, scripts = 0, runs = false, no = ''
    for (const dir of i.add.files.paths) {
      const mine = tree.filter((t) => t.p.startsWith(`${dir}/`))
      if (!mine.some((t) => t.p === `${dir}/SKILL.md`)) { no = `${dir} has no SKILL.md`; break }
      for (const t of mine) {
        if (t.mode !== '100644' && t.mode !== '100755') { no = `${t.p} is a link`; break }
        const size = fs.statSync(path.join(to, t.p)).size
        n++; bytes += size; scripts += RUN.test(t.p) ? 1 : 0
        if (size > MOST.one) no = `${t.p} is ${size >> 20} MB`
      }
      const text = fs.readFileSync(path.join(to, dir, 'SKILL.md'), 'utf8'), top = /^---\r?\n([\s\S]*?)\r?\n---/.exec(text)?.[1] ?? ''
      const tools = /^allowed-tools:[ \t]*(.*(?:\r?\n[ \t-].*)*)/m.exec(top)?.[1] ?? ''
      if (/^hooks:/m.test(top)) no ||= `${dir} has hooks`
      if (/\bBash\b(?!\()/.test(tools)) no ||= `${dir} lets the agent run every command without asking`
      runs ||= /(^|\s)!`/m.test(text) || /```!/.test(text) || /\bBash\(/.test(tools)
    }
    if (n > MOST.files || bytes > MOST.bytes) no ||= `${n} files, ${(bytes / 1048576).toFixed(1)} MB`
    if (no) { wrong.push(`${i.id}: ${no}`); continue }
    const can = runs || i.runs === 'program' ? 'program' : scripts ? 'scripts' : 'text'
    if (i.runs !== can) console.log(`${i.id}: runs ${i.runs} -> ${can}`)
    if (i.add.files.commit && i.add.files.commit !== commit) console.log(`${i.id}: read https://github.com/${repo}/compare/${i.add.files.commit.slice(0, 12)}...${commit.slice(0, 12)}`)
    i.runs = can; i.add.files.commit = commit
  }
}

// ---------- all of it

const [claude, sh, hub] = [await claudeInstalls(), await skillsSh(), await github([...new Set(items.map(repoOf).filter(Boolean))])]
for (const i of items) {
  const repo = repoOf(i), g = repo && hub.get(repo.toLowerCase()), used = []
  // Several skills in one: the one that most people have. A sum would count the same people more than once.
  const most = (keys, of) => Math.max(0, ...[keys ?? []].flat().map((k) => of.get(k) ?? of.get(k.toLowerCase()) ?? 0))
  const a = most(i.count?.claude, claude.of), b = most(i.count?.skills_sh, sh.of)
  if (i.count?.claude && !a) wrong.push(`${i.id}: no installs at Claude for ${i.count.claude}`)
  if (i.count?.skills_sh && !b) wrong.push(`${i.id}: not on skills.sh anymore: ${i.count.skills_sh}`)
  if (a) used.push({ what: 'installs', n: a, of: 'claude', from: CLAUDE, at: claude.at })
  if (b) used.push({ what: 'installs', n: b, of: 'skills_sh', from: SKILLS_SH, at: sh.at })
  if (g) used.push({ what: 'stars', n: g.stars, of: 'github', from: `https://github.com/${repo}`, at: today })
  if (repo && !g) wrong.push(`${i.id}: ${repo} isn't on GitHub`)
  if (g?.archived) wrong.push(`${i.id}: ${repo} is archived`)
  // What a company says about itself (users, customers) and downloads were read by a person, so they stay until one reads them again.
  if (repo) i.used = [...(i.used ?? []).filter((u) => !['claude', 'skills_sh', 'github'].includes(u.of)), ...used]
  if (g) { i.updated = g.pushed; if (Date.now() - Date.parse(g.pushed) > 366 * 86_400_000) wrong.push(`${i.id}: nothing new for a year`) }
}
if (versions) {
  const by = Map.groupBy(items.filter((i) => i.add?.files), (i) => i.add.files.repo)
  fs.mkdirSync(tmp, { recursive: true })
  try { for (const [repo, all] of by) try { newest(repo, all) } catch (e) { wrong.push(`${repo}: ${String(e.stderr || e.message).trim().slice(0, 300)}`) } } finally { fs.rmSync(tmp, { recursive: true, force: true, maxRetries: 5 }) }
}
/// One line for each entry, so that a change is easy to read.
for (const x of files) {
  const { items: l, ...top } = x.data
  fs.writeFileSync(x.f, `{\n${Object.entries({ ...top, at: today }).map(([k, v]) => `  ${JSON.stringify(k)}: ${JSON.stringify(v)},\n`).join('')}  "items": [${l.length ? `\n${l.map((i) => `    ${JSON.stringify(i)}`).join(',\n')}\n  ` : ''}]\n}\n`)
}
console.log(`${items.length} entries, ${items.filter((i) => i.used?.length).length} with a number.`)
if (wrong.length) { console.error(`\nLook at these:\n${wrong.map((w) => `  ${w}`).join('\n')}`); process.exitCode = 1 }
