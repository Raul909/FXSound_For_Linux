import React, { useEffect, useRef, useCallback } from "react";
import { call } from "../tauri";
import { useT } from "../i18n";

const BAR_COUNT = 64;
// The size the spectrum was designed at, in the default window: the engine's
// bar heights (0-100) are in pixels of it. Anything drawn scales from here.
const DESIGN_WIDTH = 456;
const DESIGN_HEIGHT = 120;
// Louder bars are stronger, in SHADES steps.
const SHADES = 12;

/** "#rrggbb" as [r, g, b]. */
const toRgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** The solid colour that `front` makes at this opacity over `back`. */
function blend(front, back, opacity) {
    const under = toRgb(back);
    const mixed = toRgb(front).map((c, i) => Math.round(under[i] + (c - under[i]) * opacity));
    return `rgb(${mixed.join(", ")})`;
}

/**
 * The theme's colours (index.css), for the canvas. The bars are blended here,
 * not drawn transparent: a bar can then be drawn over part of itself.
 */
function readPalette(ctx) {
    const style = getComputedStyle(document.documentElement);
    // The canvas gives any solid colour back as #rrggbb.
    const colour = (name) => {
        ctx.fillStyle = style.getPropertyValue(name).trim();
        return ctx.fillStyle;
    };
    const background = colour("--bg-deep");
    const accent = colour("--accent");
    return {
        background,
        baseline: colour("--border"),
        off: colour("--bar-off"),
        // From the quietest bar to the loudest.
        bars: Array.from({ length: SHADES + 1 }, (_, shade) =>
            blend(accent, background, 0.55 + (shade / SHADES) * 0.45)),
    };
}

// Drawing at the display's 60 Hz just repaints interpolation steps between
// spectrum updates. WebKitGTK renders in software by default (see graphics.rs), where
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
// the window is not on screen (see `get_visualizer_data` in commands/sound.rs).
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
 *   theme   — "dark" or "light": its colours are read again when it changes
 */
const Spectrum = React.memo(function Spectrum({ powered, theme }) {
    const canvasRef = useRef(null);
    const targetData = useRef(new Float32Array(BAR_COUNT));
    const fallSpeed = useRef(new Float32Array(BAR_COUNT));
    const displayData = useRef(new Float32Array(BAR_COUNT));
    const poweredRef = useRef(powered);
    // Called when power comes back on, to leave the idle state at once.
    const wakeRef = useRef(null);
    // Forces a repaint after something other than bar movement changed the
    // picture (power toggle, theme switch, canvas resize).
    const needsRepaintRef = useRef(true);

    useEffect(() => {
        poweredRef.current = powered;
        needsRepaintRef.current = true;
        wakeRef.current?.();
    }, [powered]);

    // Read when next painting, once the new theme is on the page.
    const paletteRef = useRef(null);
    useEffect(() => {
        paletteRef.current = null;
        needsRepaintRef.current = true;
        wakeRef.current?.();
    }, [theme]);

    // What is on the canvas now: each bar's top edge and colour, in device
    // pixels. Null after anything that invalidates the whole picture.
    const drawnRef = useRef(null);

    /**
     * Match the canvas backing store to its CSS size times the device pixel
     * ratio, so it is sharp on HiDPI and fractional-scaled desktops. Drawing
     * is in device pixels. Resizing clears the canvas.
     */
    const syncCanvasSize = useCallback((canvas) => {
        const dpr = window.devicePixelRatio || 1;
        const width = Math.max(1, Math.round((canvas.clientWidth || DESIGN_WIDTH) * dpr));
        const height = Math.max(1, Math.round((canvas.clientHeight || DESIGN_HEIGHT) * dpr));
        if (canvas.width !== width || canvas.height !== height) {
            canvas.width = width;
            canvas.height = height;
            drawnRef.current = null;
        }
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
                fallSpeed.current[i] = 0;
            } else if (diff > 0) {
                fallSpeed.current[i] = 0;
                display[i] += diff * (1 - Math.exp(-24 * dt));
                moving = true;
            } else {
                // Constant acceleration in display units/s². A full bar
                // falls in about 320 ms regardless of the refresh rate.
                const speed = fallSpeed.current[i];
                display[i] = Math.max(t, display[i] - (speed + 1000 * dt) * dt);
                fallSpeed.current[i] = display[i] === t ? 0 : speed + 2000 * dt;
                moving = true;
            }
        }
        return moving;
    }, []);

    /**
     * Draw the current bars onto the canvas: no React state, no DOM updates.
     *
     * The spectrum fills half the window in a full-screen tile (#529), ten
     * times its area in the default window, and WebKit paints it in software.
     * So the canvas is opaque (copied to the page, not blended), the bars sit
     * on whole pixels, and only the part of a bar that changed is redrawn.
     */
    const paint = useCallback(() => {
        const canvas = canvasRef.current;
        const ctx = canvas?.getContext("2d", { alpha: false });
        if (!ctx) return false;
        syncCanvasSize(canvas);

        const w = canvas.width;
        const h = canvas.height;
        const scaleX = w / DESIGN_WIDTH;
        const scaleY = h / DESIGN_HEIGHT;
        const scale = Math.min(scaleX, scaleY);
        const isPowered = poweredRef.current;
        const display = displayData.current;
        if (!paletteRef.current) paletteRef.current = readPalette(ctx);
        const palette = paletteRef.current;

        // Narrow tiles combine adjacent bands without losing isolated peaks.
        const group = canvas.clientWidth < 560 ? 2 : 1;
        const count = BAR_COUNT / group;
        // Power off greys the bars, a theme changes every colour, and a
        // resize empties the canvas.
        if (needsRepaintRef.current || drawnRef.current?.length !== count) drawnRef.current = null;
        needsRepaintRef.current = false;
        if (drawnRef.current === null) {
            drawnRef.current = Array.from({ length: count }, () => ({ top: h, shade: -1 }));
            ctx.fillStyle = palette.background;
            ctx.fillRect(0, 0, w, h);
            const line = Math.max(1, Math.round(scale));
            ctx.fillStyle = palette.baseline;
            ctx.fillRect(0, h - line, w, line);
        }

        const gap = 1.5 * group * scaleX;
        const pitch = (w + gap) / count;
        const radius = Math.round(1.5 * scale);
        for (let i = 0; i < count; i++) {
            const height = group === 1 ? display[i] : Math.max(display[2 * i], display[2 * i + 1]);
            const x = Math.round(i * pitch);
            const barW = Math.max(1, Math.round((i + 1) * pitch - gap) - x);
            // In silence a thin line remains, at any size.
            const top = h - Math.max(Math.round(height * scaleY), Math.round(2 * scale), 1);
            const shade = isPowered ? Math.round(Math.min(height / 70, 1) * SHADES) : 0;
            const was = drawnRef.current[i];
            if (top === was.top && shade === was.shade) continue;

            // From the higher of the two tops, down to below the old rounded
            // corners if only the height changed, or all of it in a new shade.
            const from = Math.min(top, was.top);
            const to = shade === was.shade ? Math.min(h, Math.max(top, was.top) + radius) : h;
            ctx.fillStyle = palette.background;
            ctx.fillRect(x, from, barW, to - from);
            ctx.fillStyle = isPowered ? palette.bars[shade] : palette.off;
            if (SUPPORTS_ROUND_RECT && radius > 0 && to - top >= radius) {
                ctx.beginPath();
                ctx.roundRect(x, top, barW, radius, [radius, radius, 0, 0]);
                ctx.fill();
                ctx.fillRect(x, top + radius, barW, to - top - radius);
            } else {
                ctx.fillRect(x, top, barW, to - top);
            }
            was.top = top;
            was.shade = shade;
        }
        return true;
    }, [syncCanvasSize]);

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
            <canvas ref={canvasRef} />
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
 *   theme   — "dark" or "light"
 */
const Visualizer = React.memo(function Visualizer({ powered, enabled = true, theme }) {
    const t = useT();
    if (!enabled) {
        return (
            <div className="visualizer visualizer--off">
                <span className="visualizer__off-label">{t("visualizerOff")}</span>
                <span className="visualizer__off-hint">{t("visualizerOffHint")}</span>
            </div>
        );
    }
    return <Spectrum powered={powered} theme={theme} />;
});

export default Visualizer;
