// Runs next to the page, in the part of the browser that handles sound (dictation.ts). It turns what the microphone hears into
// whole numbers of two bytes, 50 ms at a time, and says how loud each part was. It keeps nothing.
const SIZE = 800
registerProcessor('listen', class extends AudioWorkletProcessor {
  part = new Int16Array(SIZE)
  n = 0
  sum = 0
  process([input]) {
    for (const x of input[0] ?? []) {
      const v = Math.max(-1, Math.min(1, x))
      this.sum += v * v
      this.part[this.n++] = Math.round(v * 32767)
      if (this.n < SIZE) continue
      this.port.postMessage({ part: this.part, loud: Math.sqrt(this.sum / SIZE) }, [this.part.buffer])
      this.part = new Int16Array(SIZE); this.n = 0; this.sum = 0
    }
    return true
  }
})
