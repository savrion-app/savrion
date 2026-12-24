// Release day from start to end: runs the commands of “Release day” in docs/RELEASE.md, as they stand there, in bash. The keys, the
// builds and GitHub are made up. Never the release key. Opens no window, and asks nobody outside this computer.
//   node packaging/test-release-day.mjs            (on Windows with Git Bash)
// Two days: 0.2.0, which keeps the first key, and the version after it, which gets the new one.
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { delimiter, join } from 'node:path'
import { builds, checkout, commit, git, numbered, released, serve, write } from './made-up-release.mjs'

async function day(V, both) {
const top = mkdtempSync(join(tmpdir(), 'savrion-day-')), at = (...p) => join(top, ...p), site = at('site'), began = Date.now(), WORD = 'a test password only'
for (const d of ['site', 'bin', 'github', 'old stick', 'new stick']) mkdirSync(at(d))
const server = await serve(site), BEFORE = both ? '0.2.0' : '0.1.2'
const say = (who, what) => console.log(`${((Date.now() - began) / 1000).toFixed(0).padStart(4)} s  ${who.padEnd(12)} ${what}`)
/// Programs of this checkout, as the owner starts them with a double-click.
const run = (root, script, args, pick = '') => { const r = spawnSync(process.execPath, [join(root, 'packaging', script), ...args], { encoding: 'utf8', windowsHide: true, input: '', env: { ...process.env, SAVRION_KEY_PASSWORD: WORD, SAVRION_PICK: pick } }); return { good: r.status === 0, said: r.stdout + r.stderr } }
const good = (r) => { assert.ok(r.good, r.said); return r.said }

// ---------- GitHub: only what these commands ask of it. A draft is a folder, and publishing puts it in the site.
writeFileSync(at('github.mjs'), `
import { cpSync, mkdirSync, readdirSync, readFileSync, writeFileSync, copyFileSync, rmSync, existsSync, appendFileSync } from 'node:fs'
import { basename, join } from 'node:path'
const top = ${JSON.stringify(top)}, a = process.argv.slice(2), of = (n) => { const i = a.indexOf(n); if (i < 0) throw Error('no ' + n); return a[i + 1] }, said = (n) => join(top, 'github', n)
appendFileSync(said('asked.txt'), a.join(' ') + '\\n')
if (a.includes('--repo') && of('--repo') !== 'savrion-app/savrion') throw Error('another repository')
const what = a[0] + ' ' + a[1]
if (what === 'workflow run') { if (!['release.yml', 'mac-build.yml', 'linux-build.yml'].includes(a[2]) || of('--ref') !== 'main') throw Error(what) }
else if (what === 'run download') { const from = join(said('runs'), a[2], of('--name')); if (!existsSync(from)) throw Error('no artifact ' + from); cpSync(from, of('--dir'), { recursive: true }) }
else if (what === 'attestation verify') { if (!existsSync(a[2]) || !a.includes('--deny-self-hosted-runners')) throw Error(what) }
else if (what === 'release create') { if (!a.includes('--draft')) throw Error('not a draft'); mkdirSync(said(a[2])); for (const f of a.slice(3, a.indexOf('--repo'))) copyFileSync(f, join(said(a[2]), basename(f))); readFileSync(of('--notes-file')); writeFileSync(said('target'), of('--target')) }
else if (what === 'release download') cpSync(said(a[2]), of('--dir'), { recursive: true })
else if (what === 'release edit') { if (!a.includes('--draft=false') || !a.includes('--latest')) throw Error(what); const site = join(top, 'site'), all = readdirSync(said(a[2])); for (const f of readdirSync(site)) rmSync(join(site, f)); for (const f of all) copyFileSync(join(said(a[2]), f), join(site, f)); writeFileSync(join(site, 'release.json'), JSON.stringify({ tag_name: a[2], assets: all.map((name) => ({ name })) })) }
else if (a[0] === 'api') console.log(readFileSync(said('target'), 'utf8'))
else throw Error(what)
`)
const forward = (p) => p.replaceAll('\\', '/')
writeFileSync(at('bin/gh'), `#!/bin/sh\nexec "${forward(process.execPath)}" "${forward(at('github.mjs'))}" "$@"\n`, { mode: 0o755 })

// ---------- the commands of the page
const page = readFileSync(join(import.meta.dirname, '../docs/RELEASE.md'), 'utf8').replaceAll('\r', '').replace('\nV=0.2.1; ', `\nV=${V}; `), steps = new Map([...page.matchAll(/```bash\n# day (\S+)\n([\s\S]*?)```/g)].map((m) => [m[1], m[2]]))
assert.deepEqual([...steps.keys()], ['2', '2b', '4', '5', '6', '8', '9', '10'])
// Git's own bash on Windows, and not the one of WSL.
const bash = process.platform === 'win32' ? join(spawnSync('git', ['--exec-path'], { encoding: 'utf8', windowsHide: true }).stdout.trim(), '../../../bin/bash.exe') : 'bash'
let kept = ''
/// The same terminal all day: what was filled in stays.
function step(name, where, fill = '') {
  const file = at('step.sh'); writeFileSync(file, `set -euo pipefail\n${kept}${fill}\n${steps.get(name)}`)
  const r = spawnSync(bash, [forward(file)], { cwd: where, encoding: 'utf8', windowsHide: true, env: { ...process.env, HOME: forward(at('home')), PATH: at('bin') + delimiter + process.env.PATH, GIT_CONFIG_GLOBAL: at('gitconfig'), GIT_CONFIG_NOSYSTEM: '1' } })
  assert.equal(r.status, 0, `step ${name}\n${r.stdout}${r.stderr}`)
  kept += `${fill}\n${steps.get(name).split('\n').filter((l) => /^[A-Z]+=/.test(l)).join('\n')}\n`
  return r.stdout
}

try {
  mkdirSync(at('home')); writeFileSync(at('gitconfig'), '[user]\nname = Test\nemail = test@example.invalid\n[core]\nautocrlf = false\n')
  const made = (dir, tool) => { good(run(tool, 'owner.mjs', ['new-key'], at(dir))); return readFileSync(at(dir, 'savrion-new-update-key-public.txt'), 'utf8').trim() }
  const first = made('old stick', checkout(at('before'), BEFORE, 'ab'.repeat(64)))
  const root = checkout(at('savrion'), BEFORE, first, server.at); released(site, BEFORE)
  assert.equal(good(run(root, 'release.mjs', ['which'])), `${BEFORE} key\n`)

  let fresh; if (both) {
    fresh = made('new stick', root); say('owner', 'made the new key, and gave its public half')
    assert.match(step('2', root, `PUBLIC=${fresh}`), /^1$/m); say('coordinator', 'put the new key in')
  }
  const who = `${V} ${both ? 'OLD key, NEW key' : 'key'}`; numbered(root, V); commit(root); assert.equal(step('2b', root), `${who}\n`); say('coordinator', `made it ${V}: ${who}`)

  step('4', root); say('coordinator', 'started three builds')
  const head = git(root, 'rev-parse', 'HEAD'), three = Object.entries(builds(root)); for (const [i, [name, files]] of three.entries()) write(at('github/runs', String(i + 1), name), files)
  assert.ok(three.every(([name]) => name.includes(V) || name.includes(head)))
  step('5', root, 'WINDOWS_RUN=1; MAC_RUN=2; LINUX_RUN=3'); say('coordinator', 'downloaded them')
  const folder = at('home', `savrion-${V}`), count = (d) => readdirSync(join(folder, d)).length
  writeFileSync(join(folder, 'news.txt'), 'Files beside the chat.\nBranches.\n')
  assert.ok(step('6', root).includes(`SIGN.cmd signs Savrion ${V} with the ${both ? 'OLD key and the NEW key' : 'key'}.`)); assert.equal(count('sign-in'), 6); say('coordinator', 'made it ready to sign: 6 files')

  // As SIGN.cmd does it. The double-click itself is in test-owner.mjs.
  const cmd = readFileSync(join(folder, 'SIGN.cmd'), 'utf8'); assert.ok(cmd.includes(`savrion-${V}-code`) && cmd.includes(' sign "%~dp0."'))
  const signed = good(run(at('home', `savrion-${V}-code`), 'owner.mjs', ['sign', folder], [at('old stick'), ...both ? [at('new stick')] : []].map((d) => join(d, 'savrion-new-update-key.pem')).join('|')))
  assert.ok(signed.includes(`\nSIGNED. Savrion ${V} is signed for 6 of 6 systems, with ${both ? 'both keys' : 'your key'}.`)); assert.equal(count('signed'), both ? 18 : 12); say('owner', `signed it with ${both ? 'both keys: 18' : 'the first key: 12'} files`)

  const gathered = step('8', root); assert.match(gathered, both ? /READY: upload is right\.\n\s*24\n/ : /READY: upload is right\.\n\s*18\n/); say('coordinator', `gathered ${both ? 24 : 18} files`)
  writeFileSync(join(folder, 'release-notes.md'), `# Savrion ${V}\n\nCommit: ${head}\n`)
  assert.match(step('9', root), /READY: draft is right\./); assert.ok(readFileSync(join(site, 'windows-x64.txt'), 'utf8').includes(BEFORE), 'nobody sees a draft'); say('coordinator', 'made a draft, and it came back whole')
  assert.match(step('10', root), /READY: published is right\./); say('coordinator', 'published it, and everybody gets the right files')

  // Every copy reads its own list, with the key that it knows.
  const { createHash, createPublicKey, verify } = await import('node:crypto'), point = (h) => createPublicKey({ key: { kty: 'EC', crv: 'P-256', x: Buffer.from(h.slice(0, 64), 'hex').toString('base64url'), y: Buffer.from(h.slice(64), 'hex').toString('base64url') }, format: 'jwk' })
  for (const [copy, key, end] of both ? [['0.2.0 and older', first, '.txt'], [V, fresh, '.2.txt']] : [['every copy', first, '.txt']]) for (const platform of ['windows-x64', 'macos-arm64', 'macos-x64', 'linux-x64', 'linux-x64-appimage', 'linux-x64-deb']) {
    const list = Buffer.from(await (await fetch(server.at + platform + end)).arrayBuffer()), rest = list.subarray(129), said = JSON.parse(rest)
    assert.ok(verify('sha256', rest, { key: point(key), dsaEncoding: 'ieee-p1363' }, Buffer.from(list.toString('ascii', 0, 128), 'hex')), `${copy}, ${platform}`)
    const file = Buffer.from(await (await fetch(server.at + said.file)).arrayBuffer()); assert.equal(said.version, V); assert.equal(createHash('sha256').update(file).digest('hex'), said.sha256)
  }
  say('everybody', `finds ${V}, ${both ? 'old copies with the old key and new ones with the new key' : 'all with the first key'}`)
} finally { await server.end(); await rm(top, { recursive: true, force: true }) }
}
await day('0.2.0', false); await day('0.2.1', true)
console.log('Release day works from start to end, with made-up keys, builds and GitHub.')
