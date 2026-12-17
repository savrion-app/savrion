// By default run the complete list. Each hosted Windows machine takes every fourth file.
import { spawnSync } from 'node:child_process'
import { join } from 'node:path'

const tests = [
  'agentpage', 'chat', 'follow', 'box', 'safe', 'frame',
  'click', 'panel', 'subagents', 'merge', 'clash', 'runs',
  'web', 'folder', 'computer', 'autos', 'pulls', 'settings-click',
  'ready', 'pays', 'agents', 'plugins', 'accounts', 'chats',
  'windows', 'files', 'feedback', 'updates', 'allowed', 'pending',
  'merge-name', 'agent-presets', 'check-results', 'update-drafts', 'approval-copy',
  'agent-disappears',
]
const [mode, part] = process.argv.slice(2)
const list = mode === '--list'
const group = (list ? part : mode) ?? '0/1'
const [index, count] = group.split('/').map(Number)
if (!/^\d+\/\d+$/.test(group) || index >= count || count > tests.length) throw Error('Invalid click test group')
for (const name of tests.filter((_, n) => n % count === index)) {
  const file = 'test/' + name + '.mjs'
  console.log(file)
  if (list) continue
  const result = spawnSync(process.execPath, [join(import.meta.dirname, name + '.mjs')], { windowsHide: true, stdio: 'inherit' })
  if (result.error) throw result.error
  if (result.status !== 0) process.exitCode = 1
}
