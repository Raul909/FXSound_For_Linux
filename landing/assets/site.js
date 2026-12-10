/* FXSound for Linux — website behaviour. Plain JavaScript, no dependencies.
   Every page works without it; this only adds copy buttons, the GitHub star
   count, the preset response graph and the changelog. */
(function () {
  "use strict";

  /* ── Copy buttons ─────────────────────────────────────────────────── */
  // <div class="cmd"><code>…</code></div> and <div class="code-wrap"><pre>…</pre></div>
  document.querySelectorAll(".cmd, .code-wrap").forEach(function (box) {
    if (!navigator.clipboard) return;
    var src = box.querySelector("code, pre");
    var btn = document.createElement("button");
    btn.type = "button";
    btn.className = "copy";
    btn.textContent = "Copy";
    btn.setAttribute("aria-label", "Copy command");
    btn.addEventListener("click", function () {
      // Comment lines (# …) are explanations, not commands.
      var text = src.innerText.split("\n").filter(function (l) { return !/^\s*#/.test(l); }).join("\n").trim();
      navigator.clipboard.writeText(text).then(function () {
        btn.textContent = "Copied";
        setTimeout(function () { btn.textContent = "Copy"; }, 1600);
      });
    });
    box.appendChild(btn);
  });

  /* ── GitHub stars (cached for an hour; the API allows 60 calls/hour) ─ */
  var starEls = document.querySelectorAll("[data-stars]");
  if (starEls.length) {
    var show = function (n) { starEls.forEach(function (el) { el.textContent = "★ " + n; }); };
    var cached = null;
    try { cached = JSON.parse(localStorage.getItem("fx-stars") || "null"); } catch (e) { /* private mode */ }
    if (cached && Date.now() - cached.t < 3600e3) {
      show(cached.n);
    } else if (window.fetch) {
      fetch("https://api.github.com/repos/Raul909/FXSound_For_Linux")
        .then(function (r) { return r.ok ? r.json() : Promise.reject(r.status); })
        .then(function (d) {
          show(d.stargazers_count);
          try { localStorage.setItem("fx-stars", JSON.stringify({ n: d.stargazers_count, t: Date.now() })); } catch (e) { /* ignore */ }
        })
        .catch(function () { /* the link still works without a count */ });
    }
  }

  /* ── Preset response graph ────────────────────────────────────────── */
  // Same data as src/constants.js (PRESET_EQ, and PRESET_FX.bass for the
  // HyperBass shelf). Keep in sync when presets change.
  var BANDS = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
  var BAND_LABELS = ["32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k"];
  var PRESETS = {
    "Flat": { eq: [0, 0, 0, 0, 0, 0, 0, 0, 0, 0], bass: 0 },
    "Music": { eq: [3, 2, 1, 0, -1, 0, 2, 3, 3, 2], bass: 45 },
    "Movies": { eq: [4, 3, 2, 0, -1, 0, 1, 2, 3, 4], bass: 55 },
    "Gaming": { eq: [5, 4, 2, 1, 0, 0, 1, 2, 4, 5], bass: 60 },
    "Podcast": { eq: [-1, 0, 2, 4, 4, 3, 2, 1, 0, -1], bass: 20 },
    "Bass Boost": { eq: [8, 7, 5, 3, 0, -1, -1, -1, -2, -2], bass: 90 },
    "Vocal Boost": { eq: [-2, -1, 0, 3, 5, 5, 3, 1, 0, -1], bass: 15 },
    "Deep Bass": { eq: [10, 8, 6, 2, 0, -1, -2, -2, -3, -3], bass: 95 },
    "Treble Boost": { eq: [-3, -2, -1, 0, 1, 2, 4, 6, 7, 8], bass: 10 },
    "Night Mode": { eq: [2, 2, 1, 0, -2, -2, -1, 0, 1, 2], bass: 30 }
  };
  var FS = 48000, Q = 1.4, SHELF_HZ = 110, SHELF_MAX_DB = 6, SHELF_SLOPE = 0.9;

  // The audio engine's own biquads (src-tauri/src/audio.rs, RBJ cookbook).
  function peaking(f0, g) {
    var A = Math.pow(10, g / 40), w0 = 2 * Math.PI * f0 / FS, al = Math.sin(w0) / (2 * Q), c = Math.cos(w0);
    return [1 + al * A, -2 * c, 1 - al * A, 1 + al / A, -2 * c, 1 - al / A];
  }
  function lowShelf(f0, g, s) {
    var A = Math.pow(10, g / 40), w0 = 2 * Math.PI * f0 / FS, c = Math.cos(w0);
    var k = Math.sin(w0) * Math.sqrt((A * A + 1) * (1 / s - 1) + 2 * A);
    return [A * ((A + 1) - (A - 1) * c + k), 2 * A * ((A - 1) - (A + 1) * c), A * ((A + 1) - (A - 1) * c - k),
      (A + 1) + (A - 1) * c + k, -2 * ((A - 1) + (A + 1) * c), (A + 1) + (A - 1) * c - k];
  }
  function magDb(bq, f) {
    var w = 2 * Math.PI * f / FS, c1 = Math.cos(w), s1 = Math.sin(w), c2 = Math.cos(2 * w), s2 = Math.sin(2 * w);
    var nr = bq[0] + bq[1] * c1 + bq[2] * c2, ni = -(bq[1] * s1 + bq[2] * s2);
    var dr = bq[3] + bq[4] * c1 + bq[5] * c2, di = -(bq[4] * s1 + bq[5] * s2);
    return 10 * Math.log10((nr * nr + ni * ni) / (dr * dr + di * di));
  }
  function response(eq, bass, f) {
    var db = 0;
    for (var i = 0; i < 10; i++) if (Math.abs(eq[i]) >= 0.1) db += magDb(peaking(BANDS[i], eq[i]), f);
    if (bass >= 0.5) db += magDb(lowShelf(SHELF_HZ, bass / 100 * SHELF_MAX_DB, SHELF_SLOPE), f);
    return db;
  }

  // Shared with the EQ Lab (assets/lab.js).
  var PRESET_FX = {
    "Flat": [0, 0, 0, 0, 0], "Music": [65, 40, 50, 30, 45], "Movies": [70, 75, 60, 80, 55],
    "Gaming": [60, 50, 70, 90, 60], "Podcast": [80, 20, 55, 10, 20], "Bass Boost": [50, 30, 65, 20, 90],
    "Vocal Boost": [85, 35, 50, 25, 15], "Deep Bass": [45, 25, 70, 15, 95], "Treble Boost": [75, 45, 45, 35, 10],
    "Night Mode": [55, 60, 35, 40, 30]
  };
  window.FXSound = {
    BANDS: BANDS, BAND_LABELS: BAND_LABELS, PRESETS: PRESETS, PRESET_FX: PRESET_FX,
    response: response, SHELF_HZ: SHELF_HZ, SHELF_MAX_DB: SHELF_MAX_DB, Q: Q,
    track: function (name, params) { if (typeof window.gtag === "function") window.gtag("event", name, params || {}); }
  };

  // Count installs and downloads started from any page (Google Analytics).
  document.addEventListener("click", function (e) {
    var a = e.target.closest && e.target.closest("a[href]");
    if (!a) return;
    var href = a.getAttribute("href");
    if (/snapcraft\.io\/fxsound-linux/.test(href)) window.FXSound.track("install_click", { method: "snap" });
    else if (/releases\/latest\/download\//.test(href)) window.FXSound.track("install_click", { method: href.split(".").pop().toLowerCase() });
  });

  document.querySelectorAll("[data-eq]").forEach(function (root) {
    var svg = root.querySelector("svg");
    var nameEl = root.querySelector(".eq__name");
    var bandsEl = root.querySelector(".eq__bands");
    // The preset buttons sit under the graph, beside it in the markup.
    var scope = root.closest("section") || document;
    var buttons = Array.prototype.slice.call(scope.querySelectorAll("[data-preset]"));
    var NS = "http://www.w3.org/2000/svg";
    // Deep Bass peaks at +17.5 dB and no preset cuts below -4 dB.
    var W = 1000, H = 340, L = 46, R = 14, T = 18, B = 34, LO = -12, HI = 18;
    var F0 = 20, F1 = 20000;
    var x = function (f) { return L + (Math.log(f / F0) / Math.log(F1 / F0)) * (W - L - R); };
    var y = function (db) { return T + (1 - (db - LO) / (HI - LO)) * (H - T - B); };
    var el = function (name, attrs, parent) {
      var n = document.createElementNS(NS, name);
      for (var k in attrs) n.setAttribute(k, attrs[k]);
      (parent || svg).appendChild(n);
      return n;
    };

    svg.setAttribute("viewBox", "0 0 " + W + " " + H);
    [-12, -6, 0, 6, 12, 18].forEach(function (d) {
      el("line", { x1: L, x2: W - R, y1: y(d), y2: y(d), class: d === 0 ? "zero-line" : "grid-line" });
      if (d > LO && d < HI) {
        var t = el("text", { x: L - 10, y: y(d) + 4, "text-anchor": "end", class: "axis" });
        t.textContent = (d > 0 ? "+" : "") + d;
      }
    });
    BANDS.forEach(function (f, i) {
      el("line", { x1: x(f), x2: x(f), y1: T, y2: H - B, class: "grid-line" });
      var t = el("text", { x: x(f), y: H - 12, "text-anchor": "middle", class: "axis" });
      t.textContent = BAND_LABELS[i];
    });
    var dbLabel = el("text", { x: L - 10, y: T - 4 + 4, "text-anchor": "end", class: "axis" });
    dbLabel.textContent = "dB";
    var hzLabel = el("text", { x: W - R, y: H - 12, "text-anchor": "end", class: "axis" });
    hzLabel.textContent = "Hz";
    var area = el("path", { class: "area" });
    var curve = el("path", { class: "curve" });
    var caps = BANDS.map(function () { return el("rect", { width: 14, height: 6, class: "dot" }); });

    var current = { eq: PRESETS.Music.eq.slice(), bass: PRESETS.Music.bass };
    function draw(state) {
      var d = "", pts = 120;
      for (var i = 0; i <= pts; i++) {
        var f = F0 * Math.pow(F1 / F0, i / pts);
        var v = Math.max(LO, Math.min(HI, response(state.eq, state.bass, f)));
        d += (i ? "L" : "M") + x(f).toFixed(1) + " " + y(v).toFixed(1);
      }
      curve.setAttribute("d", d);
      area.setAttribute("d", d + "L" + x(F1) + " " + y(0) + "L" + x(F0) + " " + y(0) + "Z");
      caps.forEach(function (c, i) {
        c.setAttribute("x", x(BANDS[i]) - 7);
        c.setAttribute("y", y(state.eq[i]) - 3);
      });
    }
    function setBands(name) {
      var p = PRESETS[name];
      bandsEl.innerHTML = p.eq.map(function (g, i) {
        return "<div><b>" + (g > 0 ? "+" : "") + g + "</b>" + BAND_LABELS[i] + "</div>";
      }).join("");
    }
    var anim = 0;
    var still = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    function select(name) {
      buttons.forEach(function (b) { b.setAttribute("aria-pressed", String(b.getAttribute("data-preset") === name)); });
      nameEl.textContent = name;
      setBands(name);
      var from = { eq: current.eq.slice(), bass: current.bass }, to = PRESETS[name];
      cancelAnimationFrame(anim);
      if (still) { current = { eq: to.eq.slice(), bass: to.bass }; draw(current); return; }
      var t0 = performance.now();
      (function frame(now) {
        var k = Math.min(1, (now - t0) / 420), e = 1 - Math.pow(1 - k, 3);
        current = {
          eq: from.eq.map(function (g, i) { return g + (to.eq[i] - g) * e; }),
          bass: from.bass + (to.bass - from.bass) * e
        };
        draw(current);
        if (k < 1) anim = requestAnimationFrame(frame);
      })(t0);
    }
    buttons.forEach(function (b) {
      b.addEventListener("click", function () { select(b.getAttribute("data-preset")); });
    });
    draw(current);
    setBands("Music");
  });

  /* ── Changelog, from GitHub Releases ──────────────────────────────── */
  var list = document.querySelector("[data-releases]");
  if (list && window.fetch) {
    var esc = function (s) {
      return s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
    };
    // Enough Markdown for our release notes: headings, lists, bold, code, links.
    var inline = function (s) {
      return esc(s)
        .replace(/`([^`]+)`/g, "<code>$1</code>")
        .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
        .replace(/\[([^\]]+)\]\((https:\/\/[^)\s]+)\)/g, '<a href="$2" rel="noopener">$1</a>');
    };
    var md = function (text) {
      var out = [], inList = false;
      text.replace(/\r/g, "").split("\n").forEach(function (line) {
        var m;
        if ((m = line.match(/^\s*[-*] (.*)/))) {
          if (!inList) { out.push("<ul>"); inList = true; }
          out.push("<li>" + inline(m[1]) + "</li>");
          return;
        }
        if (/^\s{2,}\S/.test(line) && inList) { out[out.length - 1] = out[out.length - 1].replace(/<\/li>$/, " " + inline(line.trim()) + "</li>"); return; }
        if (inList) { out.push("</ul>"); inList = false; }
        if ((m = line.match(/^#{1,6} (.*)/))) out.push("<h3>" + inline(m[1]) + "</h3>");
        else if (line.trim()) out.push("<p>" + inline(line) + "</p>");
      });
      if (inList) out.push("</ul>");
      return out.join("");
    };
    fetch("https://api.github.com/repos/Raul909/FXSound_For_Linux/releases?per_page=12")
      .then(function (r) { return r.ok ? r.json() : Promise.reject(r.status); })
      .then(function (releases) {
        list.innerHTML = releases.filter(function (r) { return !r.draft; }).map(function (r) {
          var date = new Date(r.published_at).toLocaleDateString("en", { year: "numeric", month: "long", day: "numeric" });
          return '<article class="release"><div><h2>' + esc(r.tag_name.replace(/^v/, "")) + '</h2><p class="label">' + date +
            '</p><p class="label"><a class="link" href="' + esc(r.html_url) + '" rel="noopener">Files on GitHub</a></p></div>' +
            '<div class="prose">' + md(r.body || "") + "</div></article>";
        }).join("");
      })
      .catch(function () { /* the static fallback link stays */ });
  }
})();
