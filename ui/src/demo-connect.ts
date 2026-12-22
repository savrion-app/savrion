import type { MadeOf, ConnectChoice, Connection, Connections, ConnectService, Event, Problem, Question, Reply, Request, Step, StepKind, Task } from './types'

/// Connections in the recording. Without anything none is added yet, and any key works but "wrong". ?connected: all three are there,
/// with a chat that has a picture and speech in it (with ?full). ?connecttrouble: one of them has no credit left. ?noprice: some requests
/// didn't say what they cost. ?slowkey: a
/// service that takes its time. ?making: a chat in which three pictures and a sound are being made. With ?makingends they come one
/// after another, the first after six seconds, with ?makingfails they don't, and with ?makingcut Savrion had closed before that. ?makingfour: four pictures instead.
type Say = {
  task: (title: string) => Task; me: (t: Task, text: string) => void; did: (t: Task, s: Step, ms: number, output?: string, ok?: boolean) => void; step: (kind: StepKind, title: string, o?: Partial<Step>) => Step
  ev: (t: Task, e: Pick<Extract<Event, { type: 'made' }>, 'type' | 'data'>) => void; says: (t: Task, text: string) => void; done: (t: Task, ms: number) => void; asks: (t: Task, q: Question) => void
}
const voices: ConnectChoice[] = [['Alice', 'female, British, stories'], ['Bella', 'female, American, conversation'], ['Daniel', 'male, British, news'], ['George', 'male, British, stories'], ['Lily', 'female, British, narration'], ['Sarah', 'female, American, news']].map(([name, about], i) => ({ id: `Voice${i}`, name, about }))
const pictures: Record<string, ConnectChoice[]> = {
  openai: [{ id: 'gpt-image-2.6-flare', name: 'GPT Image 2.6 Flare, fast', about: '' }, { id: 'gpt-image-2.6-sunburst', name: 'GPT Image 2.6 Sunburst, most precise', about: '' }],
  openrouter: [{ id: 'google/gemini-nano-banana-3', name: 'Google: Nano Banana 3', about: '' }, { id: 'bytedance-seed/seedream-5-5', name: 'ByteDance: Seedream 5.5', about: '' }, { id: 'recraft/recraft-v4', name: 'Recraft: V4', about: 'Only new pictures' }],
}
const models: ConnectChoice[] = ['Anthropic: Claude Opus 5.6', 'OpenAI: GPT-6.1', 'Google: Gemini 3.8 Pro', 'xAI: Grok 5', 'DeepSeek: DeepSeek V4.2', 'Qwen: Qwen4 Max', 'MoonshotAI: Kimi K3', 'Z.ai: GLM 5.4', 'Mistral: Medium 4', 'Meta: Llama 5'].map((name) => ({ id: name.toLowerCase().replace(': ', '/').replace(/ /g, '-'), name, about: '' }))

export function connectDemo({ on, wait }: { on: (k: string) => boolean; wait: (ms: number) => Promise<void> }) {
  const no = (text: string): never => { throw { kind: 'other', text, detail: null } satisfies Problem }
  const start = (service: ConnectService): Connection => ({ service, since: null, trouble: null, left: null, choice: null, limit: null, spent: 0, unpriced: 0, credits: service === 'elevenlabs', about: service === 'openai' })
  const all: Connections = { list: (['openai', 'openrouter', 'elevenlabs'] as const).map(start), pictures: null, place: 'Windows Credential Manager', agents: ['OpenCode', 'Codex'], models: [] }
  const of = (s: ConnectService) => all.list.find((c) => c.service === s)!
  const tidy = () => { const can = all.list.filter((c) => c.since && c.service !== 'elevenlabs').map((c) => c.service); if (!all.pictures || !can.includes(all.pictures)) all.pictures = can[0] ?? null }
  const add = (s: ConnectService) => {
    Object.assign(of(s), { since: new Date().toISOString(), trouble: null, left: s === 'openrouter' ? '$12.50 left on this key' : s === 'elevenlabs' ? '27,500 credits left' : null, choice: s === 'elevenlabs' ? voices[0] : null })
    if (s === 'openrouter') all.models = models.slice(0, 8).map((m) => ({ ...m, name: `${m.name.split(': ')[1]} (OpenRouter)` }))
    tidy()
  }
  if (on('connected') || on('connecttrouble')) { for (const c of all.list) add(c.service); of('openai').spent = 1.284; of('openrouter').spent = 3.4; of('elevenlabs').spent = 2140; of('openrouter').limit = { amount: 20, per: 'month' }; if (on('noprice')) of('openrouter').unpriced = 3 }
  if (on('connecttrouble')) of('openai').trouble = 'There is no credit left at OpenAI. Add some there and try again.'
  const going = new Set<string>(), drafts = new Map<string, string>(), agains = new Map<string, () => void>(), stops = new Map<string, () => void>()
  const whole = (d: Partial<MadeOf> & Pick<MadeOf, 'id' | 'kind' | 'about' | 'service'>): MadeOf => ({ file: null, trouble: null, size: null, shape: null, from: null, voice: null, cost: { usd: null, credits: null, about: false }, ...d })
  const chat = (n: Say) => {
    if (['making', 'makingends', 'makingfails', 'makingcut', 'makingfour'].some(on)) making(n)
    if (!on('connected')) return
    const files = 'C:\\Savrion\\files\\', t = n.task('A picture for the harbour poster'), a = 'Calm water at night with a full moon, wide, no text', b = 'The same water in the morning, warm light', words = 'Good evening. The harbour closes at ten tonight, and the last boat leaves at a quarter to.'
    const by = (s: string) => [`With ${s} and your key. This costs money.`]
    n.me(t, 'Make a calm picture of the harbour at night for the poster, and one of the morning. Then read the notice aloud.')
    n.did(t, n.step('make', `Made a picture: ${a}`, { more: by('OpenAI') }), 24_000, 'The picture is in the chat.')
    n.ev(t, { type: 'made', data: whole({ id: 'x1', kind: 'picture', file: `${files}M1\\night.png`, size: [1536, 1024], about: a, service: 'openai', voice: null, cost: { usd: 0.0312, credits: null, about: true } }) })
    n.did(t, n.step('make', `Changed a picture: ${b}`, { more: by('OpenRouter') }), 19_000, 'The picture is in the chat.')
    n.ev(t, { type: 'made', data: whole({ id: 'x2', kind: 'picture', file: `${files}M2\\morning.png`, size: [1536, 1024], about: b, service: 'openrouter', voice: null, cost: { usd: 0.04, credits: null, about: false } }) })
    n.did(t, n.step('make', `Read aloud: ${words}`, { more: by('ElevenLabs') }), 3_000, 'The sound is in the chat, with a player.')
    n.ev(t, { type: 'made', data: whole({ id: 'x3', kind: 'speech', file: `${files}M3\\notice.mp3`, about: words, service: 'elevenlabs', voice: 'Alice', cost: { usd: null, credits: 86, about: false } }) })
    n.says(t, 'Both pictures and the notice are above. The night one leaves the most room for a title.'); n.done(t, 52_000)
    const q = n.task('Make a poster of a red fox'), s = n.step('make', 'Made a picture: A red fox in fresh snow, looking at the camera, soft light', { more: by('OpenAI') })
    n.me(q, 'Make a picture of a red fox for a poster.')
    n.asks(q, { id: 'qmake', kind: 'permission', asked: new Date().toISOString(), step: s, steps: [], parts: [{ title: 'Make this?', line: 'It costs money at the service where you have your own key.', many: false, free: false, answers: [['allow', 'Allow'], ['deny', 'Decline']].map(([id, label]) => ({ id, label, line: null, main: false, preview: null, picture: null })) }] })
  }
  const making = (n: Say) => {
    const f = 'C:\\Savrion\\files\\', t = n.task('Pictures for the harbour site'), usd = (v: number, about: boolean) => ({ usd: v, credits: null, about })
    const all: [MadeOf, Partial<MadeOf>][] = [
      [whole({ id: 'g1', kind: 'picture', about: 'Calm water at night with a full moon, wide, no text', service: 'openai', size: [1536, 1024], shape: 'wide' }), { file: `${f}M1\\night.png`, size: [1536, 1024], cost: usd(0.0312, true) }],
      [whole({ id: 'g2', kind: 'picture', about: 'A lighthouse from below, tall', service: 'openrouter', size: [1024, 1536], shape: 'tall' }), { file: `${f}M2\\tall.png`, cost: usd(0.04, false) }],
      [whole({ id: 'g3', kind: 'picture', about: 'The same water in the morning, warm light', service: 'openrouter', size: [1536, 1024], from: `${f}M3\\harbour.png` }), { file: `${f}M4\\morning.png`, cost: usd(0.04, false) }],
      on('makingfour') ? [whole({ id: 'g4', kind: 'picture', about: 'Calm water at night, a square one', service: 'openai', size: [1024, 1024] }), { file: `${f}M8\\night.png`, cost: usd(0.0312, true) }] :
      [whole({ id: 'g4', kind: 'speech', about: 'Good evening. The harbour closes at ten tonight, and the last boat leaves at a quarter to.', service: 'elevenlabs', voice: 'Alice' }), { file: `${f}M5\\notice.mp3`, cost: { usd: null, credits: 86, about: false } }],
    ]
    n.me(t, 'Make a calm picture of the harbour at night, a tall one of the lighthouse, and a morning version of the photo. Then read the notice aloud.')
    n.says(t, 'I’m making them all at once.')
    for (const [m, end] of all) {
      const say = (d: Partial<MadeOf>) => { going.delete(m.id); drafts.delete(m.id); n.ev(t, { type: 'made', data: { ...m, ...d } }) }
      const begin = () => {
        n.ev(t, { type: 'made', data: m }); if (on('makingcut')) return
        going.add(m.id); const at = (ms: number, f: () => void) => setTimeout(() => { if (going.has(m.id)) f() }, ms)
        if (on('drafts') && m.id === 'g1') { at(2000, () => drafts.set(m.id, `${f}M6\\draft-1.png`)); at(4300, () => drafts.set(m.id, `${f}M7\\draft-2.png`)) }
        if (on('makingends')) at({ g1: 8000, g2: 12_000, g3: 15_500, g4: 17_500 }[m.id]!, () => say(end))
        else if (on('makingfails')) at(m.id === 'g1' ? 1200 : 1500, () => say({ trouble: m.id === 'g1' ? 'There is no credit left at OpenAI. Add some there and try again.' : m.service === 'openrouter' ? 'OpenRouter can’t be reached. Is this computer online?' : 'ElevenLabs gets too many requests from you now. Wait a minute and try again.' }))
      }
      stops.set(m.id, () => say({ trouble: 'Stopped before it was done.' }))
      // After the rest of the recording, so that it begins now and not hours ago.
      setTimeout(begin)
    }
    for (const [m] of all) agains.set(m.id, () => { const [, end] = all.find((x) => x[0].id === m.id)!; n.ev(t, { type: 'made', data: m }); going.add(m.id); setTimeout(() => { if (going.delete(m.id)) n.ev(t, { type: 'made', data: { ...m, ...end } }) }, 7000) })
  }
  const answer = async (r: Request): Promise<Reply | null> => {
    const page = (): Reply => ({ is: 'connections', connections: structuredClone(all) })
    switch (r.cmd) {
      case 'connect.making': return { is: 'making', going: going.has(r.args.id), draft: drafts.get(r.args.id) ?? null }
      case 'connect.stop': stops.get(r.args.id)?.(); return { is: 'making', going: false, draft: null }
      case 'connect.again': agains.get(r.args.id)?.(); return { is: 'done' }
      case 'connect.read': return page()
      case 'connect.add':
        await wait(on('slowkey') ? 60_000 : 400)
        if (/wrong/.test(r.args.key)) no(`${{ openai: 'OpenAI', openrouter: 'OpenRouter', elevenlabs: 'ElevenLabs' }[r.args.service]} doesn’t accept this key. Copy it again, or make a new one there.`)
        add(r.args.service); return page()
      case 'connect.check': await wait(300); of(r.args.service).trouble = null; return page()
      case 'connect.remove': Object.assign(of(r.args.service), start(r.args.service)); if (r.args.service === 'openrouter') all.models = []; tidy(); return page()
      case 'connect.choices': await wait(200); return { is: 'connect_choices', choices: r.args.what === 'voices' ? voices : r.args.what === 'models' ? models : pictures[r.args.service] }
      case 'connect.choose': of(r.args.service).choice = r.args.choice; return page()
      case 'connect.models': all.models = models.filter((m) => r.args.ids.includes(m.id)); return page()
      case 'connect.limit': of(r.args.service).limit = r.args.limit; return page()
      case 'connect.pictures': all.pictures = r.args.service; return page()
    }
    return null
  }
  return { answer, chat }
}

/// Six seconds of a soft tone, made here: a player needs something to play.
let tone: string | null = null
export function sound(): string {
  if (tone) return tone
  const rate = 8000, n = rate * 6, b = new DataView(new ArrayBuffer(44 + n)), put = (at: number, s: string) => { for (let i = 0; i < s.length; i++) b.setUint8(at + i, s.charCodeAt(i)) }
  put(0, 'RIFF'); b.setUint32(4, 36 + n, true); put(8, 'WAVEfmt '); b.setUint32(16, 16, true); b.setUint16(20, 1, true); b.setUint16(22, 1, true); b.setUint32(24, rate, true); b.setUint32(28, rate, true); b.setUint16(32, 1, true); b.setUint16(34, 8, true); put(36, 'data'); b.setUint32(40, n, true)
  for (let i = 0; i < n; i++) b.setUint8(44 + i, 128 + Math.round(20 * Math.sin((i / rate) * 440 * Math.PI)))
  return (tone = URL.createObjectURL(new Blob([b.buffer], { type: 'audio/wav' })))
}

/// The pictures of this recording, painted here: water with a moon or a morning sun above it, and a lighthouse.
const painted = new Map<string, string>()
export function scene(path: string): string | null {
  const name = /(night|tall|harbour|morning|draft-1|draft-2)\.png$/.exec(path)?.[1]
  if (!name) return null
  const had = painted.get(name)
  if (had) return had
  const tall = name === 'tall', [w, h] = tall ? [1024, 1536] : [1536, 1024], c = document.createElement('canvas'), x = c.getContext('2d')!
  c.width = w; c.height = h
  let seed = 7
  const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647, grad = (y0: number, y1: number, ...s: [number, string][]) => { const g = x.createLinearGradient(0, y0, 0, y1); for (const [o, k] of s) g.addColorStop(o, k); return g }
  const look = { night: ['#070b1e', '#16264f', '#4a5f94', '#0b1430', '#f4f1e2', '#0a1124'], tall: ['#1b1440', '#6b3a78', '#f0a07a', '#2a2050', '#ffe3b8', '#120d28'], harbour: ['#7f97ab', '#a9bac6', '#cfd6d8', '#5d7485', '#eef2f2', '#33424e'], morning: ['#6f8fd0', '#f0b7a0', '#ffe0ad', '#8f7f9f', '#fff6da', '#4a3a58'] }[name.startsWith('draft') ? 'night' : name as 'night'], sea = h * 0.62, sx = w * (tall ? 0.3 : 0.64), sy = h * (name === 'morning' ? 0.5 : 0.27)
  x.fillStyle = grad(0, sea, [0, look[0]], [0.62, look[1]], [1, look[2]]); x.fillRect(0, 0, w, sea)
  if (name === 'night' || name.startsWith('draft') || tall) for (let i = 0; i < 170; i++) { x.fillStyle = `rgba(255,255,255,${0.15 + rnd() * 0.6})`; const r = 0.6 + rnd() * 1.5; x.beginPath(); x.arc(rnd() * w, rnd() * sea * 0.72, r, 0, 7); x.fill() }
  const halo = x.createRadialGradient(sx, sy, 20, sx, sy, h * 0.42); halo.addColorStop(0, look[4] + 'cc'); halo.addColorStop(0.2, look[4] + '44'); halo.addColorStop(1, look[4] + '00'); x.fillStyle = halo; x.fillRect(0, 0, w, sea)
  if (name !== 'harbour') { x.fillStyle = look[4]; x.beginPath(); x.arc(sx, sy, h * 0.052, 0, 7); x.fill() }
  for (const [y, a, o] of [[0.55, 46, 0.35], [0.585, 30, 0.65]]) { x.globalAlpha = o; x.fillStyle = look[5]; x.beginPath(); x.moveTo(0, sea); for (let i = 0; i <= w; i += 8) x.lineTo(i, h * y - Math.sin(i / 190 + a) * a * 0.7 - Math.sin(i / 71 + a) * a * 0.3); x.lineTo(w, sea); x.fill() } x.globalAlpha = 1
  x.fillStyle = grad(sea, h, [0, look[2]], [0.16, look[1]], [1, look[3]]); x.fillRect(0, sea, w, h - sea)
  for (let i = 0; i < 620; i++) { const y = sea + (h - sea) * rnd() ** 1.5, k = (y - sea) / (h - sea), near = rnd() < 0.55, at = near ? sx + (rnd() - 0.5) * w * (0.05 + k * 0.26) : rnd() * w; x.fillStyle = near ? `${look[4]}${Math.round(40 + rnd() * 130).toString(16).padStart(2, '0')}` : `rgba(255,255,255,${0.03 + rnd() * 0.06})`; x.beginPath(); x.ellipse(at, y, (14 + rnd() * 56) * (0.35 + k), 0.8 + k * 2.6, 0, 0, 7); x.fill() }
  if (tall) {
    const bx = w * 0.68, top = h * 0.24, foot = h * 0.66, beam = x.createLinearGradient(bx, 0, 0, 0); beam.addColorStop(0, '#fff0c8bb'); beam.addColorStop(1, '#fff0c800'); x.fillStyle = beam; x.beginPath(); x.moveTo(bx, top + 14); x.lineTo(0, top - 150); x.lineTo(0, top + 60); x.fill()
    x.fillStyle = '#0e0a20'; x.beginPath(); x.moveTo(w * 0.36, h * 0.72); x.quadraticCurveTo(w * 0.6, foot - 40, w, foot - 10); x.lineTo(w, h * 0.78); x.quadraticCurveTo(w * 0.7, h * 0.74, w * 0.36, h * 0.72); x.fill()
    x.fillStyle = grad(top, foot, [0, '#efe3ea'], [1, '#8d7693']); x.beginPath(); x.moveTo(bx - 34, top + 44); x.lineTo(bx + 34, top + 44); x.lineTo(bx + 62, foot); x.lineTo(bx - 62, foot); x.fill()
    x.fillStyle = '#b1473f'; for (const y of [0.32, 0.45, 0.58]) { const k = (h * y - top) / (foot - top), r = 34 + 28 * k; x.fillRect(bx - r, h * y, r * 2, 74) } x.fillStyle = '#1a1230'; x.fillRect(bx - 48, top + 32, 96, 14); x.fillStyle = '#fff3cf'; x.fillRect(bx - 24, top - 8, 48, 42); x.fillStyle = '#1a1230'; x.beginPath(); x.moveTo(bx - 36, top - 8); x.lineTo(bx, top - 46); x.lineTo(bx + 36, top - 8); x.fill()
  }
  // How it looks before it's done.
  const rough = name === 'draft-1' ? 40 : name === 'draft-2' ? 11 : 0
  if (rough) { const c2 = document.createElement('canvas'); c2.width = w; c2.height = h; const y = c2.getContext('2d')!; y.filter = `blur(${rough}px)`; y.drawImage(c, -60, -40, w + 120, h + 80); const at = c2.toDataURL('image/jpeg', 0.8); painted.set(name, at); return at }
  const at = c.toDataURL('image/jpeg', 0.9)
  painted.set(name, at); return at
}
