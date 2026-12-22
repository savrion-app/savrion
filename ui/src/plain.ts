import type { Question, Step } from './protocol'

/// What a command does, in plain words, when we are sure: it writes these files, and then runs the rest. Null for everything else.
/// Only where nothing is filled in while it runs: a name or a text with a variable in it could be something else than it looks like.
type Writes = { files: { name: string; adds: boolean }[]; rest: string }
const NAME = String.raw`(?:'([^'\n$\`*?]+)'|"([^"\n$\`*?]+)"|([\w./\\:-]+))`
const OPTION = String.raw`(?: +(?:-Encoding +[\w-]+|-NoNewline|-Force))*`
/// PowerShell: @'…'@ | Set-Content file. With @"…"@ PowerShell fills in variables, and then we don't know the text.
const PIPED = new RegExp(String.raw`^'@ *\| *(Set-Content|Out-File|Add-Content)\b${OPTION} +(?:-(?:Literal|File)?Path +)?${NAME}${OPTION} *(?=$|[;\n])`, 'i')
/// Bash: cat > file <<'EOF' … EOF, and cat <<'EOF' > file.
const CAT = new RegExp(String.raw`^cat *(?:(>>?) *${NAME} *<< *(['"])(\w+)\5|<< *(['"])(\w+)\7 *(>>?) *${NAME}) *\n`)
/// The text ends at the first line that ends it, as the shell sees it. What follows there decides, not a later one.
export function writes(cmd: string): Writes | null {
  let rest = cmd.replace(/\r\n/g, '\n').trim()
  const files: Writes['files'] = []
  for (;;) {
    let m: RegExpExecArray | null = null, end = 0, name = ''
    if (/^@'[ \t]*\n/.test(rest)) {
      const at = rest.indexOf("\n'@") + 1
      m = at ? PIPED.exec(rest.slice(at)) : null
      if (!m) break
      name = m[2] ?? m[3] ?? m[4]; end = at + m[0].length
    } else if ((m = CAT.exec(rest))) {
      const stop = `\n${m[6] ?? m[8]}\n`, from = m[0].length - 1, at = (rest.slice(from) + '\n').indexOf(stop)
      if (at < 0) break
      name = m[2] ?? m[3] ?? m[4] ?? m[10] ?? m[11] ?? m[12]; end = from + at + stop.length - 1
    } else break
    // A name that begins with a dash is an option we don't know.
    if (name.startsWith('-')) break
    files.push({ name, adds: /^(add|>>)/i.test(m[1] ?? m[9]) })
    rest = rest.slice(end).replace(/^[\s;]+/, '')
  }
  return files.length ? { files, rest } : null
}
const and = (all: string[]) => (all.length > 4 ? `${all.slice(0, 3).join(', ')} and ${all.length - 3} more` : all.length > 1 ? `${all.slice(0, -1).join(', ')} and ${all.at(-1)}` : all[0])
const unique = (all: string[]) => [...new Set(all)]
/// “Writes index.html and style.css, then runs node --check script.js”.
export function plainly(cmd: string): string | null {
  const w = writes(cmd)
  if (!w) return null
  const of = (adds: boolean) => unique(w.files.filter((f) => f.adds === adds).map((f) => f.name.replace(/^\.[\\/]/, ''))), [made, more] = [of(false), of(true)]
  const said = [made.length && `writes ${and(made)}`, more.length && `adds to ${and(more)}`].filter(Boolean).join(' and '), lines = w.rest ? w.rest.split('\n').length : 0
  const then = !lines ? '' : lines === 1 && w.rest.length <= 80 ? `, then runs ${w.rest}` : `, then runs ${lines === 1 ? 'a long command' : `${lines} more lines`}`
  return said[0].toUpperCase() + said.slice(1) + then
}
/// One line for a command: what it does, or how it begins. The whole text is one click away.
export function brief(cmd: string): string {
  const said = plainly(cmd)
  if (said) return said
  const lines = cmd.trim().split(/\r?\n/)
  return lines.length > 1 ? `Runs ${lines.length} lines: ${lines[0].slice(0, 120)} …` : cmd
}
const DID: Record<string, [string, string]> = { Opened: ['Opening', 'Open'], Clicked: ['Clicking', 'Click'], Typed: ['Typing', 'Type'], Emptied: ['Emptying', 'Empty'], Looked: ['Looking', 'Look'], Took: ['Taking', 'Take'], Checked: ['Checking', 'Check'], Read: ['Reading', 'Read'], Used: ['Using', 'Use'], Made: ['Making', 'Make'], Changed: ['Changing', 'Change'] }
/// A step with the page in the browser tab says what it did. This says it for one that runs, is asked, or didn't happen.
export function pageLine(title: string, state: 'run' | 'ok' | 'fail' | 'cut' | 'not' | 'ask'): string {
  const at = title.indexOf(' '), of = DID[title.slice(0, at)], rest = title.slice(at)
  if (!of || state === 'ok') return title
  const [now, plain] = of
  return (state === 'run' ? now : state === 'ask' ? plain : state === 'cut' ? `Was ${now.toLowerCase()}` : `${state === 'fail' ? 'Couldn’t' : 'Didn’t'} ${plain.toLowerCase()}`) + rest
}
/// The same tool of the agent reads the terminals that you opened in the chat. Those aren't the page.
export const isTerm = (s: Pick<Step, 'kind' | 'title'>) => s.kind === 'page' && s.title === 'Read your terminal'
/// What a step is called in a line of text.
export const called = (s: Step) => (s.kind === 'command' ? brief(s.title) : s.title)
/// The same for one that still has to happen.
export const wished = (s: Step) => (s.kind === 'page' || s.kind === 'make' ? pageLine(s.title, 'ask') : called(s))

/// All steps that a question is about: every file of one edit. Old chats only have the one.
export const stepsOf = (q: Question): Step[] => (q.steps?.length ? q.steps : q.step ? [q.step] : [])
export const askedFor = (q: Question) => { const all = stepsOf(q); return all.length > 1 ? and(all.map((s) => s.title)) : all[0] ? wished(all[0]) : '' }
