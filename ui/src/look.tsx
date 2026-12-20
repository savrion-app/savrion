import { type CSSProperties, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { battery } from './battery'
import { B, cx, Icon } from './kit/kit'
import { Logo } from './logo'
import { background as toBack, logo as toLogo, picture } from './picture'
import { roam, Select, Switch } from './setkit'
import { useSignal } from './store'
import { type AccentName, accentNames, change, grounds, LIME, ofLch, palette, type Settings, settings, standard, useSettings } from './theme'
import { move, say, type Skin, type Theme, themes } from './ui'
import './look.css'

/// Settings, Appearance, Look.

const platform = globalThis.navigator?.platform ?? ''
const system = /^Win/i.test(platform) ? 'Match Windows' : /^Mac/i.test(platform) ? 'Match macOS' : 'Match system'
export const skinNames: Record<Theme, string> = { system, dark: 'Dark', light: 'Light', black: 'Black', nebula: 'Nebula', fjord: 'Fjord', moss: 'Moss', paper: 'Paper' }
const lines: Record<Skin, string> = { dark: '#33363B', light: '#CDD0D5', black: '#2A2C30', nebula: '#3B3257', fjord: '#2C434F', moss: '#35463A', paper: '#CFC8BA' }
const Mini = ({ of, half }: { of: Skin; half?: boolean }) => {
  const { bg: side, p: page, r: box, t: text } = grounds[of], line = lines[of]
  const bar = (width: string, background: string, i: number) => <i key={i} style={{ width, background }} />
  return <span className={cx('mini', half && 'half')}><i style={{ background: side }}>{['70%', '90%', '60%', '80%'].map((w, i) => bar(w, i === 1 ? text : line, i))}</i><b style={{ background: page }}>{bar('34%', text, 0)}<i className="mini-b" style={{ background: box }}><i style={{ background: text }} /></i>{['78%', '62%'].map((w, i) => bar(w, line, i + 2))}</b></span>
}
const Check = ({ z }: { z: number }) => <span className="on-it"><Icon n="check" z={z} /></span>
const Orb = ({ a }: { a: AccentName | number }) => {
  const c = palette(a), id = 'orb-' + (typeof a === 'number' ? 'own' : a)
  return <svg aria-hidden width="28" height="28" viewBox="0 0 20 20"><defs><radialGradient id={id} gradientUnits="userSpaceOnUse" cx="15" cy="3.5" r="17.5">{([0, 1, 2, 3] as const).map((i) => <stop key={i} offset={[0, 0.28, 0.62, 1][i]} stopColor={c[`logo-${i}`]} />)}</radialGradient></defs>
    <mask id={id + 'm'}><rect width="20" height="20" fill="#fff" /><path d="M0.5 15.5C8 14.8 14.2 9.2 15.6 0.5" fill="none" stroke="#000" strokeWidth="2.1" /></mask><circle cx="10" cy="10" r="8.7" fill={`url(#${id})`} mask={`url(#${id}m)`} /></svg>
}
const nameOf = (a: AccentName | number) => (typeof a === 'number' ? 'Your own' : a[0].toUpperCase() + a.slice(1))
// The last colour you made yourself, so that trying another one doesn't lose it.
let mine = LIME
export function Accents() {
  const { accent } = useSettings(), own = typeof accent === 'number'
  if (own) mine = accent
  return <><div className="orbs" role="radiogroup" aria-label="Colour" onKeyDown={roam}><span aria-hidden>{nameOf(accent)}</span>
    {accentNames.map((a) => <button key={a} type="button" className="orb" role="radio" aria-checked={a === accent} aria-label={nameOf(a)} title={nameOf(a)} tabIndex={a === accent ? 0 : -1} onClick={() => change({ accent: a })}><Orb a={a} />{a === accent && <Check z={10} />}</button>)}
    <button type="button" className={cx('orb', !own && 'new')} role="radio" aria-checked={own} aria-label="Your own colour" title="Your own colour" tabIndex={own ? 0 : -1} onClick={() => change({ accent: mine })}>{own ? <><Orb a={accent} /><Check z={10} /></> : <Icon n="plus" z={14} />}</button></div>
    {own && <Hue hue={accent} />}</>
}
// The bar begins at red.
const RED = 25, hues = `linear-gradient(90deg, ${Array.from({ length: 13 }, (_, i) => ofLch([0.68, 0.16, RED + i * 30])).join(', ')})`
function Hue({ hue }: { hue: number }) {
  const el = useRef<HTMLDivElement>(null), at = (hue - RED + 360) % 360
  const to = (x: number) => { const r = el.current!.getBoundingClientRect(); change({ accent: (RED + Math.round(Math.min(1, Math.max(0, (x - r.left - 10) / (r.width - 20))) * 359)) % 360 }) }
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(-4px)' }, {}], 200) }, [])
  return <div ref={el} className="hue" role="slider" tabIndex={0} aria-label="Your own colour" aria-valuemin={0} aria-valuemax={359} aria-valuenow={at} style={{ '--at': at / 359, '--hues': hues } as CSSProperties}
    onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); to(e.clientX) }} onPointerMove={(e) => { if (e.buttons & 1) to(e.clientX) }}
    onKeyDown={(e) => { const d = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 3 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -3 : 0; if (d) { e.preventDefault(); change({ accent: (hue + d + 360) % 360 }) } }}><i /></div>
}

// ---------- your own pictures, and glass

/// Opens the window of Windows to choose a picture. `take` makes it small and keeps it; what goes wrong is said in words.
function Choose({ again, label, take }: { again: boolean; label: string; take: (f: File) => Promise<void> }) {
  const el = useRef<HTMLInputElement>(null), [busy, setBusy] = useState(false)
  return <span className="choose"><B icon="image" aria-label={`${busy ? 'Reading it' : again ? 'Choose another' : 'Choose image'}: ${label.replace('Choose a', '').trim()}`} off={busy} onClick={() => el.current!.click()}>{busy ? 'Reading it' : again ? 'Choose another' : 'Choose image'}</B>
    <input ref={el} type="file" accept="image/*" hidden aria-hidden tabIndex={-1} onChange={async (e) => { const f = e.target.files?.[0]; e.target.value = ''; if (!f) return; setBusy(true); try { await take(f) } catch (x) { say((x as Error).message) } setBusy(false) }} /></span>
}
export function LogoPick() {
  const { logo, logoName } = useSettings()
  const remove = () => { change({ logo: '', logoName: '' }); say('Your logo is removed', { as: 'logo', undo: () => change({ logo, logoName }) }) }
  return <div className="pics"><Logo z={28} />{logo && <span className="pic-n" title={logoName}>{logoName}</span>}{logo && <B k="gho" aria-label="Remove your logo" onClick={remove}>Remove</B>}
    <Choose again={!!logo} label="Choose a logo" take={async (f) => { const p = await toLogo(f); change({ logo: p.data, logoName: p.name }) }} /></div>
}
const icons = { auto: 'Automatic', white: 'White', dark: 'Dark', none: 'None' } as const
/// The icon as it looks on a dark and on a light taskbar.
export function IconPick() {
  const { icon, accent } = useSettings(), dark = useRef<HTMLCanvasElement>(null), light = useRef<HTMLCanvasElement>(null), z = 24 * Math.ceil(devicePixelRatio)
  useEffect(() => { let on = true; void import('./appicon').then((m) => { if (on) for (const [bar, el] of [['dark', dark], ['light', light]] as const) m.draw(el.current!.getContext('2d')!, z, accent, m.groundOn(bar, icon)) }); return () => { on = false } }, [icon, accent, z])
  return <div className="pics"><span className="taskbars" role="img" aria-label="The icon on a dark and on a light taskbar"><i><canvas ref={dark} width={z} height={z} /></i><i><canvas ref={light} width={z} height={z} /></i></span>
    <Select label="Background of the app icon" value={icons[icon]} of={() => Object.values(icons).map((t) => [t, t])} set={(t) => change({ icon: (Object.keys(icons) as (keyof typeof icons)[]).find((k) => icons[k] === t)! })} /></div>
}
const backs = { planet: 'Planet', aurora: 'Aurora', dawn: 'Dawn' } as const
const OWN = 'Your image'
const places = { start: 'On the start screen', both: 'Also in the sidebar', off: 'Off' } as const
export function PlanetPick() {
  const { planet } = useSettings()
  return <Select label="Planet" value={places[planet]} of={() => Object.values(places).map((x) => [x, x])} set={(x) => change({ planet: (Object.keys(places) as (keyof typeof places)[]).find((k) => places[k] === x)! })} />
}
/// Something chosen to lie behind the glass also turns the glass on, otherwise nothing would happen.
const lay = (c: Partial<Settings>) => change(settings.glass ? c : { ...c, glass: standard.glass })
function Thumb() {
  const s = useSettings(), el = useRef<HTMLCanvasElement>(null), own = s.back === 'own' ? picture.get() : null
  useEffect(() => { if (own) return; let on = true; void import('./glass').then((m) => { const c = el.current; if (on && c) m.scene(c.getContext('2d')!, c.width, c.height, s.back === 'own' ? 'planet' : s.back, s.accent) }); return () => { on = false } }, [own?.data, s.back, s.accent])
  return own ? <img className="back-p" src={own.data} alt="" title={own.name} /> : <canvas ref={el} className="back-p" width={128} height={72} aria-hidden />
}
export function BackPick() {
  const s = useSettings(), own = picture.get(), mine = s.back === 'own' && !!own
  const remove = () => { const was = { back: s.back, glass: s.glass }; picture.set(null); change({ back: standard.back }); say('Your image is removed', { as: 'back', undo: () => { picture.set(own); change(was) } }) }
  return <div className="pics"><Thumb /><Select label="Background" value={mine ? OWN : backs[s.back === 'own' ? 'planet' : s.back]} of={() => [...Object.values(backs), ...(own ? [OWN] : [])].map((x) => [x, x])}
      set={(x) => lay({ back: x === OWN ? 'own' : (Object.keys(backs) as (keyof typeof backs)[]).find((k) => backs[k] === x)! })} />{mine && <B k="gho" aria-label="Remove your image" onClick={remove}>Remove</B>}
    <Choose again={mine} label="Choose a background" take={async (f) => { const p = await toBack(f); if (!picture.set(p)) throw new Error('There is no room left to keep this picture.'); lay({ back: 'own' }) }} /></div>
}
export function Glass() {
  const { glass } = useSettings()
  const id = useId()
  const [contrast] = useState(() => matchMedia('(forced-colors: active)'))
  const [forced, setForced] = useState(contrast.matches)
  useEffect(() => {
    const sync = () => setForced(contrast.matches)
    contrast.addEventListener('change', sync)
    sync()
    return () => contrast.removeEventListener('change', sync)
  }, [contrast])
  return <>
    <div className="glass-r"><input type="range" min={0} max={100} step={5} value={glass} aria-label="Glass" aria-describedby={forced ? id : undefined} aria-valuetext={glass ? `${glass}%` : 'Off'} style={{ '--at': glass / 100 } as CSSProperties} onChange={(e) => change({ glass: +e.target.value })} /><span aria-hidden>{glass ? `${glass}%` : 'Off'}</span></div>
    {forced && <small id={id} role="status" style={{ flexBasis: '100%' }}>High contrast turns Glass off. Your setting is saved.</small>}
  </>
}
const Item = ({ t, note, children }: { t: string; note?: string; children: ReactNode }) => <div className="look"><div><b>{t}</b>{note && <small>{note}</small>}</div>{children}</div>
export function Look() {
  const s = useSettings(); useSignal(battery.s)
  return <div className="set-in">
    <h2>Theme</h2>
    <div className="skins" role="radiogroup" aria-label="Theme" onKeyDown={roam}>{themes.map((k) => <button key={k} type="button" className="skin" role="radio" aria-checked={s.theme === k} tabIndex={s.theme === k ? 0 : -1} onClick={() => change({ theme: k })}>
      <span aria-hidden><Mini of={k === 'system' ? 'dark' : k} />{k === 'system' && <Mini half of="light" />}{s.theme === k && <Check z={13} />}</span><b>{skinNames[k]}</b></button>)}</div>
    <div className="look"><div><b>Colour</b><small>For the logo, planet, switches and the send button. Agents and statuses keep theirs.</small></div><Accents /></div>
    <Item t="Logo" note="Your own image in the sidebar and on the start screen. It stays on this computer."><LogoPick /></Item>
    <Item t="App icon" note="In the taskbar and the tray, in your colour. Automatic fits a dark or light taskbar."><IconPick /></Item>
    <h2 className="look-h">Background and glass</h2>
    <Item t="Background" note={s.glass ? 'A built-in one, or your own image. Images stay on this computer.' : 'Shows through once glass is on. Images stay on this computer.'}><BackPick /></Item>
    <Item t="Planet" note="Show the planet on the start screen or beside your tasks too."><PlanetPick /></Item>
    <Item t="Glass" note="How much of the background shows through. Code stays on a plain background."><Glass /></Item>
    <Item t="Turn glass off on battery" note={s.glass && s.battery && battery.on ? 'This computer runs on its battery now, so glass is off.' : undefined}><Switch label="Turn glass off on battery" on={s.battery} set={(battery) => change({ battery })} /></Item>
  </div>
}
