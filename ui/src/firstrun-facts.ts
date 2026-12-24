import type { Picture } from './colour'
import { onWindows } from './startup-label'
import { guidePart } from './system-words'
import type { AgentInfo, AgentKind } from './types'

/// What the first start says about each agent: where it stands, what it needs, and an example to begin with.
/// Plain data, so the tests can read it without a window.

export type Stand = 'ready' | 'signin' | 'install' | 'silent' | 'trouble' | 'off'
/// Where an agent stands, from what the engine said last.
export function standOf(a: AgentInfo): Stand {
  if (a.acp) {
    if (!a.found && a.acp.command === null) return 'install'
    if (!a.acp.on) return 'off'
    if (a.acp.trouble) return 'trouble'
  } else if (!a.found) return 'install'
  if (a.version === null) return a.acp ? 'trouble' : 'silent'
  return a.signed_in === false ? 'signin' : 'ready'
}

/// There is one on this computer, but so old that Savrion can't start it: an old Claude Code from npm.
export const outdated = (a: AgentInfo) => !a.found && !!a.old

export const fullName = (k: AgentKind, fallback?: string) => (k === 'claude' ? 'Claude Code' : k === 'codex' ? 'Codex' : k === 'opencode' ? 'OpenCode' : fallback ?? k)

/// Where to get it. A page, or a command when there is no page for Windows.
export const getIt: Partial<Record<AgentKind, { page?: string; command?: string; label: string }>> = {
  // Checked 20 December 2026: the older docs.claude.com and developers.openai.com addresses only send you on to these.
  claude: { page: 'https://code.claude.com/docs/en/setup#install-claude-code', label: 'Get Claude Code' },
  codex: { page: 'https://learn.chatgpt.com/docs/codex/cli#getting-started', label: 'Get Codex' },
  opencode: { command: 'npm i -g opencode-ai@latest', label: 'Copy the install command' },
}

/// What each one asks of you. True for the versions Savrion was tried with, as of December 2026.
export type Facts = { install: string; signin: string; models: string; pays: string; offline: string }
const facts: Partial<Record<AgentKind, Facts>> = {
  claude: { install: `One command in ${onWindows() ? 'PowerShell' : 'a terminal'}, from Anthropic’s guide`, signin: 'Your Claude account, or an Anthropic API key', models: 'Opus, Sonnet and Haiku', pays: 'A paid Claude plan, or per use with a key', offline: 'Needs the internet' },
  codex: { install: 'Codex, from OpenAI’s guide', signin: 'Your ChatGPT account, or an OpenAI API key', models: 'GPT models of OpenAI', pays: 'Your ChatGPT plan, or per use with a key', offline: 'Needs the internet' },
  opencode: { install: 'One command. It needs Node.js', signin: 'Keys you add in OpenCode itself', models: 'Many AI companies, and models on this computer', pays: 'Each company you add. Models on this computer are free', offline: 'Works with a model on this computer' },
}
export const factsOf = (a: AgentInfo): Facts | null => facts[a.kind] ?? (a.acp ? { install: a.acp.command ? 'Added by you' : '', signin: 'In its own program', models: 'What the agent offers', pays: 'Through the agent’s own account', offline: 'Depends on the agent' } : null)

/// The models, short: "Opus 5.5 and Sonnet 5.5". Before the agent answered: what it usually has.
export function modelsOf(a: AgentInfo): string {
  const m = a.models.filter((x) => x.id !== 'default').map((x) => x.name)
  if (!m.length) return factsOf(a)?.models ?? ''
  return m.length === 1 ? m[0] : m.length <= 3 ? `${m.slice(0, -1).join(', ')} and ${m.at(-1)}` : `${m.slice(0, 2).join(', ')} and ${m.length - 2} more`
}
/// Who pays, in a few words.
export function paysOf(a: AgentInfo): string {
  if (a.key?.used) return 'paid per use with your API key'
  return a.kind === 'claude' ? 'with your Claude plan' : a.kind === 'codex' ? 'with your ChatGPT plan' : a.kind === 'opencode' ? 'with the keys in OpenCode' : 'with its own account'
}

/// The second line of an agent at the first start: what it has, or what it needs.
export function lineOf(a: AgentInfo, s = standOf(a), platform?: string): string {
  switch (s) {
    case 'ready': return `${modelsOf(a)}, ${paysOf(a)}`
    case 'signin': return a.kind === 'claude' ? 'Sign in with your Claude account. Your browser opens for it. The free plan doesn’t include Claude Code.' : a.kind === 'codex' ? 'Sign in with your ChatGPT account. Your browser opens for it.' : 'Sign in with its own program, then check again.'
    case 'install': return a.kind === 'codex' ? `Use your ChatGPT account. In the guide, ${guidePart(platform)}.` : outdated(a) ? 'The one on this computer is too old. Install or update Claude Code with Anthropic’s guide.' : a.kind === 'claude' ? 'Install it with Anthropic’s guide. You need a paid Claude plan or an API account.' : a.kind === 'opencode' ? 'Optional. For other AI companies, or models on this computer.' : 'Install it, then check again.'
    case 'silent': return 'It’s installed, but it didn’t answer. The first start can be slow.'
    case 'trouble': return a.acp?.trouble ?? 'It didn’t answer when Savrion asked.'
    case 'off': return 'Optional, for your own keys and models on this computer.'
  }
}
/// Optional ones don't ask for attention: OpenCode is for other AI companies.
export const optional = (a: AgentInfo, s = standOf(a)) => s === 'off' || (s === 'install' && !!a.acp)
/// The first words, after the name.
export const standWords: Record<Stand, string> = { ready: 'is ready', signin: 'isn’t signed in', install: 'isn’t installed yet', silent: 'doesn’t answer yet', trouble: 'doesn’t work yet', off: 'is off' }
export const wordOf = (a: AgentInfo, s = standOf(a)) => (outdated(a) ? 'needs an update' : standWords[s])

/// The agents to show at the first start: the curated ones, then any other that is installed and on (curated.ts).
export { shownAgents } from './curated'

/// Examples for a first message. Without a folder they need nothing on this computer.
export function examplesFor(project: string | null): { pic: Picture; text: string }[] {
  if (project) return [
    { pic: 'note', text: `Explain how ${project} is put together` },
    { pic: 'bug', text: `Find one bug in ${project} and fix it` },
    { pic: 'checks', text: 'Add a test for the most important part' },
  ]
  return [
    { pic: 'globe', text: 'Make a to-do list page for my browser' },
    { pic: 'chat', text: 'Explain Git as if I never used it' },
    { pic: 'code', text: 'Write a script that sorts photos by date' },
  ]
}

/// Online, as far as Windows knows. Without a network the agents can't answer, but you can still write.
export const online = () => typeof navigator === 'undefined' || navigator.onLine !== false
