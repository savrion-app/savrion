import { useEffect, useRef, useState } from 'react'
import './feedback.css'
import { Drawn, Pic } from './colour'
import { repo } from './feedback-open'
import { B, cx, Dialog, Icon } from './kit/kit'
import { shell } from './store'
import { say } from './ui'

/// Opening the link sends its title and short body to GitHub. Long text and
/// pictures use the clipboard. The user publishes the issue on GitHub.

declare const __VERSION__: string
type Kind = 'wrong' | 'idea'
const kinds: Record<Kind, { t: string; hint: string; title: string }> = {
  wrong: { t: 'Something is wrong', title: 'What is wrong, in a few words', hint: 'What did you do, what happened, and what did you expect?' },
  idea: { t: 'I have an idea', title: 'Your idea, in a few words', hint: 'What would you like, and what would it help you with?' },
}
const bulb = '<path d="M10 1.9a5.9 5.9 0 0 0-3.5 10.7c.6.5.9 1.1 1 1.8h5c.1-.7.4-1.3 1-1.8A5.9 5.9 0 0 0 10 1.9z" fill="amb"/><path d="M7.9 16h4.2M8.6 18h2.8" stroke="#8A93A3" stroke-width="1.5"/><path d="M7.6 6.6A3 3 0 0 1 9.8 4.8" stroke="#fff" stroke-width="1.2"/>'
/// Windows hands a link of more than about 2,000 signs to no browser. A longer text goes by the clipboard.
const LINK = 1900

/// What Windows tells every page about itself. Its numbers are steps, not the name that people know.
async function system() {
  type Data = { platform: string; getHighEntropyValues(x: string[]): Promise<{ platformVersion?: string }> }
  const d = (navigator as { userAgentData?: Data }).userAgentData
  if (!d) return 'Windows'
  if (d.platform !== 'Windows') return d.platform
  const n = Number.parseInt((await d.getHighEntropyValues(['platformVersion']).catch(() => null))?.platformVersion ?? '')
  return !n ? 'Windows' : n < 13 ? 'Windows 10' : `Windows 11${n >= 19 ? ', 24H2 or newer' : n === 15 ? ', 23H2' : n === 14 ? ', 22H2' : ''}`
}
/// The same picture, drawn again: where and when it was taken, and by what, is in the file and not in what you see.
async function redraw(b: Blob): Promise<Blob> {
  const i = await createImageBitmap(b), c = document.createElement('canvas')
  c.width = i.width; c.height = i.height; c.getContext('2d')!.drawImage(i, 0, 0); i.close()
  return new Promise((yes, no) => c.toBlob((x) => (x ? yes(x) : no(new Error('empty'))), 'image/png'))
}
export function linkOf(title: string, text: string, about: string) {
  const u = (body: string) => `https://github.com/${repo}/issues/new?${new URLSearchParams({ title, body })}`
  const whole = [text.trim(), about.trim()].filter(Boolean).join('\n\n'), url = u(whole)
  return url.length <= LINK ? { url, paste: null } : { url: u(''), paste: whole }
}

/// What you wrote stays until you opened the page, also when you close the window in between.
const was = { kind: 'wrong' as Kind, title: '', text: '', about: null as string | null, shot: null as { png: Blob; url: string } | null }

export function Feedback({ close }: { close: () => void }) {
  const [d, setD] = useState({ ...was }), [done, setDone] = useState<{ text: string | null } | null>(null), [copied, setCopied] = useState<'text' | 'picture' | null>(null)
  const file = useRef<HTMLInputElement>(null), k = kinds[d.kind], put = (c: Partial<typeof was>) => { Object.assign(was, c); setD({ ...was }) }
  useEffect(() => { if (was.about === null) void system().then((s) => { if (was.about === null) put({ about: `Savrion ${__VERSION__}, ${s}` }) }) }, [])
  const add = async (f?: Blob | null) => { if (!f) return; try { const png = await redraw(f); if (was.shot) URL.revokeObjectURL(was.shot.url); put({ shot: { png, url: URL.createObjectURL(png) } }) } catch { say('This picture can’t be opened') } }
  const copyPicture = () => navigator.clipboard.write([new ClipboardItem({ 'image/png': was.shot!.png })]).then(() => setCopied('picture'), () => say('The picture couldn’t be copied'))
  const copyText = (t: string) => navigator.clipboard.writeText(t).then(() => setCopied('text'), () => say('The text couldn’t be copied'))
  const send = async () => {
    const { url, paste } = linkOf(d.title.trim(), d.text, d.about ?? '')
    // Before the browser comes to the front: a window in the back may not copy.
    if (paste) await copyText(paste); else if (d.shot) await copyPicture()
    shell()?.openUrl(url); setDone({ text: paste })
  }
  const finish = () => { if (was.shot) URL.revokeObjectURL(was.shot.url); Object.assign(was, { kind: 'wrong', title: '', text: '', about: null, shot: null }); close() }
  if (done) return <Dialog label="Send feedback" close={close} className="fold-d feed"><h2>Review your issue on GitHub</h2>
    <p>Check your draft in the browser. Only selecting Create on GitHub publishes the issue. If the page didn’t open, go back and try again.</p>
    {(done.text || d.shot) && <ol className="feed-s">
      {done.text && <li><span>Your text is too long for a link. Click in the large field there and press Ctrl V.</span><B h={28} icon={copied === 'text' ? 'check' : 'copy'} onClick={() => void copyText(done.text!)}>{copied === 'text' ? 'Copied' : 'Copy the text'}</B></li>}
      {d.shot && <li><img src={d.shot.url} alt="Your picture" /><span>{done.text ? 'After that, copy the picture and press Ctrl V there again.' : 'Click in the large field there and press Ctrl V to add your picture.'}</span><B h={28} icon={copied === 'picture' ? 'check' : 'copy'} onClick={() => void copyPicture()}>{copied === 'picture' ? 'Copied' : 'Copy the picture'}</B></li>}
    </ol>}
    <div className="acts"><B k="gho" h={32} onClick={() => setDone(null)}>Back</B><B data-first k="pri" h={32} onClick={finish}>Done</B></div>
  </Dialog>
  return <Dialog label="Send feedback" close={close} className="fold-d feed"><h2>Send feedback</h2>
    <div onPaste={(e) => { const f = [...e.clipboardData.files].find((x) => x.type.startsWith('image/')); if (f) { e.preventDefault(); void add(f) } }}>
      <div className="feed-k" role="radiogroup" aria-label="What it is about">{(Object.keys(kinds) as Kind[]).map((x) => <label key={x} className={cx(x === d.kind && 'on')}><input type="radio" name="feed" checked={x === d.kind} onChange={() => put({ kind: x })} />{x === 'wrong' ? <Pic n="bug" z={22} /> : <Drawn d={bulb} z={22} />}<b>{kinds[x].t}</b></label>)}</div>
      <input data-first className="feed-t" value={d.title} aria-label={k.title} placeholder={k.title} maxLength={200} onChange={(e) => put({ title: e.target.value })} />
      <textarea className="feed-t" value={d.text} aria-label={k.hint} placeholder={k.hint} rows={6} onChange={(e) => put({ text: e.target.value })} />
      {d.shot ? <div className="feed-p"><img src={d.shot.url} alt="Your picture" /><span>Look whether there is something in it that others shouldn’t see.</span><B k="gho" h={26} icon="x" lab="Remove the picture" onClick={() => { URL.revokeObjectURL(d.shot!.url); put({ shot: null }) }} /></div>
        : <B k="gho" h={28} icon="image" onClick={() => file.current?.click()}>Add a picture</B>}
      <input ref={file} type="file" accept="image/*" hidden onChange={(e) => { void add(e.target.files?.[0]); e.target.value = '' }} />
      <label className="feed-a"><span>Goes along</span><input className="feed-t" value={d.about ?? ''} onChange={(e) => put({ about: e.target.value })} /></label>
    </div>
    <p className="feed-n"><Icon n="eye" z={14} /><span>Remove private details first. Opening the link sends your title and any text in the link to GitHub. Long text and pictures use the clipboard. Select Create on GitHub to make the issue public.</span></p>
    <div className="acts"><B k="gho" h={32} keys="Esc" onClick={close}>Cancel</B><B k="pri" h={32} icon="external-link" off={!d.title.trim()} onClick={() => void send()}>Open on GitHub</B></div>
  </Dialog>
}
