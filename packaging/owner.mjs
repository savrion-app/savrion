// What the holder of the update key does with a double-click. The work itself is in release.mjs. Nothing is uploaded.
//   node packaging/owner.mjs new-key          what NEW-KEY.cmd runs: makes a new key in a folder of choice
//   node packaging/owner.mjs ready <folder>   puts SIGN.cmd in a release folder, which holds builds/, sign-in/ and news.txt
//   node packaging/owner.mjs sign <folder>    what that SIGN.cmd runs: makes signed/ in the release folder
// SAVRION_PICK is what a test chose, instead of the windows, with | between them. The password goes from the keyboard to release.mjs and nowhere else.
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmdirSync, unlinkSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { check } from './check-release.mjs'

const here = import.meta.dirname, release = join(here, 'release.mjs'), system = join(process.env.SystemRoot ?? 'C:\\Windows', 'System32')
const [what, folder] = process.argv.slice(2), test = process.env.SAVRION_PICK?.split('|')
/// The last line: did it work or not.
const end = (good, line) => { console.log(`\n${good ? '' : 'NOT '}${what === 'new-key' ? 'MADE' : 'SIGNED'}. ${line}`); process.exit(good ? 0 : 1) }
function pick(kind, title) {
  if (test !== undefined) return test.shift() ?? ''
  return execFileSync(join(system, 'WindowsPowerShell/v1.0/powershell.exe'), ['-NoProfile', '-STA', '-ExecutionPolicy', 'Bypass', '-File', join(here, 'pick.ps1'), '-What', kind, '-Title', title], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'inherit'] }).trim()
}
/// Stops when the release isn't whole and right, with every reason. `clean` runs before that.
async function right(stage, dir, line, how = {}, clean = () => {}) {
  const wrong = await check(stage, dir, how)
  if (wrong.length) { console.log(`\n${wrong.map((l) => `- ${l}`).join('\n')}`); clean(); end(false, line) }
}
/// With this keyboard and screen, for the password.
const run = (...args) => spawnSync(process.execPath, [release, ...args], { stdio: 'inherit' }).status === 0
/// The version, and the names of the keys that sign it.
const which = () => { const [, version, keys] = /^(\S+) (.*)/.exec(execFileSync(process.execPath, [release, 'which'], { encoding: 'utf8', windowsHide: true })); return [version, ...keys.split(', ')] }
const names = (dir) => existsSync(dir) ? readdirSync(dir) : []

function newKey() {
  console.log('This makes the new key that signs Savrion updates.\n\n1. A window opens. Choose where the key goes, such as your USB stick.\n2. Type a new password here, twice. You see nothing while you type. Take at least five random words.\n')
  const to = pick('folder', 'SAVRION: choose where the new key goes, such as your USB stick')
  if (!to) end(false, 'No folder was chosen.')
  if (/[\\/](OneDrive|Dropbox|Google Drive|iCloudDrive)/i.test(to)) end(false, 'That folder is copied to the internet. Choose a USB stick, or a folder that stays on this computer.')
  const file = join(to, 'savrion-new-update-key.pem')
  if (!run('key', file)) end(false, 'The line above says why. Double-click again to try again.')
  const half = readFileSync(join(to, 'savrion-new-update-key-public.txt'), 'utf8').trim()
  // Not in a test: this is the clipboard of whoever sits here.
  const copied = test === undefined && spawnSync(join(system, 'clip.exe'), { input: half, windowsHide: true }).status === 0
  end(true, `The long line above is the public half. ${copied ? 'It is copied: paste it to Claude.' : 'Give it to Claude.'} It is also in savrion-new-update-key-public.txt.\nKeep savrion-new-update-key.pem and its password to yourself.`)
}
async function ready() {
  const dir = resolve(folder), file = join(dir, 'SIGN.cmd')
  // Of an earlier try, when something else was in the folder.
  if (existsSync(file)) unlinkSync(file)
  for (const f of ['sign-in', 'news.txt']) if (!existsSync(join(dir, f))) end(false, `${dir} has no ${f}.`)
  await right('sign-in', dir, 'This release isn’t ready to sign, so there is no SIGN.cmd.')
  const [version, ...keys] = which(), quote = (s) => `"${s.replaceAll('%', '%%')}"`
  writeFileSync(file, ['@echo off', 'chcp 65001 >nul', `title SIGN Savrion ${version}`, `${quote(process.execPath)} ${quote(import.meta.filename)} sign "%~dp0."`, 'if errorlevel 2 echo NOT SIGNED. The program for signing did not start.', 'echo.', 'pause', ''].join('\r\n'))
  console.log(`${file} signs Savrion ${version} with the ${keys.join(' and the ')}.`)
}
async function sign() {
  const dir = resolve(folder), [version, ...keys] = which(), signed = join(dir, 'signed'), both = keys.length > 1
  if (names(signed).length) end(false, 'The folder “signed” already has files in it, from an earlier time. Nothing was changed.')
  await right('sign-in', dir, 'Something in this folder changed after it was made ready. Nothing was signed. Send these lines to Claude.', { offline: true })
  console.log(`This signs Savrion ${version}. It needs ${both ? 'both of your keys, one after the other: first the OLD key, then the NEW key' : 'your key'}.\nFor each key a window opens where you choose its file. Then type the password of that key here. You see nothing while you type.`)
  // Only a release that is signed as a whole gets the name `signed`.
  const work = mkdtempSync(join(dir, 'signing-'))
  // Not rmSync with recursive: in Node 24.11 that leaves a folder with a letter such as é in its path, without a word.
  const clean = () => { for (const f of names(work)) unlinkSync(join(work, f)); rmdirSync(work) }, stop = (line) => { clean(); end(false, line) }
  for (const [i, key] of keys.entries()) {
    console.log(both ? `\n--- ${i + 1} of ${keys.length}: your ${key} ---\n` : '')
    const file = pick('file', `SAVRION ${version}: choose the file of your ${key}`)
    if (!file) stop(`No file was chosen for your ${key}.`)
    if (!run('sign-all', join(dir, 'sign-in'), file, join(dir, 'news.txt'), '--out', work, ...both ? ['--key', key.split(' ')[0]] : [])) stop('The line above says why. Double-click again to start again.')
  }
  await right('signed', dir, 'What came out of signing isn’t whole, so it was thrown away. Send these lines to Claude.', { signed: work }, clean)
  if (existsSync(signed)) rmdirSync(signed)
  renameSync(work, signed)
  end(true, `Savrion ${version} is signed for 6 of 6 systems, with ${both ? 'both keys' : 'your key'}. Take out the USB stick and tell Claude.`)
}

const all = { 'new-key': newKey, ready, sign }
if (!Object.hasOwn(all, what) || (what !== 'new-key' && !folder)) { console.error('new-key, ready <folder> or sign <folder>. The first lines of packaging/owner.mjs say how.'); process.exit(1) }
try { await all[what]() } catch (e) { end(false, e.message) }
