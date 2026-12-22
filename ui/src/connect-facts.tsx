import type { ConnectService, MadeCost } from './types'

/// What Savrion says about each service. To add one: a line here, and its side in the engine.
export type Facts = { name: string; /** One line, before it's connected. */ does: string; site: string; /** Where a key is made. */ key: string; costs: string }
export const facts: Record<ConnectService, Facts> = {
  openai: { name: 'OpenAI', does: 'Makes and changes pictures', site: 'api.openai.com', key: 'https://platform.openai.com/api-keys', costs: 'https://platform.openai.com/usage' },
  openrouter: { name: 'OpenRouter', does: 'Many models with one key, also for pictures', site: 'openrouter.ai', key: 'https://openrouter.ai/settings/keys', costs: 'https://openrouter.ai/activity' },
  elevenlabs: { name: 'ElevenLabs', does: 'Reads text aloud in a voice you choose', site: 'api.elevenlabs.io', key: 'https://elevenlabs.io/app/settings/api-keys', costs: 'https://elevenlabs.io/app/usage' },
}

// The marks as each service draws them itself, in black or white. OpenAI and ElevenLabs are from Simple Icons (CC0 1.0), OpenRouter
// from openrouter.ai/brand. Each belongs to its owner and only says which service it is.
const marks: Record<ConnectService, [string, string]> = {
  openai: ['0 0 24 24', 'M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z'],
  openrouter: ['19.82 17.199 365.556 258.298', 'M303.9475,17.19926c42.79734,0,77.48933,34.69327,77.48933,77.48933s-34.69199,77.48933-77.48933,77.48933l76.86166,76.86244c9.76367,9.76313,2.84903,26.45667-10.95697,26.45667h-220.88335c-71.32686,0-129.14889-57.82202-129.14889-129.14889S77.64197,17.19926,148.96884,17.19926h154.97866ZM148.96884,68.85881c-42.79607,0-77.48933,34.69327-77.48933,77.48933s34.69327,77.48933,77.48933,77.48933,77.48933-34.69327,77.48933-77.48933-34.69327-77.48933-77.48933-77.48933Z'],
  elevenlabs: ['0 0 24 24', 'M4.6035 0v24h4.9317V0zm9.8613 0v24h4.9317V0z'],
}
export const ServiceLogo = ({ of, z = 20 }: { of: ConnectService; z?: number }) =>
  <svg aria-hidden className="cn-logo" width={`${z}rem`} height={`${z}rem`} viewBox={marks[of][0]} fill="currentColor"><path d={marks[of][1]} /></svg>

const cents = new Intl.NumberFormat('en', { style: 'currency', currency: 'USD', minimumFractionDigits: 2, maximumFractionDigits: 2 })
export const dollars = (n: number) => (n > 0 && n < 0.01 ? 'less than $0.01' : cents.format(n))
export const amount = (n: number, credits: boolean) => (credits ? `${Math.round(n).toLocaleString('en')} ${Math.round(n) === 1 ? 'credit' : 'credits'}` : dollars(n))
/// What a picture or speech cost, when its service said so.
export function priceOf(c: MadeCost): string | null {
  const [n, credits] = c.usd != null ? [c.usd, false] : [c.credits, true]
  return n == null ? null : (c.about ? 'about ' : '') + amount(n, credits)
}
