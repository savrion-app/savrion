import { soundLabels, type SoundChoices, type SoundEdit } from './sound-choices'

// Silent mirror of the desktop preference. No audio or desktop notification APIs.
export function demoSounds() {
  const key = 'demo-notification-sounds'
  const off: SoundChoices = { enabled: false, revision: 0, asked: false, done: false, failed: false, automation: false, tray: false }
  const read = (): SoundChoices => {
    try {
      const v = JSON.parse(localStorage.getItem(key) ?? 'null')
      return v && Number.isInteger(v.revision) && v.revision > 0 && v.revision <= 0xffffffff &&
        Object.keys(v).length === Object.keys(off).length && Object.keys(off).every(k => k === 'revision' || typeof v[k] === 'boolean') ? v : off
    } catch { return off }
  }
  let failed: SoundEdit | null = null
  Object.assign(window, { soundDecision(event: keyof typeof soundLabels) {
    const saved = read()
    return !failed && saved.enabled && Object.hasOwn(soundLabels, event) && saved[event] ? 'system' : 'silent'
  } })
  return async (edit?: SoundEdit) => {
    const saved = read()
    if (!edit) return saved
    if (edit.revision !== saved.revision || saved.revision === 0xffffffff) throw Error('Changed elsewhere')
    if (failed && (failed.key !== edit.key || failed.on !== edit.on) && !(edit.key === 'enabled' && !edit.on)) throw Error('Retry first')
    const next = { ...saved, revision: saved.revision + 1, [edit.key]: edit.on }
    failed = edit
    localStorage.setItem(key, JSON.stringify(next))
    failed = null
    return next
  }
}
