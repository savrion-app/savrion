import { type ReactNode, useEffect, useState } from 'react'
import { aboutLines, system, version } from './about'
import { openFeedback, repo } from './feedback-open'
import { B, Icon } from './kit/kit'
import { shell, useWorld } from './store'
import { More } from './setkit'
import { say } from './ui'
import { systemName } from './startup-label'
import './set-support.css'

/// Settings, Support: where to get help, what this copy is, and how to give something back.
/// Every link goes to the project on GitHub, in your own browser. Nothing here asks for money.

const hub = (path = '') => `https://github.com/${repo}${path}`
const open = (url: string) => shell()?.openUrl(url)
type Way = { t: string; note: string; act: string; url?: string; data: string }
const ways = (): Way[] => [
  { t: 'Report a problem', note: 'You read everything before it’s sent', act: 'Report', data: 'report' },
  { t: 'Ask a question', note: 'Other people and the makers answer in Discussions', act: 'Discussions', url: hub('/discussions'), data: 'discussions' },
  { t: 'Read the guide', note: 'Your first task, step by step, and common questions', act: 'Guide', url: hub('/blob/main/docs/guide/start.md'), data: 'docs' },
  { t: 'What’s new', note: 'Every version, and what changed in it', act: 'Releases', url: hub('/releases'), data: 'releases' },
]
/// A group in the grammar of every settings page: its name, its action on the right, a short line, then rows.
const Group = ({ t, cls, act, note, children }: { t: string; cls: string; act?: ReactNode; note?: ReactNode; children?: ReactNode }) =>
  <section className={`block ${cls}`} aria-label={t}><div className="block-h"><h2>{t}</h2>{act}</div>{note && <p className="block-n">{note}</p>}{children && <div className="block-b">{children}</div>}</section>

export function Support() {
  return <div className="set-in support-page">
    <p className="support-head">Savrion is free and open source. Help is welcome, never needed.</p>
    {repo && <Group t="Get help" cls="sup-ways">
      {ways().map((w) => <button key={w.data} type="button" className="ln to sup-way" data-support={w.data} {...(w.data === 'report' && { 'data-support-report': '' })}
        aria-label={`${w.t}. ${w.note}`} onClick={() => (w.url ? open(w.url) : openFeedback())}>
        <span className="ln-t" title={w.note}><b>{w.t}</b>{w.data === 'report' && <span>{w.note}</span>}</span>
        <small>{w.act}<Icon n={w.url ? 'external-link' : 'chevron-right'} z={12} /></small></button>)}
    </Group>}
    <ThisCopy />
    <Group t="Donations" cls="sup-gift"
      note="Donations aren’t available yet. Coming later through GitHub Sponsors, in your own browser.">
      <More t="What they would pay for">
      <p>Once or every month. Savrion never sees your card, and nothing in the app changes.</p>
      <ul className="sup-pays" aria-label="What donations would pay for">
        <li className="ln"><span className="ln-t"><b>Signing the app</b><span>So Windows and macOS can check who published it</span></span></li>
        <li className="ln"><span className="ln-t"><b>Test computers</b><span>Every version tried on Windows, Mac and Linux</span></span></li>
        <li className="ln"><span className="ln-t"><b>Time</b><span>For repairs, answers and new features</span></span></li>
      </ul></More>
    </Group>
    {repo && <Group t="Help without money" cls="sup-free">
      <div className="ln"><span className="ln-t" title="More people find it that way"><b>Star Savrion on GitHub</b></span>
        <B data-support-repo icon="external-link" onClick={() => open(hub())}>Open GitHub</B></div>
    </Group>}
  </div>
}

/// What a question or a report needs to know, ready to paste. Only versions: no names, folders or keys.
function ThisCopy() {
  const w = useWorld(), [os, setOs] = useState(''), [copied, setCopied] = useState(false)
  useEffect(() => { let here = true; void system().then((s) => { if (here) setOs(s) }); return () => { here = false } }, [])
  const lines = aboutLines(os || systemName(), w.agents)
  const copy = () => navigator.clipboard.writeText(lines.join('\n')).then(() => { setCopied(true); say('Copied the versions') }, () => say('Couldn’t copy', { bad: true }))
  useEffect(() => { if (!copied) return; const t = setTimeout(() => setCopied(false), 1800); return () => clearTimeout(t) }, [copied])
  return <Group t="This copy" cls="sup-copy" act={<B title="To paste into a question or a report" data-support-copy icon={copied ? 'check' : 'copy'} onClick={() => void copy()}>{copied ? 'Copied' : 'Copy'}</B>}>
    <dl>
      <div><dt>Savrion</dt><dd>{version}</dd></div>
      <div><dt>System</dt><dd>{os || systemName()}</dd></div>
      {lines.slice(2).map((l) => { const at = l.lastIndexOf(' '); return <div key={l}><dt>{l.slice(0, at)}</dt><dd>{l.slice(at + 1)}</dd></div> })}
    </dl>
  </Group>
}
