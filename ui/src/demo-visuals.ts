import { FRAME, page } from './visual'

/// Answers with charts and small visuals in them, for `?visuals`.
const chart = (x: object) => '```chart\n' + JSON.stringify(x, null, 2) + '\n```'
const months = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec']
export const VISUALS: [string, string][] = [
  ['How many lessons did each month have?', `The new timetable paid off from May on.\n\n${chart({ type: 'line', title: 'Lessons booked a month', unit: 'lessons', labels: months, series: [{ name: '2025', values: [812, 790, 905, 940, 1010, 1180, 1420, 1390, 1105, 960, 890, 840] }, { name: '2026', values: [850, 870, 990, 1080, 1290, 1510, 1790, 1720, 1340, 1190, 1120, null] }] })}\n\nJuly was the best month in both years.`],
  ['And how do the days compare?', `Saturday carries the week.\n\n${chart({ type: 'bar', title: 'Visitors a day', labels: ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'], values: [120, 98, 164, 131, 210, 402, 356] })}\n\nWith the pools next to each other:\n\n${chart({ type: 'bar', title: 'Visitors a day in each pool', unit: 'visitors', labels: ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'], series: [{ name: 'Indoor pool', values: [80, 60, 99, 71, 120, 190, 160] }, { name: 'Outdoor pool', values: [30, 28, 50, 45, 70, 170, 160] }, { name: 'Training pool with a name that goes on', values: [10, 10, 15, 15, 20, 42, 36] }] })}`],
  ['How full is the disk over time?', `It grows, but not fast.\n\n${chart({ type: 'area', title: 'Space used by pictures', unit: 'GB', labels: Array.from({ length: 60 }, (_, i) => `Day ${i + 1}`), values: Array.from({ length: 60 }, (_, i) => +(12 + i * 0.4 + 3 * Math.sin(i / 4)).toFixed(1)) })}`],
  ['Where does the money come from?', `Most of it is subscriptions.\n\n${chart({ type: 'share', title: 'Income by source', unit: '€', labels: ['Subscriptions', 'Single tickets', 'Swimming lessons', 'Food and drinks', 'Gift cards'], values: [48200, 21400, 17900, 9800, 420] })}`],
  ['Draw how a booking goes.', 'A booking goes through three steps:\n\n```svg\n<svg viewBox="0 0 640 150" xmlns="http://www.w3.org/2000/svg" font-family="sans-serif" font-size="15" fill="none" stroke="currentColor"><title>How a booking goes</title><rect x="8" y="45" width="160" height="60" rx="10"/><rect x="240" y="45" width="160" height="60" rx="10"/><rect x="472" y="45" width="160" height="60" rx="10"/><path d="M172 75h58m-8-6 8 6-8 6M404 75h58m-8-6 8 6-8 6"/><g fill="currentColor" stroke="none" text-anchor="middle"><text x="88" y="80">Pick a time</text><text x="320" y="80">Pay</text><text x="552" y="80">Get a ticket</text></g></svg>\n```'],
  ['Show me the three prices as cards.', 'This is how they could look:\n\n```visual 210\n<style>.c{display:flex;gap:12px}.c div{flex:1;padding:16px;border-radius:10px;background:var(--surface)}b{display:block;font-size:22px}small{color:var(--muted)}</style><title>Three prices</title><div class="c"><div>Day<b>€ 6</b><small>One visit</small></div><div>Month<b>€ 32</b><small>Every day</small></div><div>Year<b>€ 290</b><small>Every day, with one guest</small></div></div><details><summary>What is in it?</summary><p>All three pools and the sauna.</p></details>\n```'],
  ['And a sign for the door?', '```svg\n<svg width="360" height="120" xmlns="http://www.w3.org/2000/svg"><rect x="10" y="10" width="340" height="100" rx="14" fill="#1b6ca8"/><text x="180" y="70" fill="#fff" font-size="30" text-anchor="middle" font-family="sans-serif">Pool closed</text></svg>\n```'],
  ['Make one with a mistake in it.', 'This one is broken:\n\n```chart\n{ "type": "bar", "labels": ["a", "b"], "values": [1] }\n```\n\nAnd this one wants to run something:\n\n```visual\n<button onclick="go()">Go</button><script>go()</script>\n```\n\nThe text goes on.'],
]

/// For test/visual-safe.mjs: text that nobody cleaned, in the same frame. So the frame and its policy are tested without what stands before them.
/// `less`: leaves layers out, to see that the attack itself works.
Object.assign(window, {
  rawVisual: (body: string, less?: 'policy' | 'all') => {
    document.querySelector('#raw')?.remove()
    const f = document.createElement('iframe'), doc = page({ body, css: '', title: '', svg: false, moves: true, own: false }, { dark: false, still: false, px: 13, colour: () => '' })
    f.id = 'raw'; if (less !== 'all') { f.setAttribute('sandbox', FRAME.sandbox); f.referrerPolicy = FRAME.referrerPolicy }
    f.style.cssText = 'position:fixed;z-index:999;left:0;top:0;width:500px;height:300px;border:0;background:#fff'
    f.srcdoc = less ? doc.replace(/<meta http-equiv="Content-Security-Policy"[^>]*>/, '') : doc
    document.body.append(f)
  },
})
