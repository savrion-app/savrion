// The words of the system you work on: no Explorer, Windows or Ctrl on a Mac or on Linux.
import assert from 'node:assert/strict'
import { readdirSync, readFileSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'
import { shortcutLabel } from '../src/command.ts'
import { folderApp, inFolders, systemName } from '../src/startup-label.ts'

const src = join(import.meta.dirname, '../src')
const files = readdirSync(src, { recursive: true }).map(String).filter((f) => /\.tsx?$/.test(f) && !/^demo/.test(f)).map((f) => [f.replaceAll('\\', '/'), readFileSync(join(src, f), 'utf8')])
/// The lines of the page that these words stand in, without comments.
const lines = (what) => files.flatMap(([f, text]) => text.split(/\r?\n/).flatMap((l) => (!/^\s*(\/\/|\/\*|\*)/.test(l) && what.test(l.replace(/\s\/\/ .*$/, '')) ? [`${f}: ${l.trim()}`] : [])))

test('each system has its own name and its own program for folders', () => {
  assert.deepEqual(['Win32', 'MacIntel', 'Linux x86_64', 'Linux aarch64', ''].map(systemName), ['Windows', 'macOS', 'Linux', 'Linux', ''])
  assert.deepEqual(['Win32', 'MacIntel', 'Linux x86_64'].map(inFolders), ['in Explorer', 'in Finder', 'in the file manager'])
  assert.deepEqual(['Win32', 'MacIntel', 'Linux x86_64'].map(folderApp), ['Explorer', 'Finder', 'File manager'])
})

test('a label that was made for a Mac stays the same when it is made again', () => {
  for (const k of ['Ctrl Enter', 'Alt 1', 'Ctrl C', 'Shift Alt C', 'Ctrl Shift M', 'Alt M', 'Ctrl 1 to Ctrl 9', 'Alt 1 to Alt 4', 'Esc', 'Enter', 'F2', 'Ctrl Tab']) {
    const once = shortcutLabel(k, 'MacIntel'); assert.equal(shortcutLabel(once, 'MacIntel'), once, k); assert.equal(shortcutLabel(k, 'Win32'), k)
    if (!/Tab|`/.test(k)) assert.doesNotMatch(once, /Ctrl|Alt/, k)
  }
  // Not keys: what else can stand at the end of a line in a menu.
  for (const k of ['3 lines', 'Soon', '12:30']) assert.equal(shortcutLabel(k, 'MacIntel'), k)
})

test('no text in the page names Explorer, or keys that only Windows and Linux have', () => {
  assert.deepEqual(lines(/\bExplorer\b/), ["startup-label.ts: /^Win/i.test(platform) ? 'in Explorer' : /^Mac/i.test(platform) ? 'in Finder' : 'in the file manager'"])
  assert.deepEqual(lines(/\b(title|lab|label|aria-label|placeholder)=(["'])[^"']*\b(Ctrl|Alt) /), [])
  assert.deepEqual(lines(/[Pp]ress (Ctrl|Alt)\b/), [])
  assert.deepEqual(lines(/<kbd>[^<]*`(Ctrl|Alt) (?![^<]*shortcutLabel)/).filter((l) => !/shortcutLabel\(`(Ctrl|Alt) /.test(l)), [])
})

test('where the page says Windows, it knows that it is on Windows', () => {
  // Texts that are about Windows, wherever you are.
  const about = [/So Windows and macOS can check/, /Every version tried on Windows, Mac and Linux/, /passed our tests on Windows and Linux/, /^about\.ts: /, /^startup-label\.ts: /, /^link\.ts: /, /^main\.tsx: .*watchWindows/, /^shellview\.ts: .*v\.platform/, /^look\.tsx: const system = /, /^themeset\.ts: return \/\^Win/]
  assert.deepEqual(lines(/\bWindows\b/).filter((l) => !about.some((a) => a.test(l)) && !/onWindows\(\)/.test(l)), [])
})
