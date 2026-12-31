/* Tonelynx EQ Lab: design a preset, hear it, share it.
   Runs entirely in the browser. Audio files you open are played from your
   own computer and never uploaded. Needs assets/site.js (window.Tonelynx). */
(function () {
  "use strict";
  var FX = window.Tonelynx;
  var root = document.querySelector("[data-lab]");
  if (!root || !FX) return;

  var BANDS = FX.BANDS, LABELS = FX.BAND_LABELS;
  var FX_KEYS = ["fidelity", "ambiance", "dynamic", "surround", "bass"];
  var FX_NAMES = { fidelity: "Fidelity", ambiance: "Ambiance", dynamic: "Dynamic Boost", surround: "3D Surround", bass: "HyperBass" };
  var REPO = "https://github.com/Raul909/Tonelynx";
  var BUILT_IN = Object.keys(FX.PRESETS).concat(["Custom"]);
  var $ = function (sel) { return root.querySelector(sel); };
  // Values keep a tenth of a dB, as the app's share links do; dragging and
  // the arrow keys still move in whole dB.
  var tenth = function (v) { return Math.round(v * 10) / 10; };
  var clampEq = function (v) { v = tenth(Number(v)); return isFinite(v) ? Math.max(-12, Math.min(12, v)) : 0; };
  var clampFx = function (v) { v = tenth(Number(v)); return isFinite(v) ? Math.max(0, Math.min(100, v)) : 0; };
  // 64 characters, counted as the app counts them, never splitting one.
  var cleanName = function (s) { return Array.from(String(s || "").replace(/[\u0000-\u001f\u007f]/g, "")).slice(0, 64).join(""); };
  var fmt = function (g) { return (g > 0 ? "+" : "") + g; };

  var state = { name: "", eq: FX.PRESETS.Music.eq.slice(), fx: fxFromArray(FX.PRESET_FX.Music), basedOn: "Music" };

  function fxFromArray(a) { var o = {}; FX_KEYS.forEach(function (k, i) { o[k] = clampFx(a[i]); }); return o; }

  /* ── Starting points ──────────────────────────────────────────────── */
  var STARTERS = [
    { name: "Laptop speakers", note: "Drops the deep bass small speakers can’t play, so the rest stays clean, and lifts presence.", eq: [-6, -4, -1, 1, 0, 1, 3, 3, 2, 1], fx: [50, 20, 55, 35, 0] },
    { name: "Voice calls", note: "Close, clear voices; rumble and hiss turned down.", eq: [-8, -6, -3, 0, 2, 3, 3, 1, -1, -3], fx: [40, 0, 60, 0, 0] },
    { name: "Quiet listening", note: "Keeps bass and treble audible when the volume is low.", eq: [6, 5, 3, 1, 0, 0, 1, 2, 3, 3], fx: [50, 20, 50, 20, 30] },
    { name: "Warm and smooth", note: "Fuller low mids and a softer top end for long sessions.", eq: [2, 3, 3, 2, 1, 0, -1, -2, -2, -3], fx: [20, 35, 30, 20, 35] }
  ];

  // Rules of thumb for the suggestion: a base from what you play, a
  // correction for what you listen on, and a lean towards what you like.
  var SUGGEST = {
    content: {
      music: { label: "music", base: "Music" }, movies: { label: "films and TV", base: "Movies" },
      games: { label: "games", base: "Gaming" }, voice: { label: "podcasts and calls", base: "Podcast" }
    },
    device: {
      laptop: { label: "laptop speakers", eq: [-6, -4, -2, 0, 0, 1, 2, 2, 1, 0], bass: -40, why: "Laptop speakers can’t move air below about 100 Hz; boosting there only adds distortion, so the lowest bands come down and the presence range goes up." },
      headphones: { label: "headphones", eq: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], bass: 0, why: "Over-ear headphones reproduce the full range, so the base curve stays as it is." },
      earbuds: { label: "earbuds", eq: [2, 2, 1, 0, 0, 0, 1, 0, -1, -2], bass: 0, why: "Earbuds lose bass when the seal isn’t perfect and can be sharp up top, so the lows come up a little and the highest bands down." },
      desktop: { label: "desktop speakers", eq: [0, 1, 1, 0, 0, 0, 0, 0, 0, 0], bass: 0, why: "Desktop speakers sit close to you; a touch of low-end body is all they need." },
      tv: { label: "a TV or soundbar", eq: [-2, -1, 0, 0, 1, 2, 2, 1, 0, 0], bass: -10, why: "TV speakers blur dialogue, so the 500 Hz to 2 kHz range that carries speech comes up." }
    },
    taste: {
      balanced: { label: "balanced", eq: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], fx: {}, why: null },
      bass: { label: "more bass", eq: [3, 3, 2, 0, 0, 0, 0, 0, 0, 0], fx: { bass: 20 }, why: "More bass: the 32 to 125 Hz bands and HyperBass go up." },
      voices: { label: "clearer voices", eq: [0, 0, -1, -1, 1, 2, 2, 1, 0, 0], fx: { fidelity: 10, surround: -10 }, why: "Clearer voices: a little less 125 to 250 Hz mud, more 500 Hz to 2 kHz, and narrower surround so voices stay centred." },
      sparkle: { label: "more sparkle", eq: [0, 0, 0, 0, 0, 0, 1, 2, 3, 3], fx: { fidelity: 15 }, why: "More sparkle: the 4 to 16 kHz bands and Fidelity go up." },
      warm: { label: "warmer", eq: [1, 2, 2, 1, 0, 0, -1, -1, -2, -2], fx: { fidelity: -15, ambiance: 10 }, why: "Warmer: more low mids, less treble and less Fidelity." }
    }
  };

  /* ── Editor graph ─────────────────────────────────────────────────── */
  var svg = $(".lab__graph svg"), canvas = $(".lab__graph canvas");
  var NS = "http://www.w3.org/2000/svg";
  // Drawn in CSS pixels, at the size the page gives it, so the labels stay
  // readable and the handles big enough for a finger on a phone (a fixed
  // 1000-wide drawing shrank both to a third there). place() sets the sizes.
  var W = 0, H = 0, L = 40, R = 14, T = 18, B = 34, LO = -12, HI = 18, F0 = 20, F1 = 20000;
  var CAP = 10, GRIP = 60; // heights of a handle, and of the area that grabs it by touch
  var x = function (f) { return L + (Math.log(f / F0) / Math.log(F1 / F0)) * (W - L - R); };
  var y = function (db) { return T + (1 - (db - LO) / (HI - LO)) * (H - T - B); };
  var dbAt = function (py) { return LO + (1 - (py - T) / (H - T - B)) * (HI - LO); };
  var el = function (name, attrs, parent) {
    var n = document.createElementNS(NS, name);
    set(n, attrs);
    (parent || svg).appendChild(n);
    return n;
  };
  var set = function (n, attrs) { for (var k in attrs) n.setAttribute(k, attrs[k]); };
  var dbLines = [-12, -6, 0, 6, 12, 18].map(function (d) {
    var line = el("line", { class: d === 0 ? "zero-line" : "grid-line" }), label = null;
    if (d > LO && d < HI) { label = el("text", { "text-anchor": "end", class: "axis" }); label.textContent = fmt(d); }
    return { d: d, line: line, label: label };
  });
  var bandLines = BANDS.map(function (f, i) {
    var line = el("line", { class: "grid-line" }), label = el("text", { "text-anchor": "middle", class: "axis" });
    label.textContent = LABELS[i];
    return { f: f, line: line, label: label };
  });
  var dbUnit = el("text", { "text-anchor": "end", class: "axis" }), hzUnit = el("text", { "text-anchor": "end", class: "axis" });
  dbUnit.textContent = "dB"; hzUnit.textContent = "Hz";
  var area = el("path", { class: "area" }), curve = el("path", { class: "curve" });

  // With a mouse, a whole column takes the pointer, so a handle is easy to
  // grab. A finger has to start on the handle (its grip reaches well past
  // it): swiping over the graph to scroll the page used to send whichever
  // band it crossed to +12 dB.
  var cols = BANDS.map(function (f, i) {
    var col = el("rect", { class: "lab__col" });
    col.addEventListener("pointerdown", function (e) { if (e.pointerType !== "touch") startDrag(e, i); });
    return col;
  });
  var grips = BANDS.map(function () { return el("rect", { class: "lab__grip", height: GRIP }); });
  var handles = BANDS.map(function (f, i) {
    var cap = el("rect", { height: CAP, rx: 2, class: "lab__cap", tabindex: 0, role: "slider",
      "aria-label": LABELS[i] + "Hz band", "aria-valuemin": -12, "aria-valuemax": 12 });
    [grips[i], cap].forEach(function (n) {
      n.addEventListener("pointerdown", function (e) { startDrag(e, i); });
      // Not every browser honours touch-action inside an SVG.
      n.addEventListener("touchstart", function (e) { e.preventDefault(); }, { passive: false });
    });
    cap.addEventListener("keydown", function (e) {
      var step = { ArrowUp: 1, ArrowRight: 1, ArrowDown: -1, ArrowLeft: -1, PageUp: 3, PageDown: -3 }[e.key];
      // As the app's faders and the ARIA slider pattern: Home is the minimum.
      if (e.key === "Home") step = -12 - state.eq[i];
      if (e.key === "End") step = 12 - state.eq[i];
      if (e.key === "0") step = -state.eq[i];
      if (step === undefined) return;
      e.preventDefault();
      setBand(i, Math.round(state.eq[i]) + step);
    });
    return cap;
  });

  function place() {
    var width = Math.round($(".lab__graph").clientWidth);
    if (!width || width === W) return false;
    W = width;
    H = Math.round(Math.max(250, Math.min(380, W * 0.38)));
    svg.setAttribute("viewBox", "0 0 " + W + " " + H);
    dbLines.forEach(function (g) {
      set(g.line, { x1: L, x2: W - R, y1: y(g.d), y2: y(g.d) });
      if (g.label) set(g.label, { x: L - 8, y: y(g.d) + 4 });
    });
    bandLines.forEach(function (g) {
      set(g.line, { x1: x(g.f), x2: x(g.f), y1: T, y2: H - B });
      set(g.label, { x: x(g.f), y: H - 12 });
    });
    set(dbUnit, { x: L - 8, y: T }); set(hzUnit, { x: L - 8, y: H - 12 });
    BANDS.forEach(function (f, i) {
      var left = i === 0 ? L : (x(BANDS[i - 1]) + x(f)) / 2;
      var right = i === 9 ? W - R : (x(f) + x(BANDS[i + 1])) / 2;
      var cap = Math.min(26, (right - left) * 0.8);
      set(cols[i], { x: left, y: T, width: right - left, height: H - T - B });
      set(grips[i], { x: left, width: right - left });
      set(handles[i], { x: x(f) - cap / 2, width: cap });
    });
    return true;
  }

  // One drag at a time, owned by the pointer that started it: a second
  // finger on another band neither takes it over nor ends it.
  var dragging = -1, dragPointer = null;
  function startDrag(e, i) {
    if (dragPointer !== null) return;
    dragging = i;
    dragPointer = e.pointerId;
    svg.setPointerCapture && svg.setPointerCapture(e.pointerId);
    handles[i].focus({ preventScroll: true });
    moveDrag(e);
  }
  function endDrag(e) {
    if (e.pointerId !== dragPointer) return;
    dragging = -1;
    dragPointer = null;
  }
  function moveDrag(e) {
    if (dragging < 0 || e.pointerId !== dragPointer) return;
    var pt = svg.createSVGPoint();
    pt.x = e.clientX; pt.y = e.clientY;
    var p = pt.matrixTransform(svg.getScreenCTM().inverse());
    setBand(dragging, Math.round(dbAt(p.y)));
  }
  svg.addEventListener("pointermove", moveDrag);
  ["pointerup", "pointercancel", "lostpointercapture"].forEach(function (t) { svg.addEventListener(t, endDrag); });

  var resized = function () { if (place()) draw(); };
  // In the next frame: drawing changes the height of what is being observed.
  if (window.ResizeObserver) new ResizeObserver(function () { requestAnimationFrame(resized); }).observe($(".lab__graph"));
  else window.addEventListener("resize", resized);

  var bandsRow = $(".eq__bands");
  function draw() {
    if (!W && !place()) return; // not laid out yet; the observer calls back
    var d = "", pts = 140;
    for (var i = 0; i <= pts; i++) {
      var f = F0 * Math.pow(F1 / F0, i / pts);
      var v = Math.max(LO, Math.min(HI, FX.response(state.eq, state.fx.bass, f)));
      d += (i ? "L" : "M") + x(f).toFixed(1) + " " + y(v).toFixed(1);
    }
    curve.setAttribute("d", d);
    area.setAttribute("d", d + "L" + x(F1) + " " + y(0) + "L" + x(F0) + " " + y(0) + "Z");
    handles.forEach(function (h, i) {
      h.setAttribute("y", y(state.eq[i]) - CAP / 2);
      grips[i].setAttribute("y", y(state.eq[i]) - GRIP / 2);
      h.setAttribute("aria-valuenow", state.eq[i]);
      h.setAttribute("aria-valuetext", fmt(state.eq[i]) + " dB");
    });
    bandsRow.innerHTML = state.eq.map(function (g, i) { return "<div><b>" + fmt(g) + "</b>" + LABELS[i] + "</div>"; }).join("");
  }

  /* ── Effects sliders ──────────────────────────────────────────────── */
  var fxBox = $(".lab__fx");
  fxBox.innerHTML = FX_KEYS.map(function (k) {
    return '<label class="lab__slider"><span>' + FX_NAMES[k] + '</span><input type="range" min="0" max="100" step="1" data-fx="' + k +
      '"><output></output></label>';
  }).join("");
  fxBox.querySelectorAll("input").forEach(function (input) {
    input.addEventListener("input", function () {
      state.fx[input.dataset.fx] = clampFx(input.value);
      changed();
    });
  });
  function showFx() {
    fxBox.querySelectorAll("input").forEach(function (input) {
      input.value = state.fx[input.dataset.fx];
      input.nextElementSibling.textContent = state.fx[input.dataset.fx];
    });
  }

  /* ── State changes ────────────────────────────────────────────────── */
  var nameInput = $(".lab__name");
  nameInput.addEventListener("input", function () { state.name = cleanName(nameInput.value); saveHash(); });

  function setBand(i, v) {
    var g = clampEq(v);
    if (g === state.eq[i]) return;
    state.eq[i] = g;
    changed();
  }
  var hashTimer = 0;
  var touched = false, started = false;
  function changed() {
    draw();
    showFx();
    applyAudio();
    if (started) saveHash(); // opening the page alone doesn't change its address
    if (touched && !playing) playBtn.classList.add("btn--nudge");
  }
  root.addEventListener("pointerdown", function () { touched = true; }, true);
  root.addEventListener("keydown", function () { touched = true; }, true);
  function load(p, opts) {
    state.eq = p.eq.map(clampEq);
    state.fx = Array.isArray(p.fx) ? fxFromArray(p.fx) : fxFromArray(FX_KEYS.map(function (k) { return (p.fx || {})[k]; }));
    state.name = cleanName(p.name || "");
    state.basedOn = (opts && opts.basedOn) || "";
    $("[data-why-box]").hidden = true;
    nameInput.value = state.name;
    nameInput.placeholder = state.basedOn ? "Based on " + state.basedOn + ": name it" : "Name your preset";
    changed();
    if (opts && opts.scroll) root.scrollIntoView({ behavior: "smooth", block: "start" });
  }
  function displayName() { return state.name.trim() || (state.basedOn ? "Based on " + state.basedOn : "My preset"); }

  /* ── Share links: #n=name&eq=…&fx=… (same as the app's "Copy share link") ── */
  function hashParams() {
    var q = new URLSearchParams();
    if (state.name.trim()) q.set("n", state.name.trim());
    q.set("eq", state.eq.join(","));
    q.set("fx", FX_KEYS.map(function (k) { return state.fx[k]; }).join(","));
    // Commas read better than %2C and parse the same.
    return q.toString().replace(/%2C/g, ",");
  }
  function saveHash() {
    clearTimeout(hashTimer);
    hashTimer = setTimeout(function () { history.replaceState(null, "", "#" + hashParams()); }, 250);
  }
  function readHash() {
    var q = new URLSearchParams(location.hash.replace(/^#/, ""));
    var eq = (q.get("eq") || "").split(",").map(Number);
    if (eq.length !== 10 || eq.some(function (v) { return !isFinite(v); })) return null;
    var fx = (q.get("fx") || "").split(",").map(Number);
    if (fx.length !== 5 || fx.some(function (v) { return !isFinite(v); })) fx = [0, 0, 0, 0, 0];
    return { name: q.get("n") || "", eq: eq, fx: fx };
  }

  /* ── Files ────────────────────────────────────────────────────────── */
  function presetFile() {
    return JSON.stringify({
      format: "tonelynx-preset", version: 1, name: displayName(), eq: state.eq,
      effects: FX_KEYS.reduce(function (o, k) { o[k] = state.fx[k]; return o; }, {})
    }, null, 2) + "\n";
  }
  function fileName(name) {
    var base = name.trim().replace(/[^\p{L}\p{N} _()-]/gu, "-").trim();
    return (base || "preset") + ".tonelynx-preset.json";
  }
  // The same checks as the app: a known format, a version this page
  // understands (1), and exactly ten numeric gains. Files from before the app
  // was renamed (up to 1.7.1) say "fxsound-linux".
  var tenGains = function (eq) {
    return Array.isArray(eq) && eq.length === 10 && eq.every(function (g) { return typeof g === "number" && isFinite(g); });
  };
  function readPresetText(text) {
    var d = JSON.parse(text);
    if (!d || typeof d !== "object") throw new Error("not a preset");
    if (typeof d.version !== "number" || d.version > 1) throw new Error("newer");
    var format = String(d.format).replace(/^fxsound-linux-/, "tonelynx-");
    if (format === "tonelynx-preset" && tenGains(d.eq)) return { name: d.name, eq: d.eq, fx: d.effects || {} };
    // A configuration file exported from the app works too.
    if (format === "tonelynx-config" && d.settings && tenGains(d.settings.eq)) {
      return { name: d.settings.preset === "Custom" ? "" : d.settings.preset, eq: d.settings.eq, fx: d.settings.effects || {} };
    }
    throw new Error("not a preset");
  }

  var status = $(".lab__status");
  function say(text, kind) {
    status.textContent = text;
    status.className = "lab__status label" + (kind ? " lab__status--" + kind : "");
  }

  $("[data-act=download]").addEventListener("click", function () {
    var blob = new Blob([presetFile()], { type: "application/json" });
    var a = document.createElement("a");
    a.href = URL.createObjectURL(blob);
    a.download = fileName(displayName());
    document.body.appendChild(a);
    a.click();
    setTimeout(function () { URL.revokeObjectURL(a.href); a.remove(); }, 1000);
    say("Downloaded. In Tonelynx: ⋯ beside Preset → Import preset…", "ok");
    FX.track("lab_download");
  });
  $("[data-act=copy]").addEventListener("click", function () {
    var url = location.origin + location.pathname + "#" + hashParams();
    history.replaceState(null, "", "#" + hashParams());
    var done = function () { say("Link copied. Whoever opens it gets this exact curve.", "ok"); };
    if (navigator.clipboard) navigator.clipboard.writeText(url).then(done, function () { prompt("Copy this link:", url); });
    else prompt("Copy this link:", url);
    FX.track("lab_copy_link");
  });
  $("[data-act=submit]").addEventListener("click", function () {
    var name = displayName();
    var q = new URLSearchParams({
      template: "preset.yml", title: "Preset: " + name, name: name, preset: presetFile(),
      link: location.origin + location.pathname + "#" + hashParams()
    });
    window.open(REPO + "/issues/new?" + q.toString(), "_blank", "noopener");
    FX.track("lab_submit");
  });
  $("[data-act=flat]").addEventListener("click", function () {
    load({ name: "", eq: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], fx: [0, 0, 0, 0, 0] }, { basedOn: "Flat" });
  });

  var presetInput = $("[data-file=preset]");
  $("[data-act=open-preset]").addEventListener("click", function () { presetInput.click(); });
  presetInput.addEventListener("change", function () { if (presetInput.files[0]) openFile(presetInput.files[0]); presetInput.value = ""; });

  // Only the most recently opened file may change the editor.
  var openRequest = 0;
  function openFile(file) {
    if (/^audio\//.test(file.type) || /\.(mp3|flac|ogg|opus|wav|m4a|aac|webm)$/i.test(file.name)) { playFile(file); return; }
    var request = ++openRequest;
    file.text().then(function (text) {
      if (request !== openRequest) return;
      load(readPresetText(text), { scroll: false });
      say("Opened “" + displayName() + "”.", "ok");
    }).catch(function (err) {
      if (request !== openRequest) return;
      say(err && err.message === "newer"
        ? "That preset was saved by a newer Tonelynx. This page can’t open it yet."
        : "That file isn’t a Tonelynx preset or an audio file.", "error");
    });
  }
  // Drop a preset or an audio file anywhere on the lab.
  root.addEventListener("dragover", function (e) { e.preventDefault(); root.classList.add("lab--drop"); });
  root.addEventListener("dragleave", function (e) { if (!root.contains(e.relatedTarget)) root.classList.remove("lab--drop"); });
  root.addEventListener("drop", function (e) {
    e.preventDefault();
    root.classList.remove("lab--drop");
    if (e.dataTransfer.files[0]) openFile(e.dataTransfer.files[0]);
  });

  /* ── Listening ──────────────────────────────────────────────────────
     Tonelynx's own engine (engine.wasm, built from the app's audio.rs) runs in
     an AudioWorklet, so every effect sounds as it does in the app. Browsers
     without AudioWorklet, or that won't run audio at 48 kHz, get the EQ and
     HyperBass through Web Audio filters instead. */
  var ctx = null, nodes = null, bufferSrc = null, media = null, mediaNode = null;
  var mediaHeard = false; // whether any of the open file has been audible yet
  var engine = null; // the AudioWorkletNode, once running
  var engineReady = null;
  var engineNote = $("[data-engine-note]");
  var wasmBytes = (window.fetch && window.AudioWorkletNode)
    ? fetch("/assets/engine.wasm").then(function (r) { if (!r.ok) throw new Error(r.status); return r.arrayBuffer(); })
    : Promise.reject(new Error("no AudioWorklet"));
  wasmBytes.catch(function () { /* the filter chain is used */ });

  function startEngine() {
    var fallback = function () {
      if (engineNote) engineNote.textContent = "This browser can’t run Tonelynx’s engine, so the preview plays the EQ and HyperBass only. The other effects are saved with the preset and applied by Tonelynx.";
      FX.track("lab_engine", { mode: "filters" });
    };
    if (ctx.sampleRate !== 48000 || !ctx.audioWorklet) { fallback(); return Promise.resolve(); }
    var timeout = new Promise(function (_, no) { setTimeout(function () { no(new Error("timeout")); }, 4000); });
    return Promise.all([wasmBytes, ctx.audioWorklet.addModule("/assets/engine-worklet.js")]).then(function (r) {
      var node = new AudioWorkletNode(ctx, "tonelynx-engine", {
        numberOfInputs: 1, numberOfOutputs: 1, outputChannelCount: [2],
        channelCount: 2, channelCountMode: "explicit", channelInterpretation: "speakers",
        processorOptions: { bytes: r[0] }
      });
      return Promise.race([timeout, new Promise(function (ok, no) {
        node.port.onmessage = function (e) {
          if (e.data.type === "ready") ok(node);
          else if (e.data.type === "error") no(new Error(e.data.message));
        };
      })]);
    }).then(function (node) {
      // Swap the filter chain for the engine.
      nodes.input.disconnect();
      nodes.input.connect(node);
      node.connect(nodes.out);
      engine = node;
      applyAudio();
      if (engineNote) engineNote.textContent = "You’re hearing Tonelynx’s own audio engine, compiled for the browser: the EQ and all five effects sound exactly as they do in the app.";
      FX.track("lab_engine", { mode: "wasm" });
    }).catch(fallback);
  }
  var source = "demo", playing = false, bypassed = false;
  // Each Play and Pause gets a number; a late render or a failed start only acts if
  // it still belongs to the current one.
  var playRequest = 0, demoRender = null;
  var playBtn = $("[data-act=play]"), abBtn = $("[data-act=ab]"), srcLabel = $(".lab__source");

  function audio() {
    if (ctx) return ctx;
    var AC = window.AudioContext || window.webkitAudioContext;
    // The engine runs at 48 kHz, like the app; the browser resamples for
    // the sound card.
    try { ctx = new AC({ sampleRate: 48000, latencyHint: "interactive" }); } catch (e) { ctx = new AC(); }
    var input = ctx.createGain(), node = input;
    var filters = BANDS.map(function (f, i) {
      var b = ctx.createBiquadFilter();
      b.type = "peaking"; b.frequency.value = f; b.Q.value = FX.Q; b.gain.value = state.eq[i];
      node.connect(b); node = b;
      return b;
    });
    var shelf = ctx.createBiquadFilter();
    shelf.type = "lowshelf"; shelf.frequency.value = FX.SHELF_HZ;
    node.connect(shelf);
    // Like the app's limiter: boosts never clip.
    var limiter = ctx.createDynamicsCompressor();
    limiter.threshold.value = -1; limiter.knee.value = 0; limiter.ratio.value = 20;
    limiter.attack.value = 0.002; limiter.release.value = 0.1;
    shelf.connect(limiter);
    var wet = ctx.createGain(), dry = ctx.createGain(), out = ctx.createGain(), analyser = ctx.createAnalyser();
    dry.gain.value = 0;
    limiter.connect(wet); input.connect(dry); wet.connect(out); dry.connect(out);
    analyser.fftSize = 4096; analyser.smoothingTimeConstant = 0.78;
    // Play and Pause fade through this, so neither clicks.
    var fader = ctx.createGain();
    fader.gain.value = 0;
    out.connect(analyser); out.connect(fader); fader.connect(ctx.destination);
    nodes = { input: input, filters: filters, shelf: shelf, wet: wet, dry: dry, analyser: analyser, out: out, fader: fader };
    applyAudio();
    // The first sound waits for the engine, so the effects don't come in a
    // moment after the music does. On a slow connection it starts with the
    // filters and changes over.
    engineReady = Promise.race([startEngine(), new Promise(function (ok) { setTimeout(ok, 1500); })]);
    return ctx;
  }
  function applyAudio() {
    if (!nodes) return;
    if (engine) {
      // One message with everything, applied at once. A/B is the app's own
      // crossfaded bypass.
      engine.port.postMessage({ eq: state.eq, fx: FX_KEYS.map(function (k) { return state.fx[k]; }), on: !bypassed });
      return;
    }
    var t = ctx.currentTime;
    nodes.filters.forEach(function (b, i) { b.gain.setTargetAtTime(state.eq[i], t, 0.015); });
    nodes.shelf.gain.setTargetAtTime(state.fx.bass / 100 * FX.SHELF_MAX_DB, t, 0.015);
    // A/B crossfades, like the app's power button.
    nodes.wet.gain.setTargetAtTime(bypassed ? 0 : 1, t, 0.02);
    nodes.dry.gain.setTargetAtTime(bypassed ? 1 : 0, t, 0.02);
  }

  function showPlaying(on) {
    playing = on;
    playBtn.textContent = on ? "Pause" : "Play";
    playBtn.setAttribute("aria-pressed", String(on));
    if (on) playBtn.classList.remove("btn--nudge");
  }
  var pauseTimer = 0;
  function fade(to) { nodes.fader.gain.setTargetAtTime(to, ctx.currentTime, 0.012); }

  // Pause keeps your place: the loop or the file carries on from there. The
  // audio context sleeps meanwhile, so a paused page costs nothing.
  function pause() {
    playRequest++;
    showPlaying(false);
    fade(0);
    clearTimeout(pauseTimer);
    pauseTimer = setTimeout(function () {
      if (media) media.pause();
      ctx.suspend();
    }, 80);
  }
  // Drops the current source, to play something else.
  function stop() {
    playRequest++;
    clearTimeout(pauseTimer);
    if (bufferSrc) { try { bufferSrc.stop(); } catch (e) { /* already stopped */ } bufferSrc.disconnect(); bufferSrc = null; }
    if (media) media.pause();
    if (nodes) { nodes.fader.gain.cancelScheduledValues(ctx.currentTime); nodes.fader.gain.value = 0; }
    showPlaying(false);
  }
  function failed(request, text) {
    if (request !== playRequest) return;
    stop();
    say(text, "error");
  }
  function play() {
    audio();
    clearTimeout(pauseTimer);
    var request = ++playRequest;
    var current = function () { return request === playRequest; };
    ctx.resume(); // always: a suspend still under way reads as "running"
    if (status.classList.contains("lab__status--error")) say(""); // about an earlier file
    if (source === "file" && media) {
      // Asked for within the click, as browsers require; heard once ready.
      var begun = media.play();
      if (begun && begun.catch) begun.catch(function () { if (current()) failed(request, "This browser can’t play that file. Try an MP3, OGG, FLAC or WAV."); });
      engineReady.then(function () {
        if (!current()) return;
        if (!mediaHeard) media.currentTime = 0; // it ran on silently meanwhile
        mediaHeard = true;
        fade(1);
      });
    } else {
      source = "demo";
      srcLabel.textContent = "Demo loop (generated in your browser)";
      if (bufferSrc) fade(1);
      else {
        // One render, however many times Play is pressed while it runs.
        if (!demoRender) {
          say("Rendering the demo loop…");
          demoRender = renderDemo(ctx.sampleRate);
          demoRender.then(function () { if (status.textContent === "Rendering the demo loop…") say(""); }, function () { demoRender = null; });
        }
        Promise.all([demoRender, engineReady]).then(function (r) {
          if (!current()) return;
          bufferSrc = ctx.createBufferSource();
          bufferSrc.buffer = r[0]; bufferSrc.loop = true;
          bufferSrc.connect(nodes.input);
          bufferSrc.start();
          fade(1);
        }, function () { failed(request, "The demo loop couldn’t be rendered in this browser. Try your own music."); });
      }
    }
    showPlaying(true);
    spectrum();
  }
  playBtn.addEventListener("click", function () {
    if (playing) pause(); else { play(); FX.track("lab_play", { source: source }); }
  });
  abBtn.addEventListener("click", function () {
    bypassed = !bypassed;
    abBtn.setAttribute("aria-pressed", String(!bypassed));
    abBtn.textContent = bypassed ? "Tonelynx off" : "Tonelynx on";
    applyAudio();
  });
  $("[data-act=demo]").addEventListener("click", function () {
    stop(); source = "demo"; play();
  });
  var audioInput = $("[data-file=audio]");
  $("[data-act=open-audio]").addEventListener("click", function () { audioInput.click(); });
  audioInput.addEventListener("change", function () { if (audioInput.files[0]) playFile(audioInput.files[0]); audioInput.value = ""; });

  function playFile(file) {
    stop();
    audio();
    if (!media) {
      media = new Audio();
      media.loop = true;
      mediaNode = ctx.createMediaElementSource(media);
      mediaNode.connect(nodes.input);
    }
    if (media.src) URL.revokeObjectURL(media.src);
    media.src = URL.createObjectURL(file);
    mediaHeard = false;
    source = "file";
    srcLabel.textContent = file.name + " (stays on your computer)";
    play();
    FX.track("lab_play", { source: "file" });
  }

  // The live spectrum behind the curve, while something plays.
  var bins = null, raf = 0;
  function spectrum() {
    if (raf || !nodes) return;
    var c2 = canvas.getContext("2d");
    bins = bins || new Uint8Array(nodes.analyser.frequencyBinCount);
    var frame = function () {
      raf = 0;
      var rect = canvas.getBoundingClientRect(), dpr = window.devicePixelRatio || 1;
      if (canvas.width !== Math.round(rect.width * dpr)) { canvas.width = Math.round(rect.width * dpr); canvas.height = Math.round(rect.height * dpr); }
      c2.clearRect(0, 0, canvas.width, canvas.height);
      if (!playing) return;
      nodes.analyser.getByteFrequencyData(bins);
      var sx = canvas.width / W, sy = canvas.height / H, nyq = ctx.sampleRate / 2;
      c2.beginPath();
      c2.moveTo(x(F0) * sx, (H - B) * sy);
      for (var i = 0; i <= 96; i++) {
        var f = F0 * Math.pow(F1 / F0, i / 96);
        var v = bins[Math.min(bins.length - 1, Math.round(f / nyq * bins.length))] / 255;
        c2.lineTo(x(f) * sx, (H - B - v * (H - T - B) * 0.9) * sy);
      }
      c2.lineTo(x(F1) * sx, (H - B) * sy);
      c2.closePath();
      c2.fillStyle = "rgba(18, 18, 20, 0.08)";
      c2.fill();
      if (!document.hidden) raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
  }
  document.addEventListener("visibilitychange", function () { if (!document.hidden && playing) spectrum(); });

  /* ── A demo loop, synthesised here: no recording to license or download ── */
  function renderDemo(rate) {
    var bpm = 100, beat = 60 / bpm, bars = 4, len = bars * 4 * beat;
    var off = new OfflineAudioContext(2, Math.ceil(len * rate), rate);
    var master = off.createGain(); master.gain.value = 0.5; master.connect(off.destination);
    var noise = off.createBuffer(1, rate, rate), nd = noise.getChannelData(0);
    for (var i = 0; i < nd.length; i++) nd[i] = Math.random() * 2 - 1;
    var hz = function (m) { return 440 * Math.pow(2, (m - 69) / 12); };
    function env(g, t, a, peak, d) {
      g.gain.setValueAtTime(0.0001, t);
      g.gain.exponentialRampToValueAtTime(peak, t + a);
      g.gain.exponentialRampToValueAtTime(0.0001, t + a + d);
    }
    function pan(node, p) { var s = off.createStereoPanner ? off.createStereoPanner() : null; if (!s) { node.connect(master); return; } s.pan.value = p; node.connect(s); s.connect(master); }
    function kick(t) {
      var o = off.createOscillator(), g = off.createGain();
      o.frequency.setValueAtTime(140, t); o.frequency.exponentialRampToValueAtTime(42, t + 0.14);
      env(g, t, 0.002, 0.9, 0.38); o.connect(g); g.connect(master); o.start(t); o.stop(t + 0.45);
    }
    function hit(t, type, f, q, peak, d, p) {
      var s = off.createBufferSource(), fl = off.createBiquadFilter(), g = off.createGain();
      s.buffer = noise; fl.type = type; fl.frequency.value = f; fl.Q.value = q;
      env(g, t, 0.001, peak, d); s.connect(fl); fl.connect(g); pan(g, p || 0); s.start(t, Math.random() * 0.5); s.stop(t + d + 0.05);
    }
    function tone(t, midi, dur, type, cut, peak, p, det) {
      var o = off.createOscillator(), fl = off.createBiquadFilter(), g = off.createGain();
      o.type = type; o.frequency.value = hz(midi); o.detune.value = det || 0;
      fl.type = "lowpass"; fl.frequency.value = cut; fl.Q.value = 0.8;
      g.gain.setValueAtTime(0.0001, t); g.gain.exponentialRampToValueAtTime(peak, t + Math.min(0.02, dur / 4));
      g.gain.setValueAtTime(peak, t + dur * 0.7); g.gain.exponentialRampToValueAtTime(0.0001, t + dur);
      o.connect(fl); fl.connect(g); pan(g, p || 0); o.start(t); o.stop(t + dur + 0.02);
    }
    var chords = [[57, 60, 64], [53, 57, 60], [48, 52, 55], [55, 59, 62]]; // Am F C G
    var roots = [33, 29, 36, 31];
    for (var bar = 0; bar < bars; bar++) {
      var t0 = bar * 4 * beat, ch = chords[bar];
      ch.forEach(function (m, k) {
        tone(t0, m, 4 * beat, "sawtooth", 1800, 0.05, k - 1, -6);
        tone(t0, m + 12, 4 * beat, "sawtooth", 2400, 0.025, 1 - k, 7);
      });
      for (var s = 0; s < 8; s++) {
        var t = t0 + s * beat / 2;
        tone(t, roots[bar] + (s % 4 === 3 ? 12 : 0), beat * 0.45, "square", 420, 0.22, 0);
        hit(t, "highpass", 7500, 0.7, s % 2 ? 0.16 : 0.1, s === 7 ? 0.22 : 0.05, 0.3);
      }
      for (var b16 = 0; b16 < 16; b16++) {
        var arp = ch[b16 % 3] + 24 - (b16 % 8 > 3 ? 12 : 0);
        tone(t0 + b16 * beat / 4, arp, beat * 0.22, "triangle", 6000, 0.05, -0.4);
      }
      [0, 2].forEach(function (q) { kick(t0 + q * beat); });
      kick(t0 + 2.5 * beat);
      [1, 3].forEach(function (q) {
        hit(t0 + q * beat, "bandpass", 1900, 0.9, 0.5, 0.18, 0);
        tone(t0 + q * beat, 54, 0.08, "triangle", 2000, 0.25, 0);
      });
    }
    return off.startRendering();
  }

  /* ── Start from: suggestion, templates, community ─────────────────── */
  function miniCurve(eq, bass) {
    var pts = [], w = 200, h = 64;
    for (var i = 0; i <= 48; i++) {
      var f = F0 * Math.pow(F1 / F0, i / 48);
      var v = Math.max(-12, Math.min(18, FX.response(eq, bass, f)));
      pts.push((i / 48 * w).toFixed(1) + "," + (h / 2 - v / 18 * (h / 2 - 4)).toFixed(1));
    }
    return '<svg viewBox="0 0 ' + w + " " + h + '" aria-hidden="true"><line x1="0" x2="' + w + '" y1="' + h / 2 + '" y2="' + h / 2 +
      '" class="zero-line"/><polyline points="' + pts.join(" ") + '" class="curve"/></svg>';
  }
  var esc = function (s) { return String(s).replace(/[&<>"]/g, function (c) { return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]; }); };
  function cards(box, list, kind) {
    box.innerHTML = list.map(function (p, i) {
      return '<button type="button" class="tpl" data-i="' + i + '">' + miniCurve(p.eq, (p.fx || [])[4] || 0) +
        '<strong>' + esc(p.name) + "</strong><span>" + esc(p.note || "") + "</span></button>";
    }).join("");
    box.querySelectorAll(".tpl").forEach(function (b) {
      b.addEventListener("click", function () {
        var p = list[+b.dataset.i];
        var builtIn = BUILT_IN.indexOf(p.name) >= 0;
        load({ name: builtIn ? "" : p.name, eq: p.eq, fx: p.fx }, { basedOn: p.name, scroll: true });
        say("Loaded “" + p.name + "”. Shape it, then share it.", "ok");
        FX.track("lab_template", { kind: kind, name: p.name });
      });
    });
  }
  var builtIns = Object.keys(FX.PRESETS).map(function (n) {
    return { name: n, note: "Built into Tonelynx", eq: FX.PRESETS[n].eq, fx: FX.PRESET_FX[n] };
  });
  cards(document.querySelector("[data-templates=built-in]"), builtIns, "built-in");
  cards(document.querySelector("[data-templates=starter]"), STARTERS, "starter");

  var communityBox = document.querySelector("[data-templates=community]");
  if (communityBox && window.fetch) {
    fetch("/presets/community.json").then(function (r) { return r.json(); }).then(function (d) {
      var list = (d.presets || []).filter(function (p) { return Array.isArray(p.eq) && p.eq.length === 10; }).map(function (p) {
        return { name: cleanName(p.name), note: (p.description || "") + (p.author ? " · by " + p.author : ""), eq: p.eq.map(clampEq),
          fx: FX_KEYS.map(function (k) { return clampFx((p.effects || {})[k]); }) };
      });
      if (list.length) { cards(communityBox, list, "community"); communityBox.previousElementSibling.hidden = true; }
    }).catch(function () { /* the empty state stays */ });
  }

  var suggestForm = document.querySelector("[data-suggest]");
  if (suggestForm) {
    // A choice applies at once, and is heard at once while playing.
    suggestForm.addEventListener("change", function () {
      touched = true;
      suggestForm.dispatchEvent(new Event("submit", { cancelable: true }));
    });
    suggestForm.addEventListener("submit", function (e) {
      e.preventDefault();
      var pick = function (n) { var c = suggestForm.querySelector("input[name=" + n + "]:checked"); return c ? c.value : null; };
      var c = SUGGEST.content[pick("content")], d = SUGGEST.device[pick("device")], t = SUGGEST.taste[pick("taste")];
      var base = FX.PRESETS[c.base].eq, baseFx = fxFromArray(FX.PRESET_FX[c.base]);
      var eq = base.map(function (g, i) { return clampEq(g + d.eq[i] + t.eq[i]); });
      var fx = {};
      FX_KEYS.forEach(function (k) { fx[k] = clampFx(baseFx[k] + (t.fx[k] || 0) + (k === "bass" ? d.bass : 0)); });
      var name = "Suggested: " + c.label + " on " + d.label + (t.why ? ", " + t.label : "");
      load({ name: cleanName(name), eq: eq, fx: FX_KEYS.map(function (k) { return fx[k]; }) });
      var why = ["Started from the " + c.base + " preset, tuned for " + c.label + ".", d.why];
      if (t.why) why.push(t.why);
      $("[data-why]").innerHTML = why.map(function (w) { return "<li>" + esc(w) + "</li>"; }).join("");
      $("[data-why-box]").hidden = false;
      say(playing ? "Suggested a starting point. Adjust it by ear." : "Suggested a starting point. Press Play to hear it.", "ok");
      FX.track("lab_suggest", { content: pick("content"), device: pick("device"), taste: pick("taste") });
    });
  }

  // "Skip to content" would replace the preset in the address with #main.
  var skip = document.querySelector(".skip"), main = document.getElementById("main");
  if (skip && main) {
    skip.addEventListener("click", function (e) {
      e.preventDefault();
      main.tabIndex = -1;
      main.focus();
    });
  }

  /* ── Start ────────────────────────────────────────────────────────── */
  function openLink(shared) {
    load(shared, { basedOn: shared.name ? "" : "a shared link" });
    say(shared.name ? "Opened the shared preset “" + cleanName(shared.name) + "”." : "Opened a shared preset.", "ok");
    FX.track("lab_open_link");
  }
  // Coming back to the page (reload, Back) finds the preset in the address
  // too, but it's your own work, not something shared with you.
  var nav = window.performance && performance.getEntriesByType && performance.getEntriesByType("navigation")[0];
  var returning = !!nav && (nav.type === "reload" || nav.type === "back_forward");
  var shared = readHash();
  if (shared && returning) load(shared);
  else if (shared) openLink(shared);
  else load({ name: "", eq: FX.PRESETS.Music.eq, fx: FX.PRESET_FX.Music }, { basedOn: "Music" });
  started = true;
  // A link pasted into the address bar while the lab is open only changes the
  // hash. (The lab's own updates use replaceState, which doesn't fire this.)
  window.addEventListener("hashchange", function () {
    var link = readHash();
    if (link) openLink(link);
  });
})();
