import type { Dictated, Dictation, Missed } from './dictation'
import type { Link } from './link'

/// The desktop window's part of speaking a message, played. `?nomic`: no microphone. `?speech`: the model is already here.
/// `?dct=<state>`: away, broken, wrong, room or save (the download fails), slow (it takes long), denied, none or busy (the
/// microphone doesn't open), silent, memory. The voice is made here: the recording never opens the real microphone.
export function dictationOf(on: (k: string) => boolean): Pick<Link, 'dictation' | 'onDictation' | 'listen' | 'sound'> {
  const state = new URLSearchParams(location.search).get('dct'), all: ((d: Dictation) => void)[] = []
  let d: Dictation = { can: true, mic: !on('nomic'), settings: true, getting: null, trouble: null,
    models: [{ id: 'parakeet', size: 486_280_096, here: on('speech') }, { id: 'whisper', size: 193_749_056, here: false }] }
  let hear: ((h: Dictated) => void) | null = null, timer = 0, bytes = 0
  const change = (c: Partial<Dictation>) => { d = { ...d, ...c }; for (const f of all) f(d) }
  const here = (id: string, is: boolean) => d.models.map((m) => (m.id === id ? { ...m, here: is } : m))
  voice(state)
  return {
    onDictation: (f) => { all.push(f) },
    async dictation(what) {
      if (what.do === 'get') {
        change({ getting: { id: what.id, part: 0 }, trouble: null })
        timer = window.setInterval(() => {
          const part = d.getting!.part + (state === 'slow' ? 1 : 10)
          if (part >= 40 && ['away', 'broken', 'wrong', 'room', 'save'].includes(state ?? '')) { clearInterval(timer); change({ getting: null, trouble: state as Missed }) }
          else if (part >= 100) { clearInterval(timer); change({ getting: null, models: here(what.id, true) }) }
          else change({ getting: { id: what.id, part } })
        }, state === 'slow' ? 500 : 80)
      } else if (what.do === 'stop') { clearInterval(timer); change({ getting: null }) }
      else if (what.do === 'remove') change({ models: here(what.id, false), trouble: null })
      else if (what.do === 'cancel') hear = null
      else if (what.do === 'end') {
        const h = hear
        ;(window as { heardBytes?: number }).heardBytes = bytes
        if (state !== 'silent' && state !== 'memory') setTimeout(() => h?.({ is: 'words', text: 'Make the buttons on the start page larger.' }), 200)
        setTimeout(() => h?.(state === 'memory' ? { is: 'failed', why: 'memory' } : { is: 'done' }), 400)
      } else if (what.do === 'settings') ((window as { opened?: string[] }).opened ??= []).push('microphone')
      return d
    },
    async listen(_id, _speaks, f) { hear = f; bytes = 0; setTimeout(() => f({ is: 'ready' }), 100) },
    async sound(part) { bytes += part.length },
  }
}

/// A tone that swells and fades like somebody talking, in place of the microphone.
function voice(state: string | null) {
  const media = navigator.mediaDevices
  if (!media) return
  media.getUserMedia = async () => {
    const name = { denied: 'NotAllowedError', none: 'NotFoundError', busy: 'NotReadableError' }[state ?? '']
    if (name) throw new DOMException('Played', name)
    const c = new AudioContext(), tone = new OscillatorNode(c, { frequency: 180 }), out = c.createMediaStreamDestination(), loud = new GainNode(c, { gain: state === 'silent' ? 0 : 0.12 })
    if (state !== 'silent') for (const [frequency, gain] of [[2.7, 0.07], [0.6, 0.05]]) { const slow = new OscillatorNode(c, { frequency }), by = new GainNode(c, { gain }); slow.connect(by).connect(loud.gain); slow.start() }
    tone.connect(loud).connect(out); tone.start()
    return out.stream
  }
}
