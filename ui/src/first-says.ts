import type { Setting } from './types'

export const says: Partial<Record<Setting, string>> = { on_its_own: 'Agents can run anything on this computer without asking.', automatic: 'Agents ask before something risky or outside their folder.', ask_me: 'Agents ask before every edit and every command.' }
