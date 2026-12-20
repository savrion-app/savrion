export const soundLabels = {
  asked: 'A task asks a question',
  done: 'A task finishes',
  failed: 'A task fails',
  automation: 'An automation needs attention',
  tray: 'Savrion stays in the tray',
}
export type SoundKey = keyof typeof soundLabels | 'enabled'
export type SoundChoices = Record<SoundKey, boolean> & { revision: number }
export type SoundEdit = { key: SoundKey; on: boolean; revision: number }
