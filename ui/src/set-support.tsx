import { useEffect, useState } from 'react'
import { aboutLines, system, version } from './about'
import { Pic, type Picture } from './colour'
import { openFeedback, repo } from './feedback-open'
import { B, Icon, Savrion } from './kit/kit'
import { shell, useWorld } from './store'
import { say } from './ui'
import './set-support.css'

/// Settings, Support: where to get help, what this copy is, and how to give something back.
/// Every link goes to the project on GitHub, in your own browser. Nothing here asks for money.

const hub = (path = '') => `https://github.com/${repo}${path}`
const open = (url: string) => shell()?.openUrl(url)
type Way = { pic: Picture; t: string; note: string; act: string; url?: string; data: string }
const ways = (): Way[] => [
  { pic: 'bug', t: 'Report a problem', note: 'You read everything before it’s sent', act: 'Report', data: 'report' },
  { pic: 'chat', t: 'Ask a question', note: 'Other people and the makers answer in Discussions', act: 'Discussions', url: hub('/discussions'), data: 'discussions' },
  { pic: 'note', t: 'Read the guide', note: 'Your first task, step by step, and common questions', act: 'Guide', url: hub('/blob/main/docs/guide/start.md'), data: 'docs' },
  { pic: 'spark', t: 'What’s new', note: 'Every version, and what changed in it', act: 'Releases', url: hub('/releases'), data: 'releases' },
]

export function Support() {
  return <div className="set-in support-page">
    <header className="support-head">
      <Savrion z={44} />
      <div><h2>Savrion is free and open source</h2>
        <p>Everyone gets every feature. Help is welcome, never needed.</p></div>
    </header>
    {repo && <section className="sup-ways" aria-label="Get help">
      {ways().map((w) => <button key={w.data} type="button" className="sup-way" data-support={w.data} {...(w.data === 'report' && { 'data-support-report': '' })}
        aria-label={`${w.t}. ${w.note}`} onClick={() => (w.url ? open(w.url) : openFeedback())}>
        <Pic n={w.pic} z={22} /><b>{w.t}</b><span>{w.note}</span>
        <small>{w.act}<Icon n={w.url ? 'external-link' : 'arrow-right'} z={12} /></small></button>)}
    </section>}
    <ThisCopy />
    <section className="sup-gift" aria-label="Donations">
      <div className="sup-gift-h"><Pic n="heart" z={20} /><h2>Donations</h2><span className="sup-soon">Coming</span></div>
      <p>Donations aren’t available yet. When they are, they go through GitHub Sponsors in your own browser, once or every month. Savrion never sees your card, and nothing in the app changes.</p>
      <ul className="sup-pays" aria-label="What donations would pay for">
        <li><Pic n="shield" z={18} /><span><b>Signing the app</b><small>So Windows and macOS can check who published it</small></span></li>
        <li><Pic n="laptop" z={18} /><span><b>Test computers</b><small>Every version tried on Windows, Mac and Linux</small></span></li>
        <li><Pic n="people" z={18} /><span><b>Time</b><small>For repairs, answers and new features</small></span></li>
      </ul>
    </section>
    {repo && <section className="sup-free" aria-label="Help without money">
      <h2>Help without money</h2>
      <div className="ln"><Pic n="star" /><span className="ln-t"><b>Star Savrion on GitHub</b><span>More people find it that way</span></span>
        <B k="gho" data-support-repo icon="external-link" onClick={() => open(hub())}>Open GitHub</B></div>
    </section>}
  </div>
}

/// What a question or a report needs to know, ready to paste. Only versions: no names, folders or keys.
function ThisCopy() {
  const w = useWorld(), [os, setOs] = useState(''), [copied, setCopied] = useState(false)
  useEffect(() => { let here = true; void system().then((s) => { if (here) setOs(s) }); return () => { here = false } }, [])
  const lines = aboutLines(os || 'Windows', w.agents)
  const copy = () => navigator.clipboard.writeText(lines.join('\n')).then(() => { setCopied(true); say('Copied the versions') }, () => say('Couldn’t copy'))
  useEffect(() => { if (!copied) return; const t = setTimeout(() => setCopied(false), 1800); return () => clearTimeout(t) }, [copied])
  return <section className="sup-copy" aria-label="This copy">
    <div className="sup-copy-t"><h2>This copy</h2><p>Paste it into a question or a report, so it’s clear what you use.</p></div>
    <B k="gho" data-support-copy icon={copied ? 'check' : 'copy'} onClick={() => void copy()}>{copied ? 'Copied' : 'Copy'}</B>
    <dl>
      <div><dt>Savrion</dt><dd>{version}</dd></div>
      <div><dt>System</dt><dd>{os || 'Windows'}</dd></div>
      {lines.slice(2).map((l) => { const at = l.lastIndexOf(' '); return <div key={l}><dt>{l.slice(0, at)}</dt><dd>{l.slice(at + 1)}</dd></div> })}
    </dl>
  </section>
}
