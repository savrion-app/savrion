import type { AgentKind, Computer, Computers, Reply, Request, Spot, Task } from './types'

/// Other computers, for the demo and the tests. Like demo.ts it's never part of the real app. ?computers: two of them and a Linux.
/// ?nossh: this computer has no ssh. ?codexcloud: Codex can work in its cloud. ?spot=new_key, other_key, wants_key, no_name,
/// no_answer or no_shell: how connecting goes. ?noagent: nothing is installed there. ?spottask: a task of each kind is there.

type Needs = { on: (k: string) => boolean; wait: (ms: number) => Promise<unknown>; no: (text: string) => never; make: (words: string, agent: AgentKind, more: Partial<Task>) => Task }
const why: Record<string, string> = {
  new_key: 'This computer doesn’t know Studio yet. Connect to it once in a terminal, compare the key it shows with the key of that computer, and then check again.',
  other_key: 'Studio has another key than before. That happens when it was installed again, but also when something sits in between. Savrion doesn’t connect until you looked at it in a terminal.',
  wants_key: 'Studio asks for a key or a password that ssh can’t give by itself. Set up a key for it, or add your key to ssh-agent, and then check again. Savrion never asks for it.',
  no_name: 'There is no computer with the address of Studio. Look at the address in Settings, Agents and models, Other computers.',
  no_answer: 'Studio doesn’t answer. It can be off, asleep or on another network.',
  no_shell: 'Studio seems to run Windows. Savrion can work there through WSL on that computer, or on Linux and Mac.',
}
export function spotsDemo({ on, wait, no, make }: Needs) {
  const q = new URLSearchParams(location.search), goes = q.get('spot'), seen = () => ({ system: 'Linux', agents: on('noagent') ? [] : [{ agent: 'claude' as const, version: '2.1.350' }, { agent: 'codex' as const, version: '0.179.0' }], at: new Date().toISOString() })
  const one = (c: Partial<Computer> & Pick<Computer, 'id' | 'name' | 'address'>): Computer => ({ kind: 'ssh', folders: [], seen: null, problem: null, why: null, ...c })
  let all: Computer[] = on('computers') || on('spottask') ? [one({ id: 'ssh:me@studio', name: 'Studio', address: 'me@studio', folders: ['/home/me/work/shop'], seen: seen() }), one({ id: 'ssh:build', name: 'A build machine with quite a long name', address: 'build.example.com:2222' })] : []
  const list = (): Reply => ({ is: 'computers', computers: { all: structuredClone(all), linuxes: on('computers') && !all.some((c) => c.kind === 'wsl') ? ['Ubuntu'] : [], ssh: !on('nossh'), cloud: on('codexcloud') || on('spottask') ? ['codex'] : [] } satisfies Computers })
  const tree: Record<string, string[]> = { '/home/me': ['documents', 'work'], '/home/me/work': ['a folder with spaces', 'shop', 'website'], '/': ['etc', 'home', 'tmp'], '/home': ['me'] }
  const spot = (kind: Spot['kind']): Spot => (kind === 'cloud' ? { on: '', kind, name: 'Cloud', folder: 'C:\\code\\shop' } : { on: 'ssh:me@studio', kind, name: 'Studio', folder: '/home/me/work/shop' })
  return {
    begin() {
      if (!on('spottask')) return
      make('Tidy the photo folder', 'claude', { works: 'alone', spot: spot('ssh'), state: 'answered' })
      make('Write tests for the cart', 'codex', { works: 'alone', spot: spot('cloud'), state: 'working' })
      make('Speed up the import', 'claude', { works: 'alone', spot: spot('ssh'), state: 'failed', problem: { kind: 'other', text: 'The connection with Claude Code on Studio was lost. What ran there may have gone on for a while. Look what changed there before you go on.', detail: null } })
    },
    async answer(r: Request): Promise<Reply | null> {
      switch (r.cmd) {
        case 'computers.read': return list()
        case 'computer.add': {
          const { kind, name, address } = r.args
          if (!/^[\w.@:\- ]+$/.test(address) || address.startsWith('-')) no('This isn’t an address that Savrion can use. Type it like name@computer, or the name that you gave it in your ssh settings.')
          if (all.some((c) => c.address === address)) no('This computer is in your list already.')
          all = [...all, one({ id: `${kind}:${address}`, kind, name: name || address.split('@').at(-1)!, address })]
          return list()
        }
        case 'computer.change': all = all.map((c) => (c.id === r.args.id ? { ...c, name: r.args.name || c.name, address: r.args.address } : c)); return list()
        case 'computer.remove': all = all.filter((c) => c.id !== r.args.id); return list()
        case 'computer.check': {
          await wait(900)
          all = all.map((c) => (c.id !== r.args.id ? c : goes && why[goes] ? { ...c, problem: why[goes], why: goes as Computer['why'] } : { ...c, seen: seen(), problem: null, why: null }))
          return list()
        }
        case 'computer.folders': {
          await wait(500)
          if (goes && why[goes]) no(why[goes])
          const folder = r.args.folder || '/home/me'
          return { is: 'computer_folders', folders: { folder, inside: tree[folder] ?? [] } }
        }
        case 'task.start_at': {
          await wait(300)
          const c = all.find((x) => x.id === r.args.on)
          if (r.args.on && !r.args.folder) no('Choose a folder on that computer first.')
          if (r.args.on && r.args.agent === 'codex' && r.args.setting === 'ask_me') no('Codex can’t ask you before a step when it works on another computer. Choose Plan first, Automatic or Full access.')
          return { is: 'task', task: make(r.args.text.split(/\s+/).slice(0, 6).join(' ') || 'New task', r.args.agent, { works: 'alone', state: 'starting', setting: r.args.setting, model: r.args.model, effort: r.args.effort, spot: c ? { on: c.id, kind: c.kind, name: c.name, folder: r.args.folder } : { on: '', kind: 'cloud', name: 'Cloud', folder: r.args.folder } }) }
        }
      }
      return null
    },
  }
}
