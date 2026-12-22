import type { Offer } from './catalogue'
import type { IconName } from './kit/icons'
import { apps } from './plugs'
import { shownName } from './shown'
import type { SkillPlan } from './types'

/// What is told about a skill or a plugin before the yes, without drawing it.

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? '' : 's'}`
export type Fact = { icon: IconName; t: string; list?: string[] }
/// A version that isn't from the project it seems to be from, or of which nobody knows. The engine names no maker then, and says why.
export const stranger = (p: SkillPlan): string | undefined => (!p.maker && /^https:/.test(p.source) ? p.notes[0] : undefined)
/// What a careful person would want to know, the most important first.
export function facts(p: SkillPlan, o?: Offer): Fact[] {
  const l: Fact[] = [], all = p.skills, of = (f: (s: SkillPlan['skills'][0]) => string[]) => [...new Set(all.flatMap(f))]
  const runs = of((s) => s.runs), allows = of((s) => s.allows), scripts = of((s) => s.scripts), free = allows.some((a) => /^(Bash|PowerShell)(\((\*|\*:\*|:\*)?\))?$/.test(a) || a === '*'), it = all.length > 1 ? 'They' : 'It'
  const by = p.maker ? shownName(p.maker) : ''
  if (o?.by === 'official') l.push({ icon: 'shield-check', t: `Made by ${by}${p.licence ? `. Its licence is ${shownName(p.licence)}` : ''}` })
  else if (by) l.push({ icon: 'shield-alert', t: `From ${by}, and not checked by Savrion. ${p.licence ? `Its licence is ${shownName(p.licence)}` : 'It has no licence that Savrion knows'}` })
  else if (/^([a-z]:|\/|\\)/i.test(p.source)) l.push({ icon: 'folder', t: 'From a folder on this computer. Savrion can’t see who made it' })
  else if (stranger(p)) l.push({ icon: 'triangle-alert', t: stranger(p)!.replace(/\.$/, '') })
  if (p.says && p.says.toLowerCase() !== p.maker?.toLowerCase()) l.push({ icon: 'pencil', t: `It says that ${shownName(p.says)} made it. Nobody checked that` })
  if (runs.length) l.push({ icon: 'triangle-alert', t: `${it} ${all.length > 1 ? 'run' : 'runs'} ${count(runs.length, 'command')} without asking, each time an agent uses ${all.length > 1 ? 'them' : 'it'}`, list: runs })
  if (free) l.push({ icon: 'triangle-alert', t: `While Claude Code uses ${all.length > 1 ? 'them' : 'it'}, every command runs without asking you` })
  else if (allows.length) l.push({ icon: 'shield-alert', t: `While Claude Code uses ${all.length > 1 ? 'them' : 'it'}, these run without asking you`, list: allows })
  if (scripts.length) l.push({ icon: 'file-code', t: `${it} ${all.length > 1 ? 'come' : 'comes'} with ${count(scripts.length, 'file')} that an agent can run. Your permissions decide whether it asks first`, list: scripts })
  else if (all.some((s) => s.tells) && !runs.length) l.push({ icon: 'file-code', t: `${it} ${all.length > 1 ? 'tell' : 'tells'} agents to use commands. Your permissions decide whether they ask first` })
  if (p.commands.length) l.push(o?.runs === 'text' ? { icon: 'book-open', t: 'It’s text that agents read' } : { icon: 'monitor', t: 'It can run programs on this computer with the same rights as you: your files, your programs and the internet' })
  else if (!runs.length && !allows.length && !scripts.length && !all.some((s) => s.tells) && all.length) l.push({ icon: 'book-open', t: 'Only text that agents read. It goes to the model with your messages' })
  if (p.left.length) l.push({ icon: 'package', t: `Only its skills are added, and not ${apps(p.left.join(', ')).replace(/, ([^,]*)$/, ' and $1')}` })
  return l
}
