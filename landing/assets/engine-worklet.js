/* Tonelynx's audio engine in the browser's audio thread.
   engine.wasm is src-tauri/src/audio.rs compiled for WebAssembly
   (scripts/build-web-engine.sh), so the EQ Lab hears exactly what the app
   does: the ten EQ bands, every effect, the limiter and the crossfaded
   bypass. The page sends the whole state in one message, applied at once:
   {eq: [ten gains], fx: [fidelity, ambiance, dynamic, surround, bass], on}. */
class TonelynxEngine extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.ready = false;
    this.queue = [];
    this.port.onmessage = (e) => this.message(e.data);
    try {
      const bytes = options.processorOptions.bytes;
      const x = new WebAssembly.Instance(new WebAssembly.Module(bytes), {}).exports;
      this.x = x;
      this.engine = x.fx_new();
      this.frames = 2048; // the most a render quantum will ever ask for here
      this.inPtr = x.fx_alloc(this.frames * 2);
      this.outPtr = x.fx_alloc(this.frames * 2);
      this.views();
      this.ready = true;
      this.queue.forEach((m) => this.message(m));
      this.queue = null;
      this.port.postMessage({ type: "ready" });
    } catch (err) {
      this.port.postMessage({ type: "error", message: String(err) });
    }
  }

  // Views into the module's memory, rebuilt if the memory ever grows.
  views() {
    const buf = this.x.memory.buffer;
    this.inBuf = new Float32Array(buf, this.inPtr, this.frames * 2);
    this.outBuf = new Float32Array(buf, this.outPtr, this.frames * 2);
  }

  message(m) {
    if (!this.ready) {
      this.queue = [m]; // only the latest state matters
      return;
    }
    const x = this.x, e = this.engine;
    try {
      m.eq.forEach((g, i) => x.fx_set_eq(e, i, g));
      m.fx.forEach((v, i) => x.fx_set_effect(e, i, v));
      x.fx_set_power(e, m.on ? 1 : 0);
    } catch (err) {
      this.port.postMessage({ type: "error", message: String(err && err.stack || err) });
    }
  }

  process(inputs, outputs) {
    const out = outputs[0];
    const input = inputs[0];
    if (!out || !out.length) return true;
    const n = out[0].length;
    if (!input || !input.length) {
      for (const ch of out) ch.fill(0);
      return true;
    }
    if (!this.ready || n > this.frames) {
      for (let c = 0; c < out.length; c++) out[c].set(input[Math.min(c, input.length - 1)]);
      return true;
    }
    if (this.inBuf.buffer !== this.x.memory.buffer) this.views();
    const L = input[0], R = input[1] || input[0], a = this.inBuf;
    for (let i = 0; i < n; i++) {
      a[2 * i] = L[i];
      a[2 * i + 1] = R[i];
    }
    this.x.fx_process(this.engine, this.inPtr, this.outPtr, n);
    if (this.outBuf.buffer !== this.x.memory.buffer) this.views();
    const b = this.outBuf, oL = out[0], oR = out[1];
    for (let i = 0; i < n; i++) {
      oL[i] = b[2 * i];
      if (oR) oR[i] = b[2 * i + 1];
    }
    return true;
  }
}

registerProcessor("tonelynx-engine", TonelynxEngine);
