/* "Try it on your microphone": FXSound's microphone processing, live, in the
   browser. The voice goes from the microphone through voice.rs (compiled to
   WebAssembly, assets/voice-worklet.js) to the headphones, and nowhere else.
   Needs assets/site.js (window.FXSound) for analytics only. */
(function () {
  "use strict";
  var root = document.querySelector("[data-voice-lab]");
  if (!root) return;
  var $ = function (sel) { return root.querySelector(sel); };
  var track = function (name, params) { if (window.FXSound) window.FXSound.track(name, params); };
  var MODES = ["off", "light", "standard", "isolation"];
  var DESCRIPTIONS = {
    off: "Your voice as the microphone records it, minus low rumble.",
    light: "Softens steady noise like fans and hum. The room still sounds natural.",
    standard: "Removes the background noise around your voice.",
    isolation: "Only your voice: silence between words, no keyboard or room noise."
  };
  var state = { mode: 2, autoGain: false };
  var ctx = null, node = null, stream = null, sourceNode = null;
  var startBtn = $("[data-act=start]"), status = $(".voice__status"), desc = $(".voice__desc");
  var inFill = $("[data-meter=in]"), outFill = $("[data-meter=out]"), voiceDot = $(".voice__voice");
  var agcBox = $("[data-act=agc]");

  var supported = !!(window.AudioWorkletNode && window.WebAssembly && navigator.mediaDevices && navigator.mediaDevices.getUserMedia);
  var wasm = null;

  function say(text, kind) {
    status.textContent = text;
    status.className = "voice__status label" + (kind ? " lab__status--" + kind : "");
  }

  function showMode() {
    root.querySelectorAll("[data-mode]").forEach(function (b) {
      b.setAttribute("aria-checked", String(+b.dataset.mode === state.mode));
    });
    desc.textContent = DESCRIPTIONS[MODES[state.mode]];
  }

  function send() {
    if (node) node.port.postMessage({ mode: state.mode, autoGain: state.autoGain });
  }

  function meter(fill, db) {
    fill.style.width = Math.max(0, Math.min(100, (db + 60) / 60 * 100)) + "%";
  }

  function stop() {
    if (stream) stream.getTracks().forEach(function (t) { t.stop(); });
    if (ctx) ctx.close();
    ctx = node = stream = sourceNode = null;
    startBtn.textContent = "Start my microphone";
    startBtn.setAttribute("aria-pressed", "false");
    meter(inFill, -90); meter(outFill, -90);
    voiceDot.classList.remove("voice__voice--on");
  }

  function start() {
    if (!supported) {
      say("This browser can’t run the demo. Try a current Chrome, Edge or Firefox.", "error");
      return;
    }
    say("Asking for your microphone…");
    wasm = wasm || fetch("/assets/engine.wasm").then(function (r) { if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); });
    // The browser's own clean-up would hide the difference: turn it off.
    var mic = navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1 }
    });
    Promise.all([mic, wasm]).then(function (r) {
      stream = r[0];
      var AC = window.AudioContext || window.webkitAudioContext;
      try { ctx = new AC({ sampleRate: 48000, latencyHint: "interactive" }); } catch (e) { ctx = new AC(); }
      if (ctx.sampleRate !== 48000) throw new Error("rate");
      return ctx.audioWorklet.addModule("/assets/voice-worklet.js").then(function () {
        node = new AudioWorkletNode(ctx, "fxsound-voice", {
          numberOfInputs: 1, numberOfOutputs: 1, outputChannelCount: [2],
          channelCount: 1, channelCountMode: "explicit",
          processorOptions: { bytes: r[1].slice(0), mode: state.mode, autoGain: state.autoGain }
        });
        node.port.onmessage = function (e) {
          var m = e.data;
          if (m.type === "levels") {
            meter(inFill, m.input); meter(outFill, m.output);
            voiceDot.classList.toggle("voice__voice--on", m.voice > 0.5);
          } else if (m.type === "error") {
            say("The demo couldn’t start in this browser.", "error");
          }
        };
        sourceNode = ctx.createMediaStreamSource(stream);
        sourceNode.connect(node);
        node.connect(ctx.destination);
        if (ctx.state === "suspended") ctx.resume();
        startBtn.textContent = "Stop";
        startBtn.setAttribute("aria-pressed", "true");
        say("Listening. Talk, then switch modes.", "ok");
        track("voice_demo_start");
      });
    }).catch(function (err) {
      stop();
      var denied = err && (err.name === "NotAllowedError" || err.name === "SecurityError");
      say(denied ? "Microphone access was refused. Allow it in the address bar and try again."
        : (err && err.message === "rate" ? "This browser won’t run audio at 48 kHz, which the demo needs." : "The demo couldn’t start: " + (err && err.name || err)), "error");
    });
  }

  startBtn.addEventListener("click", function () { if (ctx) stop(); else start(); });
  root.querySelectorAll("[data-mode]").forEach(function (b) {
    b.addEventListener("click", function () {
      state.mode = +b.dataset.mode;
      showMode();
      send();
      track("voice_demo_mode", { mode: MODES[state.mode] });
    });
  });
  agcBox.addEventListener("change", function () { state.autoGain = agcBox.checked; send(); });
  showMode();
  if (!supported) say("This browser can’t run the demo. Try a current Chrome, Edge or Firefox.", "error");
})();
