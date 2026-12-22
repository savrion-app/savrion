// Runs next to the page, in the part of the browser that handles sound (dictation.ts). It turns what the microphone hears into
// whole numbers of two bytes, 50 ms at a time, and says how loud each part was. It keeps nothing. Told that it's the end, it gives
// the part it was at, however short, and says that it's the last.
const SIZE = 800
registerProcessor('listen', class extends AudioWorkletProcessor {
  part = new Int16Array(SIZE)
  n = 0
  sum = 0
  on = true
  constructor() { super(); this.port.onmessage = () => { if (this.on) { this.on = false; this.give(true) } } }
  give(last) {
    const part = this.n < SIZE ? this.part.slice(0, this.n) : this.part
    this.port.postMessage({ part, loud: Math.sqrt(this.sum / (this.n || 1)), last }, [part.buffer])
    this.part = new Int16Array(SIZE); this.n = 0; this.sum = 0
  }
  process([input]) {
    if (!this.on) return false
    for (const x of input[0] ?? []) {
      const v = Math.max(-1, Math.min(1, x))
      this.sum += v * v
      this.part[this.n++] = Math.round(v * 32767)
      if (this.n === SIZE) this.give(false)
    }
    return true
  }
})
