// What the pretend agent of the long run answers, so that the run knows every letter of it beforehand.
const T = '`'.repeat(3), box = (is, text) => `${T}${is}\n${text}\n${T}`
/// The name of message `n`, in what is sent (`m`) and in its answer (`a`). None is a part of another one.
export const tag = (n, is = 'm') => `${is}${String(n).padStart(4, '0')}q`
/// "m0017q soak stream 40": which message, what it does and how much.
export const asked = (text) => { const all = [...text.matchAll(/m(\d{4})q soak (\w+) ?(\d*)/g)].at(-1); return all && { n: +all[1], kind: all[2], size: +all[3] || 0 } }
const VISUALS = [
  box('chart', JSON.stringify({ type: 'bar', title: 'Visits', labels: ['Mon', 'Tue', 'Wed'], values: [3, 5, 4], unit: 'visits' })),
  box('svg', '<svg viewBox="0 0 400 120" xmlns="http://www.w3.org/2000/svg"><title>A sign</title><rect width="400" height="120" fill="#c8285a"/></svg>'),
  box('visual 210', '<title>Two halves</title><style>.a,.b{height:90px}.a{background:#1c6b78}.b{background:#e8a37a}</style><div class="a"></div><div class="b"></div>'),
]
const line = (n, k, of) => k % 9 === 8 ? box('ts', `export function total${k}(items: Item[]) {\n  return items.reduce((sum, item) => sum + item.price * item.quantity, ${n})\n}`)
  : k % 9 === 5 ? `- Point ${k} of ${of}: the order keeps one key\n- And every retry sends **that same key** again`
  : `${tag(n, 'a')} line ${k} of ${of} looks at how the order is paid, where the retry starts and what \`charge(order)\` gives back when the line drops.`
/// The whole answer to one message.
export function answer({ n, kind, size }) {
  const of = { stream: size, long: size, crash: 60, visual: 3 }[kind] || 6, all = Array.from({ length: of }, (_, i) => line(n, i + 1, of))
  if (kind === 'visual') all.push(...VISUALS)
  return [...all, `The end of ${tag(n, 'a')}.`].join('\n\n')
}
