import { facts } from './connect-facts'
import { B } from './kit/kit'
import { copy } from './md'
import { bytes, useAsk } from './setdata'
import { Block, Line } from './setkit'
import { agentName, useWorld } from './store'
import { useUpdates } from './updates'
import './set-privacy.css'

/// Settings, Privacy: what leaves this computer and what stays on it. Only what is true of this version.

export function Privacy() {
  const u = useUpdates(), looks = !!u?.can && u.on, w = useWorld(), { data, problem, again } = useAsk({ cmd: 'storage.read', args: {} }, 'storage'), s = data?.storage, linked = useAsk({ cmd: 'connect.read', args: {} }, 'connections').data?.connections, own = linked?.list.filter((c) => c.since).map((c) => facts[c.service].name) ?? [], here = new Set(w.agents.filter((a) => a.version !== null).map((a) => a.kind))
  const size = (n: number | undefined) => <span className="val">{n === undefined ? (problem ? 'Not known' : '…') : bytes(n)}</span>
  return <div className="set-in set-privacy">
    <Block t="Leaves this computer" note={`When Savrion starts, agents may contact their providers about your usage limits. Tasks and automations send data too.${looks ? ' Updates are checked once a day.' : ''}`}>
      {here.has('claude') && <Line r={{ t: 'Claude', note: 'Your messages, and the code and output it reads', ui: <span className="val">to Anthropic</span> }} />}
      {here.has('codex') && <Line r={{ t: 'Codex', note: 'Your messages, and the code and output it reads', ui: <span className="val">to OpenAI</span> }} />}
      {w.agents.filter((a) => a.acp && a.version !== null).map((a) => <Line key={a.kind} r={{ t: agentName(a.kind), note: 'Your messages, and the code and output it reads', ui: <span className="val">to the company of its model</span> }} />)}
      {own.length > 0 && <Line r={{ t: 'Connections', note: 'What you have a picture or speech made from, and chats with a model of OpenRouter', ui: <span className="val">to {own.join(', ')}</span> }} />}
      <Line r={{ t: 'Commands', note: 'Can connect to anything, such as a package store', ui: <span className="val">wherever it goes</span> }} />
      <Line r={{ t: 'Git', note: 'With your own sign-in, when you clone or push', ui: <span className="val">to your own host</span> }} />
      {looks && <Line r={{ t: 'New versions', note: 'Looks for and downloads updates. GitHub sees your IP address.', ui: <span className="val">to GitHub</span> }} />}
      <Line r={{ t: 'Savrion', note: 'No Savrion account, no tracking, no automatic crash reports' }} />
    </Block>
    <Block t="Saved on this computer" note="Not encrypted: anyone using your Windows account can read them."
      act={s && <B k="gho" icon="copy" onClick={() => copy(s.folder)}>Copy the folder’s path</B>}>
      {problem && !s && <p className="nothing-s" role="alert">{problem.text} <B k="gho" h={26} onClick={() => void again()}>Try again</B></p>}
      <Line r={{ t: 'Chats', note: 'Until you delete the task, and then 30 days more', ui: size(s?.chats) }} />
      <Line r={{ t: 'Drafts', note: 'Saved unencrypted as you type, also when you don’t send them. They can hold passwords or .env values.' }} />
      <Line r={{ t: 'Copies of the code', note: 'One for each task', ui: size(s?.copies.reduce((n, c) => n + c.size, 0)) }} />
      <Line r={{ t: 'Your files before a change', note: 'For Undo, in tasks that work in your own folder', ui: size(s?.desks) }} />
      {!!s?.held && <Line r={{ t: 'Kept after a delete', note: 'What an agent was about to delete, until you decide in Resources', ui: size(s.held) }} />}
      <Line r={{ t: 'Files you added to messages', note: 'They go with their task', ui: size(s?.files) }} />
      <Line r={{ t: 'Settings and the rest', note: 'Also your own background, logo and rules', ui: size(s?.other) }} />
    </Block>
    <Block t="Secrets and sign-ins">
      <Line r={{ t: 'Values from .env files', note: 'Hidden in saved chats when Savrion recognizes them. The agent can still read them.' }} />
      {own.length > 0 && <Line r={{ t: 'Keys of your connections', note: `In ${linked!.place}. Not in Savrion’s own files, and agents don’t get them` }} />}
      <Line r={{ t: 'Passwords and sign-ins', note: 'Agents and Git keep their own. Sign-in codes you enter here, and passwords or keys in Git addresses, pass through Savrion.' }} />
    </Block>
  </div>
}
