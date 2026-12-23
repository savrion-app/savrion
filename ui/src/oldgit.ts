import { systemName } from './startup-label'
import type { Problem } from './types'

/// A Git that is there, but that projects can't use: too old, or without a security update (crates/git/src/run.rs). Then "get Git"
/// isn't enough: on Ubuntu before 24.04 and on a Mac the usual way brings the old one again.
/// "security update", the version after it and the two lines of `detail` are read from there.
/// `how` is what to do, `type` a command for the terminal and `at` the program that was found. Null: there is no Git at all.
/// The steps are those of Git's own pages (git-scm.com/install, read on 23 December 2026).
export function oldGit(p: Problem | null, system = systemName()): { title: string; how: string; type?: string; at: string } | null {
  const [, version, at = ''] = /^git version (\S+)[^\n]*(?:\n([^\n]+))?/.exec(p?.detail ?? '') ?? []
  if (!version) return null
  const short = /^\d+(\.\d+){0,2}/.exec(version)?.[0], name = short ? `Git ${short}` : 'This Git', safe = !p!.text.includes('security update')
  const title = safe ? `${name} is too old for projects` : `${name} misses a security update`
  const newer = /Git (\d+(?:\.\d+)*) or newer/.exec(p!.text)?.[1]
  // The system keeps the number and brings only the repair. `apt install` renews a package that is there, and nothing else.
  if (system === 'Linux' && !safe) return { title, at, how: `The updates of your system repair that${newer ? `, and so does Git ${newer} or newer` : ''}. On Ubuntu and Debian, type this in a terminal:`, type: 'sudo apt update && sudo apt install git' }
  if (system === 'Linux') return { title, at, how: 'Get Git shows how to get a newer one. On Ubuntu, type this in a terminal:', type: 'sudo add-apt-repository ppa:git-core/ppa && sudo apt update && sudo apt install git' }
  // Apple's own came with its command line tools or Xcode, and nobody has to remove those. Its /usr/bin/git only starts that one.
  if (system === 'macOS') return { title, at: /^\/(usr\/bin|Library\/Developer|Applications\/Xcode[^/]*)\//.test(at) ? '' : at, how: 'Get Git shows how to get a newer one. With Homebrew, type this in Terminal:', type: 'brew install git' }
  return { title, at, how: `Choose Get Git and run its setup.${safe ? '' : ' The newest one has it.'} It’s free.` }
}
/// There is a Git, and it isn't about that one: Savrion couldn't try it out. Then only what the engine says is true.
export const untried = (p: Problem | null) => !!p?.detail && !p.detail.startsWith('git version ')
