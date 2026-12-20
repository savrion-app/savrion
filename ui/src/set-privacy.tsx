import { AgentLogo, Savrion, B } from './kit/kit'
import { copy } from './md'
import { bytes, useAsk } from './setdata'
import { Block, Line } from './setkit'
import { agentName, useWorld } from './store'
import { useUpdates } from './updates'
import './set-privacy.css'

/// Settings, Privacy: what leaves this computer and what stays on it. Only what is true of this version.

export function Privacy() {
  const u = useUpdates(), looks = !!u?.can && u.on, w = useWorld(), { data, problem, again } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), s = data?.storage, here = new Set(w.agents.filter((a) => a.version !== null).map((a) => a.kind))
  const size = (n: number | undefined) => <span className="val">{n === undefined ? (problem ? 'Not known' : '…') : bytes(n)}</span>
  return <div className="set-in set-privacy">
    <Block t="Leaves this computer" note={`When Savrion starts, agents may contact their providers to check your usage limits. Tasks and automations can also send data.${looks ? ' Savrion checks for updates once a day.' : ''}`}>
      {here.has('claude') && <Line r={{ t: 'Claude', icon: <AgentLogo a="claude" z={20} />, note: 'your messages, and the code and output it reads', ui: <span className="val">to Anthropic</span> }} />}
      {here.has('codex') && <Line r={{ t: 'Codex', icon: <AgentLogo a="codex" z={20} />, note: 'your messages, and the code and output it reads', ui: <span className="val">to OpenAI</span> }} />}
      {w.agents.filter((a) => a.acp && a.version !== null).map((a) => <Line key={a.kind} r={{ t: agentName(a.kind), icon: <AgentLogo a={a.kind} z={20} />, note: 'your messages, and the code and output it reads', ui: <span className="val">to the company of its model</span> }} />)}
      <Line r={{ t: 'Commands', icon: 'terminal', note: 'a command that runs can connect to anything, such as a package store', ui: <span className="val">wherever it goes</span> }} />
      <Line r={{ t: 'Git', icon: 'branch', note: 'with your own sign-in, when you clone or push', ui: <span className="val">to your own host</span> }} />
      {looks && <Line r={{ t: 'New versions', icon: 'cloud', note: 'checks for and downloads updates. GitHub sees your IP address.', ui: <span className="val">to GitHub</span> }} />}
      <Line r={{ t: 'Savrion', icon: <Savrion z={20} />, note: 'no Savrion account, no tracking, no automatic crash reports' }} />
    </Block>
    <Block t="Saved on this computer" note="Savrion doesn’t encrypt these files. Anyone using your Windows account can read them."
      act={s && <B onClick={() => copy(s.folder)}>Copy the folder’s path</B>}>
      {problem && !s && <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p>}
      <Line r={{ t: 'Chats', icon: 'chat', note: 'until you delete the task, and then 30 days more', ui: size(s?.chats) }} />
      <Line r={{ t: 'Drafts', icon: 'note', note: 'Drafts are saved unencrypted as you type. They can include passwords or values from .env files, even if you don’t send the message.' }} />
      <Line r={{ t: 'Copies of the code', icon: 'folder', note: 'one for each task', ui: size(s?.copies.reduce((n, c) => n + c.size, 0)) }} />
      <Line r={{ t: 'Your files before a change', icon: 'note', note: 'of tasks that work in your own folder, for Undo', ui: size(s?.desks) }} />
      {!!s?.held && <Line r={{ t: 'Kept after a delete', icon: 'trash', note: 'what an agent was about to delete, until you decide in Resources', ui: size(s.held) }} />}
      <Line r={{ t: 'Files you added to messages', icon: 'photo', note: 'they go with their task', ui: size(s?.files) }} />
      <Line r={{ t: 'Settings and the rest', icon: 'palette', note: 'also your own background, logo and rules', ui: size(s?.other) }} />
    </Block>
    <Block t="Secrets and sign-ins">
      <Line r={{ t: 'Values from .env files', icon: 'lock', note: 'Savrion hides values it recognizes as secrets in saved chats. The agent can still read them.' }} />
      <Line r={{ t: 'Passwords and sign-ins', icon: 'key', note: 'Agents and Git manage their own sign-ins. Sign-in codes you enter here and passwords or keys in Git addresses pass through Savrion.' }} />
    </Block>
  </div>
}
