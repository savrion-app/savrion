import { mic } from './mic'
import { keep, shell, Signal, withShell } from './store'
import { say, speak } from './ui'

/// Speaking a message. The page records, and a program on this computer writes it down (apps/desktop/src/dictation.rs). The
/// sound is only ever in memory. One message at a time, in the box where you began.

/// What the desktop window says. `mic`: null when only the page can see whether there is one.
export type Dictation = {
  can: boolean; mic: boolean | null; /** The system's own page about microphones can be opened. */ settings: boolean
  models: { id: string; size: number; here: boolean }[]; getting: { id: string; /** Of 100. */ part: number } | null; trouble: Missed | null
}
/// Why a model didn't come.
export type Missed = 'away' | 'broken' | 'wrong' | 'room' | 'save'
export type DictationDo = { do: 'state' | 'stop' | 'mic' | 'settings' | 'end' | 'cancel' } | { do: 'get' | 'remove'; id: string }
export type Dictated = { is: 'ready' | 'done' } | { is: 'words'; text: string } | { is: 'failed'; why: Ended }
/// `elsewhere`: you began to speak in another window. `removed`: the model was.
export type Ended = 'model' | 'memory' | 'broken' | 'elsewhere' | 'removed'

export type Why = 'denied' | 'none' | 'busy' | 'silent' | Ended
export type Phase = { is: 'setup' | 'starting' | 'writing' } | { is: 'listening'; /** When it began. */ from: number } | { is: 'trouble'; why: Why; /** Some words did come. */ some: boolean }

// ---------- languages and models

/// Parakeet hears by itself which of these it is.
const EUROPE = 'bg hr cs da nl en et fi fr de el hu it lv lt mt pl pt ro ru sk sl es sv uk'.split(' ')
/// Whisper small knows 99 languages, but in most of them it gets every second word wrong. These it writes well enough to use:
/// at most about one word in three wrong in the makers' own test.
const MORE = 'ar ca zh tl gl id ja ko ms no ta th tr vi'.split(' ')
export const languages = [...EUROPE, ...MORE]
const names = new Intl.DisplayNames('en', { type: 'language', fallback: 'code' })
export const languageName = (code: string) => names.of(code) ?? code
/// The language of this computer, if it can be written down. `nb-NO` is Norwegian, and `fil` is `tl` here.
export function usual(of: readonly string[]) {
  for (const l of of) { const c = l.toLowerCase().split('-')[0], x = { nb: 'no', nn: 'no', fil: 'tl' }[c] ?? c; if (languages.includes(x)) return x }
  return 'en'
}
/// `small`: the smaller download, also where the better model knows the language.
export type Choice = { language: string; small: boolean }
export const hasBetter = (language: string) => EUROPE.includes(language)
export const modelFor = (c: Choice) => (c.small || !hasBetter(c.language) ? 'whisper' : 'parakeet')
export const sizeOf = (bytes: number) => `${Math.round(bytes / 1e6)} MB`

/// Null: never chosen, so the first time asks.
export function chosen(): Choice | null {
  const c = keep.get<Partial<Choice> | null>('dictation', null)
  return c && typeof c.language === 'string' && languages.includes(c.language) ? { language: c.language, small: c.small === true } : null
}
export function choose(c: Choice) { keep.set('dictation', c); talk.s.fire() }

// ---------- what goes wrong, in plain words

/// `do`: the one thing that helps. `settings`: the system's page about microphones, where there is one.
export function trouble(why: Why, some: boolean, settings: boolean): { text: string; do: 'again' | 'settings' | 'get' } {
  const kept = some ? ' The words until then are in the box.' : ''
  switch (why) {
    case 'denied': return { text: 'Savrion may not use the microphone. Allow it in the settings of your computer, then try again.', do: settings ? 'settings' : 'again' }
    case 'none': return { text: 'No microphone found. Connect one and try again.', do: 'again' }
    case 'busy': return { text: 'The microphone doesn’t open. Another program may be using it.', do: 'again' }
    case 'silent': return { text: 'No words heard. Is the right microphone on?', do: 'again' }
    case 'model': return { text: 'The speech model can’t be read. Download it again.' + kept, do: 'get' }
    case 'memory': return { text: 'Too little memory is free to write this down. Close a program and try again.' + kept, do: 'again' }
    case 'elsewhere': return { text: 'You began to speak in another window, so Savrion stopped listening here.' + kept, do: 'again' }
    case 'removed': return { text: 'The speech model was removed, so Savrion stopped listening.' + kept, do: 'get' }
    case 'broken': return { text: 'Writing it down stopped halfway.' + kept, do: 'again' }
  }
}
export const missed = (t: Missed) => ({
  away: 'No internet right now. Try again when you’re connected.', broken: 'The download broke off. Try again.', wrong: 'What came in wasn’t the right file, so it was thrown away. Try again later.',
  room: 'The disk is too full for this. Free some space, then try again.', save: 'Savrion couldn’t change the file on this disk. Try again.',
})[t]
/// What the browser says when the microphone doesn't open.
export function whyNot(e: unknown): Why {
  switch ((e as { name?: string } | null)?.name) {
    case 'NotAllowedError': case 'SecurityError': return 'denied'
    case 'NotFoundError': case 'OverconstrainedError': return 'none'
    case 'NotReadableError': case 'AbortError': return 'busy'
    default: return 'broken'
  }
}
export const spokenTime = (ms: number) => { const s = Math.max(0, Math.floor(ms / 1000)); return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}` }

// ---------- the message being spoken

/// How many parts of 50 ms the moving sign shows.
export const BARS = 32
/// Nobody dictates this long. More likely the microphone was forgotten, and that's no small thing.
const LONGEST = 60 * 60_000
/// Quieter than this for a while: maybe it's the wrong microphone.
const HEARD = 0.004
export const talk = {
  phase: { is: 'setup' } as Phase, now: null as Dictation | null, s: new Signal(),
  /** How loud the last parts were, the newest last. It changes 20 times a second, so it has a signal of its own. */ loud: [] as number[], sLoud: new Signal(),
  /** Nothing was heard since it began. */ quiet: true,
}
let turn = 0, give: ((words: string) => void) | null = null, said: string[] = [], off: (() => void) | null = null, held = false, down = 0
const phase = (p: Phase) => { talk.phase = p; mic.is = !mic.at ? null : p.is === 'setup' ? 'card' : p.is === 'trouble' ? 'trouble' : 'busy'; talk.s.fire(); mic.s.fire() }
const hear = (d: Dictation) => {
  const was = talk.now?.getting?.id
  talk.now = d; talk.s.fire(); void look(d)
  if (!was || d.getting) return
  // The card can be closed while it comes in. Then this is the only one that says it.
  const here = d.models.find((m) => m.id === was)?.here, text = here ? 'Ready. Press the microphone and speak' : d.trouble ? missed(d.trouble) : ''
  if (text && mic.is === 'card') speak(text); else if (text) say(text, { bad: !here })
}
const ask = (what: DictationDo) => shell()?.dictation?.(what).then((d) => { hear(d); return d })
const listening = () => talk.phase.is === 'listening' || talk.phase.is === 'starting'

/// Whether the button is there. Looking never opens the microphone.
async function look(d: Dictation) {
  let there = d.mic
  if (d.can && there === null) there = !!(await navigator.mediaDevices?.enumerateDevices?.().catch(() => []))?.some((x) => x.kind === 'audioinput')
  const can = d.can && !!there && !!navigator.mediaDevices?.getUserMedia
  // The one that is in use stays, also when it was just unplugged: then it says so itself.
  if (can !== mic.can && (can || !mic.at)) { mic.can = can; mic.s.fire() }
}

let begun = false
export function begin() {
  if (begun) return
  begun = true
  mic.press = press; mic.leave = leave
  withShell((l) => { l.onDictation?.(hear); void ask({ do: 'state' })?.catch(() => {}) })
  navigator.mediaDevices?.addEventListener?.('devicechange', () => void ask({ do: 'state' })?.catch(() => {}))
  // Closed to the tray or minimised: nobody expects a microphone to go on there. What was said is kept.
  document.addEventListener('visibilitychange', () => { if (document.hidden && listening()) { finish(); say('Savrion stopped listening when you put the window away') } })
  // Held down, the key listens until you let go. A short press leaves it on.
  // By when the keys really went down and up: a busy page hears of it later, and would take a short press for a long one.
  addEventListener('keydown', (e) => { if (!e.repeat) down = e.timeStamp }, true)
  addEventListener('keyup', (e) => { if (!held) return; held = false; if (e.timeStamp - down > 500 && listening()) finish() }, true)
}

/// The button or its key.
function press(id: string, to: (words: string) => void, key?: boolean) {
  held = false
  if (mic.at) { if (listening()) finish(); else if (talk.phase.is !== 'writing') cancel(); return }
  mic.at = id; give = to; said = []
  const c = chosen(), here = c && talk.now?.models.find((m) => m.id === modelFor(c))?.here
  if (here) void start(); else phase({ is: 'setup' })
  held = !!key && listening()
}
function leave() { if (talk.phase.is === 'listening') finish(); else if (talk.phase.is !== 'writing') cancel() }

export async function start() {
  const l = shell(), c = chosen(), mine = ++turn
  if (!l?.listen || !c || !mic.at) return
  said = []; talk.loud = []; talk.quiet = true
  phase({ is: 'starting' })
  let open: MediaStream | null = null, sound: AudioContext | null = null, long = 0
  const mute = () => { clearTimeout(long); for (const t of open?.getTracks() ?? []) { t.onended = null; t.stop() } open = null }
  const shut = () => { mute(); void sound?.close().catch(() => {}); sound = null }
  off = shut
  try {
    // What takes the sound gets ready while the microphone opens. After it, the first word would be over before anything listens.
    sound = new AudioContext({ sampleRate: 16_000 })
    const ready = Promise.all([sound.resume(), sound.audioWorklet.addModule(new URL('listen.js', document.baseURI).href)])
    ready.catch(() => {})
    await ask({ do: 'mic' })
    open = await navigator.mediaDevices.getUserMedia({ audio: { channelCount: 1, noiseSuppression: true, autoGainControl: true, echoCancellation: false } })
    if (mine !== turn) return shut()
    // The microphone is open now. When its sound doesn't come, the browser says nothing, so it doesn't wait forever.
    await Promise.race([ready, new Promise((_, no) => { long = window.setTimeout(() => no(Object.assign(new Error('sound'), { name: 'AbortError' })), 10_000) })])
    clearTimeout(long)
    if (mine !== turn || !sound) return shut()
    if (sound.sampleRate !== 16_000) throw new Error('rate')
  } catch (e) { shut(); if (mine === turn) fail(whyNot(e)); return }
  // The program reads its model while you already speak. What you say meanwhile waits here, in order.
  let way: Promise<unknown> = l.listen(modelFor(c), c.language, (h) => { if (mine === turn) heard(h) })
  way.catch((e) => { if (mine === turn) fail(e === 'model' || e === 'memory' ? e : 'broken') })
  // Nobody takes the sound anymore. The microphone closes now; why it is may still be on its way.
  const lost = () => { if (mine !== turn) return; shut(); setTimeout(() => { if (mine === turn) fail('broken') }, 200) }
  let parts: Int16Array[] = []
  const send = () => { if (!parts.length) return; const p = joined(parts); parts = []; way = way.then(() => l.sound?.(p)); way.catch(lost) }
  const node = new AudioWorkletNode(sound, 'listen', { channelCount: 1, channelCountMode: 'explicit' })
  let last: (() => void) | null = null
  node.port.onmessage = ({ data }: MessageEvent<{ part: Int16Array; loud: number; last?: boolean }>) => {
    if (mine !== turn) return
    parts.push(data.part); if (parts.length >= 4) send()
    if (data.last) last?.()
    if (talk.phase.is === 'writing') return
    if (data.loud > HEARD) talk.quiet = false
    talk.loud = [...talk.loud, data.loud].slice(-BARS); talk.sLoud.fire()
  }
  sound.createMediaStreamSource(open).connect(node)
  // It gives silence, and only what leads to the speakers is sure to run.
  node.connect(sound.destination)
  for (const t of open.getAudioTracks()) t.onended = () => { if (mine === turn && listening()) { finish(); say('The microphone was disconnected, so Savrion stopped listening') } }
  long = window.setTimeout(() => { if (mine === turn && listening()) { finish(); say('Savrion stopped listening after an hour. Your words are on their way to the box') } }, LONGEST)
  // The microphone closes at once. What it heard before that can still be on its way here, longer when the page is busy, and the last
  // word is in it. So the end is where the sound says it is. Without an answer it ends anyway.
  ends = () => {
    mute()
    const end = () => { if (!last) return; last = null; clearTimeout(late); if (mine !== turn) return; shut(); send(); way.then(() => ask({ do: 'end' })).catch(() => {}) }, late = setTimeout(end, 3000)
    last = end; node.port.postMessage('end')
  }
  phase({ is: 'listening', from: Date.now() })
  speak('Listening')
}
let ends: (() => void) | null = null
/// The bytes of these parts, one after the other. Two bytes for each sample, the low one first, as every computer we run on has them.
export function joined(parts: Int16Array[]) {
  const all = new Int16Array(parts.reduce((n, p) => n + p.length, 0))
  let at = 0
  for (const p of parts) { all.set(p, at); at += p.length }
  return new Uint8Array(all.buffer)
}

/// Stop: the microphone closes at once, and the last words are written down.
export function finish() {
  if (talk.phase.is === 'starting') return cancel()
  if (talk.phase.is !== 'listening') return
  phase({ is: 'writing' }); ends?.(); ends = null
}
/// Throws away what was said.
export function cancel() {
  const ran = talk.phase.is !== 'setup' && talk.phase.is !== 'trouble'
  close(); if (ran) void ask({ do: 'cancel' })?.catch(() => {})
}
function close() { turn++; off?.(); off = ends = give = null; said = []; held = false; mic.at = null; phase({ is: 'setup' }); if (talk.now) void look(talk.now) }

/// Puts the words that are there in the box. Gives whether there were any.
function hand() { const words = said.join(' ').trim(); said = []; if (words) give?.(words); return !!words }
function heard(h: Dictated) {
  if (h.is === 'words') said.push(h.text.trim())
  else if (h.is === 'failed') fail(h.why)
  else if (h.is === 'done') { if (hand()) { close(); speak('Your words are in the message'); void ask({ do: 'cancel' })?.catch(() => {}) } else fail('silent') }
}
function fail(why: Why) {
  const some = hand()
  turn++; off?.(); off = ends = null; held = false
  void ask({ do: 'cancel' })?.catch(() => {})
  phase({ is: 'trouble', why, some })
  speak(trouble(why, some, !!talk.now?.settings).text)
}

export const fetchModel = (id: string) => void ask({ do: 'get', id })?.catch(() => {})
export const stopModel = () => void ask({ do: 'stop' })?.catch(() => {})
export const removeModel = (id: string) => void ask({ do: 'remove', id })?.catch(() => {})
export const openSettings = () => void ask({ do: 'settings' })?.catch(() => {})
/// Back to choosing a language and a model.
export const setup = () => phase({ is: 'setup' })
