/* "Try it on your microphone": Tonelynx's microphone processing, live, in the
   browser. The voice goes from the microphone through voice.rs (compiled to
   WebAssembly, assets/voice-worklet.js) to the headphones, and nowhere else.
   Needs assets/site.js (window.Tonelynx) for analytics only. */
(function () {
  "use strict";
  var root = document.querySelector("[data-voice-lab]");
  if (!root) return;
  var $ = function (sel) { return root.querySelector(sel); };
  var track = function (name, params) { if (window.Tonelynx) window.Tonelynx.track(name, params); };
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

  // Each start gets a number; stop() moves it on, so a start that finishes
  // late (permission, download) knows it was cancelled and lets go of what
  // it holds. Only a start that completes takes over ctx/node/stream.
  var run = 0, starting = false, pending = null, CANCELLED = {};

  function release(own) {
    if (own.stream) own.stream.getTracks().forEach(function (t) { t.stop(); });
    if (own.ctx && own.ctx.state !== "closed") own.ctx.close();
    own.stream = own.ctx = null;
  }

  function stop() {
    run++;
    starting = false;
    // A start still waiting (download, worklet) lets go of its microphone now.
    if (pending) { release(pending); pending = null; }
    if (node) node.port.onmessage = null;
    release({ stream: stream, ctx: ctx });
    ctx = node = stream = sourceNode = null;
    startBtn.textContent = "Start my microphone";
    startBtn.setAttribute("aria-pressed", "false");
    meter(inFill, -90); meter(outFill, -90);
    voiceDot.classList.remove("voice__voice--on");
  }

  function problem(err) {
    var name = err && err.name;
    if (name === "NotAllowedError" || name === "SecurityError") return "Microphone access was refused. Allow it in the address bar and try again.";
    if (name === "NotFoundError") return "No microphone found. Plug one in and try again.";
    if (name === "NotReadableError") return "The microphone couldn’t be opened. Another app may be using it.";
    if (err && err.message === "rate") return "This browser won’t run audio at 48 kHz, which the demo needs.";
    return "The demo couldn’t start: " + (name || err);
  }

  function start() {
    if (!supported) {
      say("This browser can’t run the demo. Try a current Chrome, Edge or Firefox.", "error");
      return;
    }
    var me = ++run, own = { stream: null, ctx: null };
    pending = own;
    var current = function () { return me === run; };
    starting = true;
    startBtn.textContent = "Cancel";
    startBtn.setAttribute("aria-pressed", "true");
    say("Asking for your microphone…");
    if (!wasm) {
      wasm = fetch("/assets/engine.wasm").then(function (r) { if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); });
      wasm.catch(function () { wasm = null; }); // a failed download is tried again next time
    }
    // The browser's own clean-up would hide the difference: turn it off.
    var mic = navigator.mediaDevices.getUserMedia({
      audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false, channelCount: 1 }
    }).then(function (s) {
      // Owned from the moment it is granted, even if the start already
      // failed or was cancelled: then it is let go of at once.
      own.stream = s;
      if (!current()) release(own);
      return s;
    });
    Promise.all([mic, wasm]).then(function (r) {
      if (!current()) throw CANCELLED;
      var AC = window.AudioContext || window.webkitAudioContext;
      try { own.ctx = new AC({ sampleRate: 48000, latencyHint: "interactive" }); } catch (e) { own.ctx = new AC(); }
      if (own.ctx.sampleRate !== 48000) throw new Error("rate");
      return own.ctx.audioWorklet.addModule("/assets/voice-worklet.js").then(function () {
        if (!current()) throw CANCELLED;
        var n = new AudioWorkletNode(own.ctx, "tonelynx-voice", {
          numberOfInputs: 1, numberOfOutputs: 1, outputChannelCount: [2],
          channelCount: 1, channelCountMode: "explicit",
          processorOptions: { bytes: r[1].slice(0), mode: state.mode, autoGain: state.autoGain }
        });
        n.port.onmessage = function (e) {
          var m = e.data;
          if (m.type === "levels") {
            meter(inFill, m.input); meter(outFill, m.output);
            voiceDot.classList.toggle("voice__voice--on", m.voice > 0.5);
          } else if (m.type === "error") {
            if (!current()) return; // from a run already stopped
            stop();
            say("The demo couldn’t start in this browser.", "error");
          }
        };
        var src = own.ctx.createMediaStreamSource(own.stream);
        src.connect(n);
        n.connect(own.ctx.destination);
        if (own.ctx.state === "suspended") own.ctx.resume();
        stream = own.stream; ctx = own.ctx; node = n; sourceNode = src;
        pending = null;
        starting = false;
        // Unplugged, or access taken back in the address bar; perhaps already,
        // while the demo was loading.
        var lost = function () {
          if (!current()) return;
          stop();
          say("The microphone was disconnected. Start again when it’s back.", "error");
        };
        var tracks = stream.getAudioTracks();
        tracks.forEach(function (t) { t.onended = lost; });
        if (tracks.some(function (t) { return t.readyState === "ended"; })) { lost(); return; }
        startBtn.textContent = "Stop";
        say("Listening. Talk, then switch modes.", "ok");
        track("voice_demo_start");
      });
    }).catch(function (err) {
      release(own);
      if (err === CANCELLED || !current()) return; // stop() already reset the page
      stop();
      say(problem(err), "error");
    });
  }

  // A click while starting cancels that start; it never starts a second one.
  startBtn.addEventListener("click", function () {
    if (ctx || starting) { stop(); say("Stopped."); } else start();
  });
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
