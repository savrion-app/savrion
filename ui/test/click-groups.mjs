// By default run the complete list. Each hosted Windows machine takes every fourth file.
import { spawnSync } from 'node:child_process'
import { existsSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'

const tests = [
  'agentpage', 'chat', 'follow', 'box', 'safe', 'frame',
  'click', 'spots-click', 'panel', 'panel-once', 'interm', 'subagents', 'merge', 'clash', 'runs',
  'web', 'folder', 'computer', 'autos', 'pulls', 'settings-click',
  'ready', 'pays', 'agents', 'plugins', 'connections', 'accounts', 'chats',
  'windows', 'files', 'made', 'feedback', 'updates', 'allowed', 'pending',
  'plan-click', 'merge-name', 'agent-presets', 'check-results', 'update-drafts', 'approval-copy',
  'agent-disappears', 'task-frame', 'chat-code', 'visuals', 'visual-safe',
  'attachment-retry', 'schedule-conflict-first', 'schedule-conflict-quota',
  'appearance-design', 'changes-design', 'model-pages', 'permissions-design',
  'schedule-location', 'schedule-recovery', 'settings-design', 'settings-meters', 'settings-places',
  'settings-privacy-layout', 'sidebar-design', 'sounds-events', 'startup-projects',
  'startup-ready', 'startup-toast', 'subagent-model', 'support',
  'overview-helpers', 'overview-actions', 'pull-change-warning', 'settings-loading', 'schedule-workplace', 'schedule-owner', 'schedule-next-time', 'schedule-remount', 'schedule-edit', 'scheduled-helper', 'settings-shortcut-search',
  'plugins-attention', 'addskill', 'slash-known', 'old-models', 'typing-starts', 'kept-letter', 'before-react', 'startup-chat', 'gitfacts', 'branches', 'resets', 'numbers',
  'detached-close', 'schedule-destination', 'schedule-returned', 'startup-stall', 'glass-contrast',
  'palette-draft', 'goes', 'search-sidebar', 'follow-clear', 'first-quota', 'first-accepted', 'first-navigation', 'first-send', 'first-enter', 'late-enter', 'appearance-search', 'subagent-model-attachment', 'account-attachment', 'access-folder', 'sa-providers', 'recovery-width', 'send-restart', 'overview-handoff', 'overview-owner', 'low-chat', 'clock', 'first-press', 'chat-loading', 'chat-news', 'large-text', 'schedule-retry', 'back', 'motion', 'first-crash', 'schedule-damaged', 'recovery-design', 'review-keys', 'ai-review-click',
  'keyboard', 'a11y', 'update-looks', 'as-webkit',
  'news', 'copy', 'errors', 'waiting', 'waiting-scroll', 'motion-off', 'sense', 'speak', 'usage-meter', 'firstrun', 'settle', 'aside', 'see', 'smallchat', 'edit-kept', 'links-click', 'exact', 'menus', 'agents-new', 'mac-lights', 'logo-room', 'no-gap', 'edge-limit', 'second-press', 'unseen-stop', 'plain-words', 'side-hover', 'offline', 'offline-send', 'still',
]
const [mode, part] = process.argv.slice(2)
const list = mode === '--list'
const group = (list ? part : mode) ?? '0/1'
const [index, count] = group.split('/').map(Number)
if (!/^\d+\/\d+$/.test(group) || index >= count || count > tests.length) throw Error('Invalid click test group')
// edge.mjs writes this file when the browser itself reports net::ERR_NO_BUFFER_SPACE.
const mark = join(tmpdir(), `savrion-no-room-${process.pid}`)
for (const name of tests.filter((_, n) => n % count === index)) {
  const file = 'test/' + name + '.mjs'
  console.log(file)
  if (list) continue
  const run = () => {
    rmSync(mark, { force: true })
    const result = spawnSync(process.execPath, [join(import.meta.dirname, name + '.mjs')], { windowsHide: true, stdio: 'inherit', env: { ...process.env, NO_ROOM: mark } })
    if (result.error) throw result.error
    return result.status === 0
  }
  if (run()) continue
  // Only for this one reason, and only once. Every other red is red at once, and so is a second one.
  if (existsSync(mark)) {
    console.log(`AGAIN ${file}: it was red, and the browser said net::ERR_NO_BUFFER_SPACE for ${readFileSync(mark, 'utf8')}. This computer had no room for another connection, so it runs once more.`)
    const good = run(); console.log(`AGAIN ${file}: ${good ? 'green' : 'red'} the second time`)
    if (good) continue
  }
  process.exitCode = 1
}
rmSync(mark, { force: true })
