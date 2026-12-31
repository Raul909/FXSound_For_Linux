/* Tonelynx's microphone processor in the browser's audio thread.
   engine.wasm includes src-tauri/src/voice.rs, the same noise suppression the
   app applies to the Tonelynx Microphone (RNNoise, the voice gate, auto
   volume). Messages in: {mode: 0-3, autoGain}. Messages out, about 15 a
   second: {input, output, voice} meter readings. */
class TonelynxVoice extends AudioWorkletProcessor {
  constructor(options) {
    super();
    this.ready = false;
    this.pending = null;
    this.port.onmessage = (e) => this.set(e.data);
    try {
      const x = new WebAssembly.Instance(new WebAssembly.Module(options.processorOptions.bytes), {}).exports;
      this.x = x;
      const o = options.processorOptions;
      this.voice = x.vx_new(o.mode, o.autoGain ? 1 : 0);
      this.frames = 2048;
      this.inPtr = x.fx_alloc(this.frames);
      this.outPtr = x.fx_alloc(this.frames);
      this.views();
      this.ready = true;
      this.quanta = 0;
      if (this.pending) this.set(this.pending);
      this.port.postMessage({ type: "ready" });
    } catch (err) {
      this.port.postMessage({ type: "error", message: String(err) });
    }
  }

  views() {
    const buf = this.x.memory.buffer;
    this.inBuf = new Float32Array(buf, this.inPtr, this.frames);
    this.outBuf = new Float32Array(buf, this.outPtr, this.frames);
  }

  set(m) {
    if (!this.ready) {
      this.pending = m;
      return;
    }
    this.x.vx_set(this.voice, m.mode, m.autoGain ? 1 : 0);
  }

  process(inputs, outputs) {
    const out = outputs[0];
    const input = inputs[0];
    if (!out || !out.length) return true;
    const n = out[0].length;
    if (!this.ready || !input || !input.length || n > this.frames) {
      for (const ch of out) ch.fill(0);
      return true;
    }
    if (this.inBuf.buffer !== this.x.memory.buffer) this.views();
    this.inBuf.set(input[0].subarray(0, n));
    this.x.vx_process(this.voice, this.inPtr, this.outPtr, n);
    if (this.outBuf.buffer !== this.x.memory.buffer) this.views();
    for (const ch of out) ch.set(this.outBuf.subarray(0, n));
    // Meters, without flooding the page with messages.
    if (++this.quanta % 24 === 0) {
      const x = this.x, v = this.voice;
      this.port.postMessage({ type: "levels", input: x.vx_level(v, 0), output: x.vx_level(v, 1), voice: x.vx_level(v, 2) });
    }
    return true;
  }
}

registerProcessor("tonelynx-voice", TonelynxVoice);
