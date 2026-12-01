import React, { useEffect, useRef, useCallback } from "react";
import { call } from "../tauri";
import { useT } from "../i18n";

const BAR_COUNT = 32;
const CANVAS_HEIGHT = 120;
// Drawing at the display's 60 Hz just repaints interpolation steps between
// spectrum updates. WebKitGTK renders in software here (see lib.rs), where
// every frame costs real CPU: 30 fps looks the same and halves the drawing
// work while music plays (#516).
const FRAME_INTERVAL_MS = 1000 / 30;
// While another window has focus, the meter is glanced at, not watched:
// half the frames is half the work.
const BACKGROUND_FRAME_INTERVAL_MS = 1000 / 15;
// Each frame waits out most of its interval on a timer, then takes the next
// display frame. Asking for every display frame and skipping half (as 1.2.1
// did) still made WebKit run a full rendering update 60 times a second; a
// plain timer instead woke the web process ~1300 times a second here.
const VSYNC_SLACK_MS = 12;
// Fetch the spectrum at most this often (in practice every other frame).
const POLL_INTERVAL_MS = 50;
const BACKGROUND_POLL_INTERVAL_MS = 100;
// In silence nothing is drawn; just check this often for sound to resume.
const IDLE_POLL_INTERVAL_MS = 250;
// Bars that hold still this long (a steady tone) go idle as silence does.
const SETTLED_IDLE_MS = 500;
// Frames drawn for this long, with no paint of the window in between, mean
// the window is not on screen (see `get_visualizer_data` in lib.rs).
const UNSEEN_AFTER_MS = 500;
const UNSEEN_MIN_FRAMES = 4;
// While unseen, draw a single frame this often to notice the window return.
// Restoring a window focuses it, which resumes at once; the probe covers a
// window that comes back on screen without focus (e.g. a workspace switch).
const PROBE_INTERVAL_MS = 2000;
const PROBE_SETTLE_MS = 200;

// Canvas.roundRect is missing on WebKitGTK older than 2.40, which still ships
// on long-support distros. Calling it there throws on every animation frame and
// takes the whole visualizer down, so fall back to square bars instead.
const SUPPORTS_ROUND_RECT =
    typeof CanvasRenderingContext2D !== "undefined" &&
    typeof CanvasRenderingContext2D.prototype.roundRect === "function";

/**
 * Real-time audio spectrum visualizer (canvas-based).
 *
 * Bar heights come from the Rust engine's FFT of the processed signal, polled
 * over the Tauri bridge.
 *
 * It does work only while that work reaches the screen (#518). It used to
 * run a 60 Hz animation loop and 20 polls a second for as long as the window
 * existed: in silence, when bypassed, and minimized, where powertop showed
 * the web process at ~200 ms/s and the laptop drawing 3–4× its idle power.
 * Now it:
 *   - stops drawing once the bars have settled (silence, bypass, a steady
 *     tone), and only polls a few times a second for them to change;
 *   - draws at 15 fps instead of 30 while another window has focus;
 *   - stops completely while the page is hidden (window closed or unmapped);
 *   - pauses when its frames stop reaching the screen. On Wayland a minimized
 *     window is never told it is minimized, so the page stays "visible"; but
 *     the compositor stops letting GTK paint it, and the backend counts those
 *     paints.
 *
 * Props:
 *   powered — when false, bars fall to the floor and polling stops
 */
const Spectrum = React.memo(function Spectrum({ powered }) {
    const canvasRef = useRef(null);
    const targetData = useRef(new Float32Array(BAR_COUNT));
    const displayData = useRef(new Float32Array(BAR_COUNT));
    const poweredRef = useRef(powered);
    // Called when power comes back on, to leave the idle state at once.
    const wakeRef = useRef(null);
    // Cache the CanvasGradient to avoid recreating it every frame
    const gradientCacheRef = useRef(null);
    // Forces a repaint after something other than bar movement changed the
    // picture (power toggle, canvas resize).
    const needsRepaintRef = useRef(true);

    useEffect(() => {
        poweredRef.current = powered;
        needsRepaintRef.current = true;
        wakeRef.current?.();
    }, [powered]);

    // Create or retrieve the cached red gradient for bars
    const getBarGradient = useCallback((ctx, h) => {
        if (gradientCacheRef.current) {
            return gradientCacheRef.current;
        }
        const grad = ctx.createLinearGradient(0, h, 0, 0);
        grad.addColorStop(0, "#6b0f20");     // Deep dark red at base
        grad.addColorStop(0.3, "#a11d38");   // Rich red
        grad.addColorStop(0.6, "#e63462");   // FXSound accent red
        grad.addColorStop(0.85, "#f7546f");  // Lighter red
        grad.addColorStop(1, "#ff7a8a");     // Bright tip
        gradientCacheRef.current = grad;
        return grad;
    }, []);

    /**
     * Match the canvas backing store to its CSS size times the device pixel
     * ratio, then scale the context so drawing code can keep working in CSS
     * pixels, sharp on HiDPI and fractional-scaled desktops.
     */
    const syncCanvasSize = useCallback((canvas, ctx) => {
        const dpr = window.devicePixelRatio || 1;
        const cssWidth = canvas.clientWidth || canvas.width;
        const pixelWidth = Math.max(1, Math.round(cssWidth * dpr));
        const pixelHeight = Math.max(1, Math.round(CANVAS_HEIGHT * dpr));

        if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
            canvas.width = pixelWidth;
            canvas.height = pixelHeight;
            gradientCacheRef.current = null; // gradient is tied to the old size
        }
        ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
        return cssWidth;
    }, []);

    /** Move the displayed bars towards their targets; true while any moves. */
    const step = useCallback((dt) => {
        const isPowered = poweredRef.current;
        const target = targetData.current;
        const display = displayData.current;
        let moving = false;
        // When bypassed every bar targets zero, so the meter visibly falls
        // instead of freezing on the last frame captured before power-off.
        for (let i = 0; i < BAR_COUNT; i++) {
            const t = isPowered ? target[i] : 0;
            const diff = t - display[i];
            // Snap when close, to avoid endless asymptotic steps.
            if (Math.abs(diff) < 0.05) {
                display[i] = t;
            } else {
                const speed = t > display[i] ? 14 : 5;
                display[i] += diff * Math.min(speed * dt, 1);
                moving = true;
            }
        }
        return moving;
    }, []);

    /** Draw the current bars onto the canvas: no React state, no DOM updates. */
    const paint = useCallback(() => {
        const canvas = canvasRef.current;
        const ctx = canvas?.getContext("2d");
        if (!ctx) return false;
        needsRepaintRef.current = false;

        const w = syncCanvasSize(canvas, ctx);
        const h = CANVAS_HEIGHT;
        const isPowered = poweredRef.current;
        const display = displayData.current;

        ctx.clearRect(0, 0, w, h);

        // Draw subtle horizontal baseline
        ctx.strokeStyle = "rgba(230, 52, 98, 0.12)";
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(0, h - 1);
        ctx.lineTo(w, h - 1);
        ctx.stroke();

        const gap = 3;
        const barW = (w - gap * (BAR_COUNT - 1)) / BAR_COUNT;
        const barGrad = isPowered ? getBarGradient(ctx, h) : null;

        for (let i = 0; i < BAR_COUNT; i++) {
            const barH = Math.max(2, display[i]);
            const x = i * (barW + gap);
            const y = h - barH;

            ctx.beginPath();
            if (SUPPORTS_ROUND_RECT) {
                ctx.roundRect(x, y, barW, barH, isPowered ? [3, 3, 0, 0] : [1, 1, 0, 0]);
            } else {
                ctx.rect(x, y, barW, barH);
            }

            if (!isPowered) {
                ctx.fillStyle = "#1e1e2a";
                ctx.globalAlpha = 0.3;
                ctx.fill();
                ctx.globalAlpha = 1;
                continue;
            }

            const intensity = Math.min(barH / 70, 1);

            ctx.globalAlpha = 0.5 + intensity * 0.5;
            ctx.fillStyle = barGrad;
            ctx.fill();

            // Top glow highlight on taller bars
            if (barH > 8) {
                ctx.globalAlpha = intensity * 0.4;
                ctx.fillStyle = "#ff8a9a";
                ctx.fillRect(x + 1, y, barW - 2, 2);
            }
        }
        ctx.globalAlpha = 1;
        return true;
    }, [getBarGradient, syncCanvasSize]);

    useEffect(() => {
        let cancelled = false;
        // "run": animating · "idle": silent, nothing to draw · "unseen": the
        // window is not on screen · "hidden": the page is hidden.
        let mode = "run";
        let timer = 0;
        let raf = 0;
        let fake = false; // no backend: `npm run dev` in a plain browser
        let fakePhase = 0;
        let polling = false;
        let lastPoll = -Infinity;
        let lastStep = performance.now();
        let settledSince = null;
        // Paint tracking: frames drawn, the window's paint count, and the
        // time and frame count when that count last changed.
        let draws = 0;
        let paints = null;
        let paintsWork = false;
        let mark = { t: 0, draws: 0 };

        const stop = () => {
            if (timer) clearTimeout(timer);
            if (raf) cancelAnimationFrame(raf);
            timer = 0;
            raf = 0;
        };

        const silent = () =>
            !poweredRef.current || targetData.current.every((v) => v === 0);
        // New spectrum data that would move the bars (the snap threshold of step()).
        const changed = () => {
            const on = poweredRef.current;
            const display = displayData.current;
            return targetData.current.some((v, i) => Math.abs((on ? v : 0) - display[i]) >= 0.05);
        };

        function enter(next) {
            if (cancelled) return;
            stop();
            mode = document.hidden ? "hidden" : next;
            if (mode === "run") {
                // Due at once: the first frame draws on the next vsync.
                lastStep = performance.now() - FRAME_INTERVAL_MS;
                settledSince = null;
                raf = requestAnimationFrame(frame);
            } else if (mode === "idle") {
                timer = setTimeout(idlePoll, IDLE_POLL_INTERVAL_MS);
            } else if (mode === "unseen") {
                timer = setTimeout(probe, PROBE_INTERVAL_MS);
            }
            // "hidden": nothing runs until the page is shown again.
        }

        function setBars(data) {
            const src = targetData.current;
            const ratio = data.length / BAR_COUNT;
            for (let i = 0; i < BAR_COUNT; i++) {
                const si = Math.floor(i * ratio);
                const ni = Math.min(si + 1, data.length - 1);
                const f = (i * ratio) - si;
                src[i] = data[si] * (1 - f) + data[ni] * f;
            }
        }

        function trackPaints(count) {
            const now = performance.now();
            if (count !== paints) {
                // Only trust the count once it has been seen to move.
                paintsWork = paints !== null;
                paints = count;
                mark = { t: now, draws };
                if (mode === "unseen") enter("run");
            } else if (
                mode === "run" && paintsWork &&
                now - mark.t >= UNSEEN_AFTER_MS &&
                draws - mark.draws >= UNSEEN_MIN_FRAMES
            ) {
                enter("unseen");
            }
        }

        function poll() {
            lastPoll = performance.now();
            if (fake) {
                // Decorative sweep for the browser preview only; the packaged
                // app never shows invented spectrum data.
                fakePhase += 0.08;
                const tgt = targetData.current;
                for (let i = 0; i < BAR_COUNT; i++) {
                    tgt[i] = (Math.sin(fakePhase + i * 0.3) * 0.5 + 0.5 +
                              Math.sin(fakePhase * 1.3 + i * 0.2) * 0.3 + 0.3) * 35 + 5;
                }
                return Promise.resolve();
            }
            polling = true;
            return call("get_visualizer_data")
                .then((data) => {
                    if (cancelled || !data) return;
                    if (data.bars?.length) setBars(data.bars);
                    if (typeof data.paints === "number") trackPaints(data.paints);
                })
                .catch(() => { /* transient IPC failure — keep going */ })
                .finally(() => { polling = false; });
        }

        function frame() {
            raf = 0;
            if (cancelled || mode !== "run") return;
            const now = performance.now();
            const focused = document.hasFocus();
            const interval = focused ? FRAME_INTERVAL_MS : BACKGROUND_FRAME_INTERVAL_MS;
            // On a fast display the timer can land a vsync early.
            if (now - lastStep < interval - 2) {
                raf = requestAnimationFrame(frame);
                return;
            }
            if (
                !polling && poweredRef.current &&
                now - lastPoll >= (focused ? POLL_INTERVAL_MS : BACKGROUND_POLL_INTERVAL_MS)
            ) {
                poll();
            }
            const dt = Math.min((now - lastStep) / 1000, 0.1);
            lastStep = now;
            const moving = step(dt);
            if ((moving || needsRepaintRef.current) && paint()) draws++;
            if (moving) settledSince = null;
            else if (settledSince === null) settledSince = now;
            if (
                !moving && !needsRepaintRef.current && !polling &&
                (silent() || now - settledSince >= SETTLED_IDLE_MS)
            ) {
                enter("idle");
                return;
            }
            if (mode === "run" && !timer && !raf) {
                timer = setTimeout(() => {
                    timer = 0;
                    raf = requestAnimationFrame(frame);
                }, Math.max(0, interval - VSYNC_SLACK_MS));
            }
        }

        function idlePoll() {
            timer = 0;
            if (cancelled || mode !== "idle") return;
            // Bypassed: the bars stay down until power comes back (wakeRef).
            if (!poweredRef.current) return;
            poll().finally(() => {
                if (cancelled || mode !== "idle") return;
                if (changed()) enter("run");
                else if (!timer) timer = setTimeout(idlePoll, IDLE_POLL_INTERVAL_MS);
            });
        }

        function probe() {
            timer = 0;
            if (cancelled || mode !== "unseen") return;
            if (paint()) draws++;
            // Give WebKit and GTK time to paint that frame, then look.
            timer = setTimeout(() => {
                timer = 0;
                if (cancelled || mode !== "unseen") return;
                poll().finally(() => {
                    if (!cancelled && mode === "unseen" && !timer) {
                        timer = setTimeout(probe, PROBE_INTERVAL_MS);
                    }
                });
            }, PROBE_SETTLE_MS);
        }

        wakeRef.current = () => {
            if (mode === "idle") enter("run");
        };
        const onVisibility = () => enter(document.hidden ? "hidden" : "run");
        // Focus or the pointer over the window means it is on screen,
        // whatever the paint count says.
        const onFocus = () => {
            if (mode === "unseen" || mode === "hidden") enter("run");
        };
        const onResize = () => {
            needsRepaintRef.current = true;
            if (mode === "idle") paint();
        };

        // A successful call means the backend is present; its value not
        // being loud yet is irrelevant.
        call("get_visualizer_data")
            .catch(() => { fake = true; })
            .finally(() => enter("run"));

        document.addEventListener("visibilitychange", onVisibility);
        window.addEventListener("focus", onFocus);
        window.addEventListener("pointermove", onFocus, { passive: true });
        window.addEventListener("pointerdown", onFocus, { passive: true });
        window.addEventListener("resize", onResize);

        return () => {
            cancelled = true;
            stop();
            wakeRef.current = null;
            document.removeEventListener("visibilitychange", onVisibility);
            window.removeEventListener("focus", onFocus);
            window.removeEventListener("pointermove", onFocus);
            window.removeEventListener("pointerdown", onFocus);
            window.removeEventListener("resize", onResize);
        };
    }, [step, paint]);

    return (
        <div className="visualizer" aria-hidden="true">
            <canvas
                ref={canvasRef}
                style={{ display: "block", width: "100%", height: `${CANVAS_HEIGHT}px` }}
            />
        </div>
    );
});

/**
 * The spectrum, or a quiet placeholder of the same size when the user has
 * turned it off in Settings — which leaves the web view with nothing to do.
 *
 * Props:
 *   powered — processing on (bars) or bypassed (bars fall)
 *   enabled — the Settings tab's "Visualizer" option
 */
const Visualizer = React.memo(function Visualizer({ powered, enabled = true }) {
    const t = useT();
    if (!enabled) {
        return (
            <div className="visualizer visualizer--off">
                <span className="visualizer__off-label">{t("visualizerOff")}</span>
                <span className="visualizer__off-hint">{t("visualizerOffHint")}</span>
            </div>
        );
    }
    return <Spectrum powered={powered} />;
});

export default Visualizer;
