// The game's sound on the page: an AudioWorklet that plays what the
// worker renders (worker.js). The circuit runs in the worker at 44.1 kHz,
// a piece at a time, and sends the pieces here through a MessagePort as
// interleaved stereo; this plays them in order and tells the worker how
// many frames it has played, so the worker keeps a little ahead.
//
// A context that does not run at 44.1 kHz gets the pieces resampled here,
// linearly. When the worker falls behind, the sound is silent until the
// next piece comes.

const RATE = 44100;
// how often the worklet tells what it has played, in its own frames
const TELL = 1024;

class RlmlSound extends AudioWorkletProcessor {
  constructor() {
    super();
    this.port2 = null;
    // the pieces waiting, and where the first is being read
    this.queue = [];
    this.at = 0;
    // 44.1 kHz frames per output frame, and the fraction between two
    this.step = RATE / sampleRate;
    this.frac = 0;
    // the last two frames read, for the resampling
    this.l = 0;
    this.r = 0;
    this.pl = 0;
    this.pr = 0;
    this.played = 0;
    this.untold = 0;
    this.port.onmessage = (e) => {
      if (e.data.port) {
        this.port2 = e.data.port;
        this.port2.onmessage = (m) => this.queue.push(new Float32Array(m.data));
      } else if (e.data.flush) {
        this.queue = [];
        this.at = 0;
      }
    };
  }

  // the next 44.1 kHz frame into this.l and this.r; false when nothing
  // waits
  next() {
    while (this.queue.length && this.at >= this.queue[0].length) {
      this.queue.shift();
      this.at = 0;
    }
    if (!this.queue.length) return false;
    const q = this.queue[0];
    this.l = q[this.at];
    this.r = q[this.at + 1];
    this.at += 2;
    this.played += 1;
    return true;
  }

  process(_inputs, outputs) {
    const out = outputs[0];
    const left = out[0];
    const right = out[1] || out[0];
    for (let i = 0; i < left.length; i++) {
      if (this.step === 1) {
        const ok = this.next();
        left[i] = ok ? this.l : 0;
        right[i] = ok ? this.r : 0;
        continue;
      }
      // between the frame before (pl, pr) and the last one read (l, r)
      this.frac += this.step;
      let ok = true;
      while (this.frac >= 1) {
        this.frac -= 1;
        this.pl = this.l;
        this.pr = this.r;
        if (!this.next()) {
          ok = false;
          this.frac = 0;
          break;
        }
      }
      const t = this.frac;
      left[i] = ok ? this.pl + (this.l - this.pl) * t : 0;
      right[i] = ok ? this.pr + (this.r - this.pr) * t : 0;
    }
    this.untold += left.length;
    if (this.untold >= TELL && this.port2) {
      this.untold = 0;
      this.port2.postMessage({ played: this.played });
    }
    return true;
  }
}

registerProcessor('rlml-sound', RlmlSound);
