import { useAgentsNew } from './agents-new'
import { facts } from './connect-facts'
import { B } from './kit/kit'
import { copy } from './md'
import { bytes, useAsk } from './setdata'
import { Block, Line } from './setkit'
import { mic } from './mic'
import { onWindows } from './startup-label'
import { agentName, useSignal, useWorld } from './store'
import { useUpdates } from './updates'
import './set-privacy.css'

/// Settings, Privacy: what leaves this computer and what stays on it. Only what is true of this version.

export function Privacy() {
  useSignal(mic.s)
  const agentsNew = useAgentsNew(), u = useUpdates(), looks = !!u?.can && u.on, w = useWorld(), { data, problem, again } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), s = data?.storage, linked = useAsk({ cmd: 'connect.read', args: {} }, 'connections').data?.connections, own = linked?.list.filter((c) => c.since).map((c) => facts[c.service].name) ?? [], here = new Set(w.agents.filter((a) => a.version !== null).map((a) => a.kind))
  const size = (n: number | undefined) => <span className="val">{n === undefined ? (problem ? 'Not known' : '…') : bytes(n)}</span>
  return <div className="set-in set-privacy">
    <Block t="Leaves this computer" note="Agents send your messages, and the code and output they read, to the company of their model. When Savrion starts they may also contact it about your usage limits.">
      {here.has('claude') && <Line r={{ t: 'Claude', ui: <span className="val">to Anthropic</span> }} />}
      {here.has('codex') && <Line r={{ t: 'Codex', ui: <span className="val">to OpenAI</span> }} />}
      {w.agents.filter((a) => a.acp && a.version !== null).map((a) => <Line key={a.kind} r={{ t: agentName(a.kind), ui: <span className="val">to the company of its model</span> }} />)}
      {own.length > 0 && <Line r={{ t: 'Apps with your own key', note: 'What you have a picture or speech made from, and chats with a model of OpenRouter', ui: <span className="val">to {own.join(', ')}</span> }} />}
      <Line r={{ t: 'Commands that agents run', hint: 'They can connect to anything, such as a package store', ui: <span className="val">wherever they connect to</span> }} />
      <Line r={{ t: 'Git, when you clone or push', hint: 'With your own sign-in', ui: <span className="val">to your own host</span> }} />
      {looks && <Line r={{ t: 'Looking for new versions', tag: 'Once a day', note: 'GitHub sees your IP address', ui: <span className="val">to GitHub</span> }} />}
      {agentsNew?.on && (here.has('claude') || here.has('codex')) && <Line r={{ t: 'Looking for new versions of agents', tag: 'Once a day', note: 'npm sees your IP address. An update comes from where that agent gets its own', ui: <span className="val">to npm</span> }} />}
      {mic.can && <Line r={{ t: 'Speaking a message', note: 'Your voice becomes text on this computer. When you download the speech model, Hugging Face sees your IP address', ui: <span className="val">only the download</span> }} />}
      <Line r={{ t: 'Savrion itself', note: 'No Savrion account, no tracking, no automatic crash reports' }} />
    </Block>
    <Block t="Saved on this computer" note={`Not encrypted: anyone using your ${onWindows() ? 'Windows account' : 'account on this computer'} can read them.`}
      act={s && <B k="gho" icon="copy" onClick={() => copy(s.folder)}>Copy the folder’s path</B>}>
      {problem && !s && <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p>}
      <Line r={{ t: 'Chats', note: 'Until 30 days after you delete the task', ui: size(s?.chats) }} />
      <Line r={{ t: 'Drafts', note: 'Saved unencrypted as you type, also what you never send. They can hold passwords or .env values' }} />
      {!!s?.copies.length && <Line r={{ t: 'Copies of the code', hint: 'One for each task', ui: size(s.copies.reduce((n, c) => n + c.size, 0)) }} />}
      <Line r={{ t: 'Your files before a change', hint: 'For Undo, in tasks that work in your own folder', ui: size(s?.desks) }} />
      {!!s?.held && <Line r={{ t: 'Rescued files', hint: 'What an agent was about to delete, until you decide in Storage and memory', ui: size(s.held) }} />}
      <Line r={{ t: 'Files you added to messages', hint: 'They go with their task', ui: size(s?.files) }} />
      <Line r={{ t: 'Settings and the rest', hint: 'Also your own background, logo and rules', ui: size(s?.other) }} />
    </Block>
    <Block t="Secrets and sign-ins">
      <Line r={{ t: 'Values from .env files', note: 'Hidden in saved chats when Savrion recognizes them. The agent can still read them' }} />
      {own.length > 0 && <Line r={{ t: 'Keys of these apps', note: `In ${linked!.place}. Not in Savrion’s own files, and Savrion doesn’t give them to agents` }} />}
      <Line r={{ t: 'Passwords and sign-ins', note: 'Agents and Git keep their own. Sign-in codes you enter here, and passwords or keys in Git addresses, pass through Savrion' }} />
    </Block>
  </div>
}
