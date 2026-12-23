import { useEffect, useRef } from 'react'
import { begin, type Choice, choose, chosen, fetchModel, hasBetter, languageName, languages, missed, modelFor, removeModel, sizeOf, stopModel, talk, usual } from './dictation'
import { B } from './kit/kit'
import { mic } from './mic'
import { Block, Line, More, Select } from './setkit'
import { useSignal } from './store'

/// Settings, General: the language you speak, and the model that writes it down. Not there without a microphone, unless a model
/// still takes room on the disk. One line with one button: the model that suits your language, and any other that is on this
/// computer or on its way. The one you don't have, and who made them, are a click away.
const makers: Record<string, string> = { parakeet: 'Parakeet Ultra, by Moondream and NVIDIA (CC BY 4.0)', whisper: 'Whisper small, by OpenAI (Apache 2.0)' }
export function Speaking() {
  begin(); useSignal(talk.s); useSignal(mic.s)
  // A line can move out of the fold when you press its button. The focus goes along, so that the keys go on working.
  const pressed = useRef<{ b: Element; model: string } | null>(null)
  useEffect(() => {
    const was = pressed.current
    if (!was || was.b.isConnected) return
    pressed.current = null
    if (!document.activeElement || document.activeElement === document.body) (document.querySelector<HTMLElement>(`[data-model=${was.model}] .b`) ?? document.querySelector<HTMLElement>('[data-model] .b'))?.focus({ preventScroll: true })
  })
  const d = talk.now
  if (!d || (!mic.can && !d.models.some((m) => m.here))) return null
  const c: Choice = chosen() ?? { language: usual(navigator.languages ?? []), small: false }, now = modelFor(c), name = languageName(c.language), better = hasBetter(c.language)
  const sorted = [...languages].sort((a, b) => languageName(a).localeCompare(languageName(b)))
  type Model = (typeof d.models)[number]
  const shows = (m: Model) => m.id === now || m.here || d.getting?.id === m.id, useful = d.models.filter((m) => shows(m) || better), away = useful.filter((m) => !shows(m)), two = d.models.filter((m) => m.here).length > 1
  const called = (m: Model) => (m.id === 'parakeet' ? (better ? (now === m.id ? 'Speech model' : 'Better speech model') : 'Speech model for other languages') : better ? 'Smaller speech model' : 'Speech model')
  const row = (m: Model) => {
    const coming = d.getting?.id === m.id, small = m.id === 'whisper' && better, size = sizeOf(m.size)
    return <div key={m.id} data-model={m.id} onClickCapture={(e) => { const b = (e.target as Element).closest('.b'); if (b) pressed.current = { b, model: m.id } }}><Line r={{ t: called(m),
      note: coming ? `Downloading, ${d.getting!.part}% of ${size}` : d.trouble && m.id === now ? missed(d.trouble)
        : m.here ? `${size} on this computer${two && m.id === now ? '. In use' : ''}` : m.id === now ? `Needed once, before you can speak${small ? '. Makes more mistakes' : ''}` : small ? 'Makes more mistakes' : 'Makes fewer mistakes',
      ui: coming ? <B k="gho" onClick={stopModel}>Cancel</B>
        : m.here ? <>{m.id !== now && (m.id === 'whisper' || better) && <B k="gho" onClick={() => choose({ ...c, small })}>Use this one</B>}<B k="gho" onClick={() => removeModel(m.id)}>Remove</B></>
        : <B k="gho" off={!!d.getting} onClick={() => { choose({ ...c, small }); fetchModel(m.id) }}>Download, {size}</B> }} /></div>
  }
  return <Block t="Speaking a message">
    <Line r={{ t: 'I speak', note: 'Your voice becomes text on this computer. The sound isn’t saved or sent.',
      ui: <Select label="Language you speak" value={name} of={() => sorted.map((l) => [languageName(l), languageName(l)])} set={(n) => choose({ ...c, language: sorted.find((l) => languageName(l) === n)! })} /> }} />
    {useful.filter(shows).map(row)}
    <More className="speech" t={away.length ? `${away[0].id === 'whisper' ? 'Smaller' : 'Better'} model, and who made them` : useful.length > 1 ? 'Who made them' : 'Who made it'}>
      {away.map(row)}
      {useful.map((m) => <p key={m.id}>{called(m)}: {makers[m.id] ?? m.id}. {sizeOf(m.size)}</p>)}
    </More>
  </Block>
}
