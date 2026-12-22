/// A number as people type it, in English and in Dutch, German or French. A last comma or point with one or two digits behind it is
/// the decimal sign, every other one keeps thousands apart: 2,50 and 2.50 are two and a half, 1.000.000 and 1,000,000 and 1 000 000 a
/// million. What can be read in two ways is refused with a reason, so nobody gets a limit ten or a hundred times as high.
/// `whole`: what to say when it isn't a whole number.
export type Typed = { n: number } | { why: string }
export function readNumber(text: string, whole?: string): Typed {
  const s = text.trim().replace(/^(?:US)?\$\s*|\s*[$%]$/gi, '')
  if (!/^[\d.,\s'’]*\d[\d.,\s'’]*$/.test(s)) return { why: 'Type only a number, such as 1,000,000 or 2.50' }
  const last = /^([^]*)([.,])(\d*)$/.exec(s)
  if (last && !last[3]) return { why: `Type what comes after the ${last[2] === ',' ? 'comma' : 'point'}, or leave it out` }
  // 0.125 can't be thousands.
  const cut = last && (last[3].length < 3 || (last[1] === '0' && last[3].length === 3)) ? last : null, front = cut ? cut[1] || '0' : s, back = cut?.[3] ?? ''
  const clear = /^\d+$/.test(front) || (/^[1-9]\d{0,2}([.,\s'’])\d{3}(?:\1\d{3})*$/.test(front) && !(cut && front.includes(cut[2])))
  if (!clear) return { why: 'This can be read in two ways. Type it like 1,000,000 or 2.50' }
  if (whole && +back) return { why: whole }
  return { n: Number(`${front.replace(/\D/g, '')}.${back || 0}`) }
}
