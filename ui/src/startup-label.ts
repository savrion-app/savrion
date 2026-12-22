// The native bridge decides whether startup is available. The OS name only affects wording.
export const startupLabel = (platform = globalThis.navigator?.platform ?? '') =>
  /^Win/i.test(platform) ? 'Start Savrion with Windows' : 'Start Savrion when you sign in'

export const onWindows = () => /^Win/i.test(globalThis.navigator?.platform ?? '')

export function installHint(platform = globalThis.navigator?.platform ?? '') {
  if (/^Win/i.test(platform)) return 'Choose Windows, then check again here.'
  const os = /^Mac/i.test(platform) ? 'macOS' : /^Linux/i.test(platform) ? 'Linux' : 'your computer'
  return `Follow the instructions for ${os}, then check again here.`
}
