import { type CSSProperties, type ReactNode, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { battery } from './battery'
import { B, cx, Icon } from './kit/kit'
import { Logo } from './logo'
import { background as toBack, logo as toLogo, picture } from './picture'
import { Block, Line, roam, Select, type Said, Switch } from './setkit'
import { useSignal } from './store'
import { type AccentName, accentNames, change, grounds, LIME, ofLch, palette, type Settings, settings, standard, useSettings } from './theme'
import { DUR, move, say, themes, type Skin, type Theme } from './ui'

/// Settings, Appearance, Look.

const platform = globalThis.navigator?.platform ?? ''
const system = /^Win/i.test(platform) ? 'Match Windows' : /^Mac/i.test(platform) ? 'Match macOS' : 'Match system'
export const skinNames: Record<Theme, string> = { system, dark: 'Dark', light: 'Light', black: 'Black', nebula: 'Nebula', fjord: 'Fjord', moss: 'Moss', paper: 'Paper' }
const lines: Record<Skin, string> = { dark: '#33363B', light: '#CDD0D5', black: '#2A2C30', nebula: '#3B3257', fjord: '#2C434F', moss: '#35463A', paper: '#CFC8BA' }
/// The light behind the little window: a theme with a colour of its own shows that one, the others show yours.
const glow: Partial<Record<Skin, string>> = { nebula: '#8A4FD8', fjord: '#2C93B8', moss: '#4E9A62', paper: '#E0A36A' }
/// Savrion in this theme, small: a corner of its window, with the sidebar, a message, an answer and the box.
const Mini = ({ of, half }: { of: Skin; half?: boolean }) => {
  const { bg: side, p: page, f: box, t: text } = grounds[of], line = lines[of], light = of === 'light' || of === 'paper'
  const bar = (width: string, background: string, i: number) => <i key={i} style={{ width, background }} />
  return <span className={cx('mini-g', half && 'half')} style={{ background: `radial-gradient(120% 120% at 12% 0, color-mix(in srgb, ${glow[of] ?? 'var(--ion)'} ${light ? 38 : of === 'black' ? 30 : 55}%, ${page}), ${side} 75%)` }}>
    <span className="mini"><i style={{ background: side }}>{['92%', '78%', '58%'].map((w, i) => bar(w, i ? line : text, i))}</i><b style={{ background: page }}><i className="mini-m" style={{ background: box }} />{['84%', '58%'].map((w, i) => bar(w, line, i))}<i className="mini-b" style={{ background: box }}><i /></i></b></span></span>
}
/// A flat disc of the colour, as switches and focus show it. The chosen one gets a ring.
const Orb = ({ a }: { a: AccentName | number }) => <i aria-hidden style={{ '--c': palette(a).ion } as CSSProperties} />
const nameOf = (a: AccentName | number) => (typeof a === 'number' ? 'Your own' : a[0].toUpperCase() + a.slice(1))
// The last colour you made yourself, so that trying another one doesn't lose it.
let mine = LIME
export function Accents() {
  const { accent } = useSettings(), own = typeof accent === 'number'
  if (own) mine = accent
  return <><div className="orbs" role="radiogroup" aria-label="Colour" onKeyDown={roam}><span aria-hidden>{nameOf(accent)}</span>
    {accentNames.map((a) => <button key={a} type="button" className="orb" role="radio" aria-checked={a === accent} aria-label={nameOf(a)} title={nameOf(a)} tabIndex={a === accent ? 0 : -1} onClick={() => change({ accent: a })}><Orb a={a} /></button>)}
    <button type="button" className={cx('orb', !own && 'new')} role="radio" aria-checked={own} aria-label="Your own colour" title="Your own colour" tabIndex={own ? 0 : -1} onClick={() => change({ accent: mine })}>{own ? <Orb a={accent} /> : <Icon n="plus" z={14} />}</button></div>
    {own && <Hue hue={accent} />}</>
}
// The bar begins at red.
const RED = 25, hues = `linear-gradient(90deg, ${Array.from({ length: 13 }, (_, i) => ofLch([0.68, 0.16, RED + i * 30])).join(', ')})`
function Hue({ hue }: { hue: number }) {
  const el = useRef<HTMLDivElement>(null), at = (hue - RED + 360) % 360
  const to = (x: number) => { const r = el.current!.getBoundingClientRect(); change({ accent: (RED + Math.round(Math.min(1, Math.max(0, (x - r.left - 10) / (r.width - 20))) * 359)) % 360 }) }
  useLayoutEffect(() => { move(el.current, [{ opacity: 0, transform: 'translateY(-4px)' }, {}], DUR.base) }, [])
  return <div ref={el} className="hue" role="slider" tabIndex={0} aria-label="Your own colour" aria-valuemin={0} aria-valuemax={359} aria-valuenow={at} style={{ '--at': at / 359, '--hues': hues } as CSSProperties}
    onPointerDown={(e) => { e.currentTarget.setPointerCapture(e.pointerId); to(e.clientX) }} onPointerMove={(e) => { if (e.buttons & 1) to(e.clientX) }}
    onKeyDown={(e) => { const d = e.key === 'ArrowRight' || e.key === 'ArrowUp' ? 3 : e.key === 'ArrowLeft' || e.key === 'ArrowDown' ? -3 : 0; if (d) { e.preventDefault(); change({ accent: (hue + d + 360) % 360 }) } }}><i /></div>
}

// ---------- your own pictures, and glass

/// Opens the window of Windows to choose a picture. `take` makes it small and keeps it; what goes wrong is said in words.
function Choose({ again, label, take }: { again: boolean; label: string; take: (f: File) => Promise<void> }) {
  const el = useRef<HTMLInputElement>(null), [busy, setBusy] = useState(false)
  return <span className="choose"><B k="gho" aria-label={`${busy ? 'Reading it' : again ? 'Choose another' : 'Choose image'}: ${label.replace('Choose a', '').trim()}`} off={busy} onClick={() => el.current!.click()}>{busy ? 'Reading it' : again ? 'Choose another' : 'Choose image'}</B>
    <input ref={el} type="file" accept="image/*" hidden aria-hidden tabIndex={-1} onChange={async (e) => { const f = e.target.files?.[0]; e.target.value = ''; if (!f) return; setBusy(true); try { await take(f) } catch (x) { say((x as Error).message, { bad: true }) } setBusy(false) }} /></span>
}
export function LogoPick() {
  const { logo, logoName } = useSettings()
  const remove = () => { change({ logo: '', logoName: '' }); say('Your logo is removed', { as: 'logo', undo: () => change({ logo, logoName }) }) }
  return <div className="pics"><Logo z={24} />{logo && <span className="pic-n" title={logoName}>{logoName}</span>}{logo && <B k="gho" aria-label="Remove your logo" onClick={remove}>Remove</B>}
    <Choose again={!!logo} label="Choose a logo" take={async (f) => { const p = await toLogo(f); change({ logo: p.data, logoName: p.name }) }} /></div>
}
const icons = { auto: 'Automatic', white: 'White', dark: 'Dark', none: 'None' } as const
/// The icon as it is. Where the taskbar matters, as it looks on a dark and on a light one.
export function IconPick() {
  const { icon, accent } = useSettings(), two = icon === 'auto' || icon === 'none', dark = useRef<HTMLCanvasElement>(null), light = useRef<HTMLCanvasElement>(null), z = 24 * Math.ceil(devicePixelRatio)
  useEffect(() => { let on = true; void import('./appicon').then((m) => { if (on) for (const [bar, el] of [['dark', dark], ['light', light]] as const) if (el.current) m.draw(el.current.getContext('2d')!, z, accent, m.groundOn(bar, icon)) }); return () => { on = false } }, [icon, accent, z])
  return <div className="pics"><span className="taskbars" role="img" aria-label={two ? 'The icon on a dark and on a light taskbar' : 'The icon'}><i title={two ? 'On a dark taskbar' : undefined}><canvas ref={dark} width={z} height={z} /></i>{two && <i title="On a light taskbar"><canvas ref={light} width={z} height={z} /></i>}</span>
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
  useEffect(() => { if (own) return; let on = true; void import('./still-draw').then((m) => { const c = el.current; if (on && c) m.scene(c.getContext('2d')!, c.width, c.height, s.back === 'own' ? 'planet' : s.back, palette(s.accent)) }); return () => { on = false } }, [own?.data, s.back, s.accent])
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
const Item = ({ children, ...r }: Omit<Said, 'ui'> & { children: ReactNode }) => <Line className="look" r={{ ...r, ui: children }} />
/// Your own pictures never leave. A small word beside the name, instead of the same sentence on every row.
export const HERE = 'This computer only'
/// What there is to know about each, also for the search.
export const hints = {
  colour: 'For the logo, the planet and what is chosen. Agents and statuses keep theirs', logo: 'Your own image in the sidebar and on the start screen. It stays on this computer',
  icon: 'In the taskbar and the tray. Automatic fits a dark or light taskbar', back: 'A built-in one or your own image. It shows through the glass, and stays on this computer',
  planet: 'On the start screen, or beside your tasks too', glass: 'How much of the background shows through. Code stays on a plain background',
}
export function Look() {
  const s = useSettings(); useSignal(battery.s)
  return <div className="set-in">
    <Block t="Theme">
      <div className="skins" role="radiogroup" aria-label="Theme" onKeyDown={roam}>{themes.map((k) => <button key={k} type="button" className="skin" role="radio" aria-checked={s.theme === k} tabIndex={s.theme === k ? 0 : -1} onClick={() => change({ theme: k })}>
        <span aria-hidden><Mini of={k === 'system' ? 'dark' : k} />{k === 'system' && <Mini half of="light" />}</span><b>{skinNames[k]}{s.theme === k && <Icon n="check" z={14} />}</b></button>)}</div>
    </Block>
    <Block t="Colour and logo">
      <Item t="Colour" hint={hints.colour}><Accents /></Item>
      <Item t="Logo" tag={HERE} hint={hints.logo}><LogoPick /></Item>
      <Item t="App icon" hint={hints.icon}><IconPick /></Item>
    </Block>
    <Block t="Background and glass">
      <Item t="Background" tag={HERE} hint={hints.back} note={s.glass ? undefined : 'Shows once glass is on. Choosing one turns it on'}><BackPick /></Item>
      <Item t="Planet" hint={hints.planet}><PlanetPick /></Item>
      <Item t="Glass" hint={hints.glass}><Glass /></Item>
      <Item t="Turn glass off on battery" note={s.glass && s.battery && battery.on ? 'This computer runs on its battery now, so glass is off' : undefined}><Switch label="Turn glass off on battery" on={s.battery} set={(battery) => change({ battery })} /></Item>
    </Block>
  </div>
}
