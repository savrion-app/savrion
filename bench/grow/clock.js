// Put in the page of the demo before anything else, only for the comparison: the clock stands still, so two pictures can be the same.
{ const at = new Date(2026, 11, 24, 10, 0).getTime(), Was = Date; window.stoppedClock = true; window.Date = class extends Was { constructor(...a) { if (a.length) super(...a); else super(at) } static now() { return at } } }
