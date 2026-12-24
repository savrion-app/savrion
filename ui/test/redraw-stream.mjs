/// Made-up answers of an agent, always the same for one number: words, lists, tables, links, emoji, formulas and blocks of code of
/// every kind, cut in pieces anywhere, also in the middle of a word, a fence or an emoji.
export const random = (seed) => () => { seed = (seed + 0x6D2B79F5) | 0; let t = Math.imul(seed ^ (seed >>> 15), 1 | seed); t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t; return ((t ^ (t >>> 14)) >>> 0) / 4294967296 }
export function answer(seed, blocks = 9) {
  const r = random(seed), n = (k) => Math.floor(r() * k), of = (l) => l[n(l.length)], many = (k, f) => Array.from({ length: k }, (_, i) => f(i))
  const word = () => of(['order', 'the', '**bold words**', '*soft*', '`src/pay.ts:12`', '`a ** b`', '[a link](https://example.com/a_b)', '[named][one]', '🚀', '👩‍👩‍👧', 'naïve', '3~5', '~~gone~~', '$x^2$', 'a_b_c', '<br>', '&amp;', '![chart](chart.png)', 'https://github.com/a/b', '日本語', '\\*', '**', '`', '1.', '|'])
  const words = (k = 3 + n(12)) => many(k, word).join(' ')
  const codeLine = () => of(['const a = `text ${b}`', '/* a comment', 'that goes on */', 'let x = "one"; // two', '', '    return await sum(1, 2)', '// ``` not a fence', '"""', '# heading', '$$', '- a: b', 'path\\to\\file 🚀', '<div class="a">', '@@ not one', '--- a', '+++ b', '`````x', "it's"])
  const fence = (pre = '') => {
    const mark = of(['```', '```', '```', '````', '~~~', '~~~~']), info = of(['ts', 'ts', 'py', 'rust', '', '', 'src/a.ts', 'ts title="a b.ts"', 'json', 'diff', 'sh', 'md', 'css', 'chart.js', 'ts:src/b.ts#L7', 'text'])
    const change = ['--- a/src/a.ts', '+++ b/src/a.ts', '@@ -1,3 +1,4 @@ top', ' one', '-two', '+three', '+four', ' five']
    const inside = [...(n(4) ? [] : [of(['// src/first.ts', '# not a name here', '<!-- index.html -->'])]), ...(n(5) ? many(n(4) ? n(12) : 20 + n(60), codeLine) : [...many(n(3), codeLine), ...change]), ...(n(6) ? [] : ['  ' + mark.slice(0, 2), mark + 'x', '    ' + mark])]
    return [mark + info, ...inside, ...(n(9) ? [mark + of(['', '', ' ', mark[0]])] : [])].map((l) => pre + l).join('\n')
  }
  const block = () => of([
    words, words, () => many(2 + n(3), () => words(5)).join('\n'), fence, fence, fence, () => fence(' '), () => '- ' + words(4) + '\n' + fence('  '),
    () => '#'.repeat(1 + n(4)) + ' ' + words(4), () => words(3) + '\n' + of(['---', '===', '-']), () => many(1 + n(6), (i) => of(['- ', '- ', `${i + 1}. `, '  - ', '- [x] ']) + words(4)).join('\n'),
    () => '| a | b |\n|---|:-:|\n' + many(n(5), () => `| ${words(2)} | ${words(1)} |`).join('\n'), () => many(1 + n(3), () => '> ' + words(4)).join('\n'), () => '$$\nx = \\frac{1}{2}\n$$', () => '$$ open ' + words(2), () => '\\[ a',
    () => '<details>\n' + words(3) + '\n</details>', () => '<!-- open', () => '***', () => '[one]: https://example.com/one', () => '    indented ' + words(2),
  ])()
  const text = many(1 + n(blocks), block).join(of(['\n\n', '\n\n', '\n']))
  return n(12) ? text : text.replaceAll('\n', '\r\n')
}
export function pieces(text, seed) {
  const r = random(seed), most = [3, 12, 60, 300][Math.floor(r() * 4)], out = []
  for (let i = 0; i < text.length;) { const k = 1 + Math.floor(r() * most); out.push(text.slice(i, i + k)); i += k }
  return out
}
