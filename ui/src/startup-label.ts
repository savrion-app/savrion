// The native bridge decides whether startup is available. The OS name only affects wording.
export const startupLabel = (platform = globalThis.navigator?.platform ?? '') =>
  /^Win/i.test(platform) ? 'Start Savrion with Windows' : 'Start Savrion when you sign in'

export const onWindows = () => /^Win/i.test(globalThis.navigator?.platform ?? '')

/// What this system calls itself, and the program that shows folders. WebKit tells nothing but this one word.
export const systemName = (platform = globalThis.navigator?.platform ?? '') =>
  /^Win/i.test(platform) ? 'Windows' : /^Mac/i.test(platform) ? 'macOS' : /^Linux/i.test(platform) ? 'Linux' : ''
export const inFolders = (platform = globalThis.navigator?.platform ?? '') =>
  /^Win/i.test(platform) ? 'in Explorer' : /^Mac/i.test(platform) ? 'in Finder' : 'in the file manager'
/// Its name alone, for a list that says "Open in" above it.
export const folderApp = (platform?: string) => { const s = inFolders(platform).replace(/^in (the )?/, ''); return s[0].toUpperCase() + s.slice(1) }

/// Which part of an install guide is yours: "choose Windows".
export function guidePart(platform = globalThis.navigator?.platform ?? '') {
  if (/^Win/i.test(platform)) return 'choose Windows'
  return `follow the instructions for ${/^Mac/i.test(platform) ? 'macOS' : /^Linux/i.test(platform) ? 'Linux' : 'your computer'}`
}
export function installHint(platform = globalThis.navigator?.platform ?? '') {
  const part = guidePart(platform)
  return `${part[0].toUpperCase()}${part.slice(1)}, then check again here.`
}
