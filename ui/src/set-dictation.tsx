import { begin, type Choice, choose, chosen, fetchModel, hasBetter, languageName, languages, missed, modelFor, removeModel, sizeOf, stopModel, talk, usual } from './dictation'
import { B } from './kit/kit'
import { mic } from './mic'
import { Block, Line, Select } from './setkit'
import { useSignal } from './store'

/// Settings, General: the language you speak, and the model that writes it down. Not there without a microphone, unless a model
/// still takes room on the disk.
const makers: Record<string, string> = { parakeet: 'Parakeet Ultra, by Moondream and NVIDIA (CC BY 4.0)', whisper: 'Whisper small, by OpenAI (Apache 2.0)' }
export function Speaking() {
  begin(); useSignal(talk.s); useSignal(mic.s)
  const d = talk.now
  if (!d || (!mic.can && !d.models.some((m) => m.here))) return null
  const c: Choice = chosen() ?? { language: usual(navigator.languages ?? []), small: false }, now = modelFor(c), name = languageName(c.language)
  const sorted = [...languages].sort((a, b) => languageName(a).localeCompare(languageName(b)))
  return <Block t="Speaking a message">
    <Line r={{ t: 'I speak', note: 'Your voice becomes text on this computer. The sound isn’t saved or sent.',
      ui: <Select label="Language you speak" value={name} of={() => sorted.map((l) => [languageName(l), languageName(l)])} set={(n) => choose({ ...c, language: sorted.find((l) => languageName(l) === n)! })} /> }} />
    {d.models.filter((m) => m.here || m.id === now || hasBetter(c.language)).map((m) => {
      const coming = d.getting?.id === m.id
      return <Line key={m.id} r={{ t: m.id === 'parakeet' ? 'Better speech model' : 'Smaller speech model', sub: true,
        note: coming ? `Downloading, ${d.getting!.part}% of ${sizeOf(m.size)}` : d.trouble && m.id === now ? missed(d.trouble) : `${makers[m.id] ?? m.id}. ${sizeOf(m.size)}${m.here && m.id === now ? '. In use' : ''}`,
        ui: coming ? <B k="gho" onClick={stopModel}>Cancel</B>
          : m.here ? <>{m.id !== now && (m.id === 'whisper' || hasBetter(c.language)) && <B k="gho" onClick={() => choose({ ...c, small: m.id === 'whisper' })}>Use this one</B>}<B k="gho" onClick={() => removeModel(m.id)}>Remove</B></>
          : <B k="gho" off={!!d.getting} onClick={() => { choose({ ...c, small: m.id === 'whisper' && hasBetter(c.language) }); fetchModel(m.id) }}>Download</B> }} />
    })}
  </Block>
}
