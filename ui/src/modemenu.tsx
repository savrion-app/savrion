import { count, cx, Icon, usePop } from './kit/kit'
import { icons, type ModeMenuProps, modes } from './mode'
import { agentName, allowedNow, sAllowed, settingName, useSignal, useWorld } from './store'
import { keyOf } from './theme'
import type { Setting } from './types'

/// What each one lets an agent do, said the same everywhere.
export const modeWords: Record<Setting, string> = {
  on_its_own: 'Works without asking. It can run anything on this computer.',
  automatic: 'Asks before something risky or outside its folder.',
  ask_me: 'Asks before every edit and command.',
  plan_first: 'Only reads, then shows you a plan.',
}

/// The same, as short as it goes: beside the permission in the composer's menu.
export const brief: Record<Setting, string> = { on_its_own: 'Agents run anything without asking', automatic: 'Agents ask before risky steps', ask_me: 'Agents ask before every edit and command', plan_first: 'Agents only read and show a plan first' }

const requestWords: Record<Setting, string> = {
  on_its_own: modeWords.on_its_own,
  automatic: 'Savrion checks steps the agent asks about.',
  ask_me: 'Review edits and commands the agent asks about.',
  plan_first: 'Request a plan before any changes.',
}

/// The four choices and what the chosen one means. In its own menu (automations, issues), and as a page of the composer's menu.
/// `menu`: the choices are not in a menu of their own (a page of another dialog), so they bring one.
export function ModeList({ value, agent, set, task, menu }: Omit<ModeMenuProps, 'close'> & { menu?: boolean }) {
  useSignal(sAllowed)
  const w = useWorld(), kind = task ? w.tasks.get(task)?.agent : undefined
  const maySkip = w.all.some((a) => a.acp?.asks_first === false && (kind ? a.kind === kind : agentName(a.kind) === agent))
  const words = maySkip ? requestWords : modeWords, n = allowedNow(task ?? null)
  const choices = modes.map((s) => (
      <button key={s} type="button" role="menuitemradio" aria-checked={s === value} className={cx('mode', s === value && 'on')} onClick={() => set(s)}>
        <Icon n={icons[s]} z={16} className={s === 'on_its_own' ? 'amf' : undefined} /><span><b>{settingName[s]}</b><small>{words[s]}</small></span>{s === value && <Icon n="check" z={16} />}
      </button>))
  return <>
    {menu ? <div role="menu" aria-label="Setting" className="mode-g">{choices}</div> : choices}
    {maySkip ? <p className="menu-f">This agent can change files and run commands without asking, even with Ask me or Plan first.</p>
      : value === 'automatic' ? <p className="menu-f">Automatic reads each command before it runs. That’s a good guard, but not a wall: your tests run whatever is in them.</p>
      : value === 'on_its_own' ? <p className="menu-f">Before a command deletes something nobody could bring back, Savrion moves it to a safe place. It can’t see a script that deletes by itself, or a command that writes over a large file without a copy.</p>
      : n > 0 && value === 'ask_me' && <p className="menu-f">{count(n, 'step')} you allowed before {n === 1 ? 'goes' : 'go'} without a question. They’re in Settings, Permissions.</p>}
    {(value === 'ask_me' || value === 'plan_first') && (kind ?? w.all.find((a) => agentName(a.kind) === agent)?.kind) === 'codex' && <p className="menu-f">Codex can’t ask before it searches the web, so it doesn’t search here. It can with Automatic and Full access.</p>}
  </>
}

export function ModeMenu({ close, set, ...p }: ModeMenuProps) {
  const box = usePop(close)
  return (
    <div ref={box} className="menu modes" role="menu" aria-label={`How much may ${p.agent} decide?`}>
      <div className="menu-h">How much may {p.agent} decide?<span>{keyOf('mode')}</span></div>
      <ModeList {...p} set={(s) => { close(); set(s) }} />
    </div>
  )
}
