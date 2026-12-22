import { useContext, useEffect, useRef, useState } from 'react'
import { B, cx, Icon } from './kit/kit'
import { Ghost } from './panel'
import { Foot, kindOf, nameOf, No, Of, saysOf, type Seen, sizeOf } from './see'
import { keep, shell } from './store'

/// Sound and film beside the chat, with a player of our own on what the web view can play. What that is differs: Windows and Mac have
/// MP4 and MP3, on Linux it's up to what is installed. So it's tried, and what doesn't play says so.
const clock = (s: number) => { const n = Math.max(0, Math.floor(s)), h = Math.floor(n / 3600), m = Math.floor(n / 60) % 60; return `${h ? `${h}:${String(m).padStart(2, '0')}` : m}:${String(n % 60).padStart(2, '0')}` }
const SPEEDS = [1, 1.25, 1.5, 2, 0.75]
const CANT = 'This system can’t play this kind of file here.'

/// Another version of the file begins again.
export default function Play(p: Seen) { return <Player key={p.stamp} {...p} /> }
function Player({ path, size, stamp, add }: Seen) {
  const task = useContext(Of), see = shell()?.see, film = kindOf(path) === 'film', m = useRef<HTMLVideoElement>(null)
  // No web view plays AVI, so that isn't even tried.
  const [no, setNo] = useState<string | null>(size === 0 ? 'This file is empty.' : !see || /\.avi$/i.test(path) ? CANT : null), [src, setSrc] = useState<string | null>(null)
  const [on, setOn] = useState(false), [t, setT] = useState(0), [all, setAll] = useState(0), [loud, setLoud] = useState(() => keep.get<number>('volume', 1)), [quiet, setQuiet] = useState(false), [fast, setFast] = useState(1), [blind, setBlind] = useState(false), [waits, setWaits] = useState(false)
  useEffect(() => {
    if (!see || no) return
    setT(0); setAll(0)
    // WebKit on Linux can't play from an address of ours, so there it gets the whole file at once.
    if (!/Linux/i.test(navigator.platform)) { setSrc(see.play(task, path) + '?' + encodeURIComponent(stamp)); return }
    let url: string | null = null, here = true
    see.bytes(task, path).then((b) => { if (here) { url = URL.createObjectURL(new Blob([b])); setSrc(url) } }, (e) => { if (here) setNo(saysOf(e, CANT)) })
    return () => { here = false; if (url) URL.revokeObjectURL(url) }
  }, [task, path, stamp])
  // Closed means silent, and the file is let go.
  useEffect(() => { const p = m.current; return () => { if (p) { p.pause(); p.removeAttribute('src'); p.load() } } }, [src])
  useEffect(() => { const p = m.current; if (p) { p.volume = loud; p.muted = quiet; p.playbackRate = fast } }, [loud, quiet, fast, all])
  const flip = () => { const p = m.current; if (p && all) { if (p.paused) void p.play().catch(() => {}); else p.pause() } }, to = (s: number) => { const p = m.current; if (p && all) { p.currentTime = Math.max(0, Math.min(all, s)); setT(p.currentTime) } }
  const louder = (n: number) => { const v = Math.max(0, Math.min(1, Math.round(n * 20) / 20)); setLoud(v); setQuiet(false); keep.set('volume', v) }
  const key = (e: React.KeyboardEvent) => {
    if (e.ctrlKey || e.altKey || e.metaKey) return
    const range = (e.target as HTMLElement).matches('input'), press = (e.target as HTMLElement).matches('button')
    if (e.key === ' ' && !press) flip(); else if (e.key.toLowerCase() === 'm') setQuiet(!quiet)
    else if (range) return
    else if (e.key === 'ArrowLeft') to(t - 5); else if (e.key === 'ArrowRight') to(t + 5); else if (e.key === 'ArrowUp') louder(loud + 0.05); else if (e.key === 'ArrowDown') louder(loud - 0.05); else if (e.key === 'Home') to(0); else return
    e.preventDefault(); e.stopPropagation()
  }
  if (no) return <><No path={path}>{no}</No><Foot path={path} add={add} facts={[sizeOf(size)]} /></>
  return <><div className={cx('mp fp-s', !film && 'mp-s')} tabIndex={0} role="group" aria-label={`${nameOf(path)}, player`} onKeyDown={key}>
    <div className="mp-v" onClick={flip}>{film ? null : <Icon n={on ? 'pause' : 'play'} z={28} />}{!film && <b dir="auto">{nameOf(path)}</b>}
      {src && <video ref={m} key={src} src={src} preload="metadata" playsInline disablePictureInPicture hidden={!film || blind} onLoadedMetadata={(e) => { const p = e.currentTarget; setAll(Number.isFinite(p.duration) ? p.duration : 0); if (film && !p.videoWidth) setBlind(true) }} onDurationChange={(e) => { const d = e.currentTarget.duration; if (Number.isFinite(d)) setAll(d) }}
        onPlay={() => setOn(true)} onPause={() => setOn(false)} onEnded={() => setOn(false)} onWaiting={() => setWaits(true)} onPlaying={() => setWaits(false)} onTimeUpdate={(e) => setT(e.currentTarget.currentTime)}
        onError={(e) => { const c = e.currentTarget.error?.code; if (e.currentTarget.getAttribute('src')) setNo(c === 3 && all ? 'This file is damaged, so it stops here.' : 'This file can’t be played here. It’s damaged, or this system doesn’t know its kind.') }} />}
      {film && blind && <span className="mp-b">Only its sound can be played here.</span>}
      {!all && !no && <div className="see-over"><Ghost n={4} /></div>}</div>
    <div className="mp-c"><B k="gho" h={30} icon={on ? 'pause' : 'play'} lab={on ? 'Pause, Space' : 'Play, Space'} off={!all} onClick={flip} />
      <input type="range" className="mp-r" aria-label="Place" aria-valuetext={`${clock(t)} of ${clock(all)}`} min={0} max={all || 1} step={all > 60 ? 1 : 0.1} value={t} style={{ '--v': `${all ? (t / all) * 100 : 0}%` } as React.CSSProperties} onChange={(e) => to(+e.target.value)} />
      <span className="mp-t" role="timer" aria-live="off">{waits ? 'Loading' : `${clock(t)} / ${clock(all)}`}</span>
      <B k="gho" h={26} className="mp-f" title="Speed" aria-label={`Speed, ${fast} times`} onClick={() => setFast(SPEEDS[(SPEEDS.indexOf(fast) + 1) % SPEEDS.length])}>{fast}×</B>
      <B k="gho" h={26} icon={quiet || !loud ? 'volume-x' : 'volume'} lab={quiet ? 'Sound on, M' : 'Sound off, M'} aria-pressed={quiet} onClick={() => setQuiet(!quiet)} />
      <input type="range" className="mp-r mp-l" aria-label="Volume" min={0} max={1} step={0.05} value={quiet ? 0 : loud} style={{ '--v': `${(quiet ? 0 : loud) * 100}%` } as React.CSSProperties} onChange={(e) => louder(+e.target.value)} /></div>
  </div><Foot path={path} add={add} facts={[all > 0 && clock(all), sizeOf(size)]} /></>
}
