/**
 * The mouse and keyboard handlers for a slider's track. Values are whole
 * numbers.
 *
 *   value, onChange(value), disabled — as for any control
 *   min, max      — the range
 *   step, bigStep — for the arrow keys, and for Page Up and Page Down
 *   fractionAt(pointer, rect) — how far along the track the pointer is, from
 *                   0 (min) to 1 (max)
 */
export function sliderHandlers({ value, onChange, disabled, min, max, step, bigStep, fractionAt }) {
    const clamp = (v) => Math.max(min, Math.min(max, v));

    function onKeyDown(event) {
        if (disabled) return;
        const target = {
            ArrowUp: value + step,
            ArrowRight: value + step,
            ArrowDown: value - step,
            ArrowLeft: value - step,
            PageUp: value + bigStep,
            PageDown: value - bigStep,
            Home: min,
            End: max,
        }[event.key];
        if (target === undefined) return;
        event.preventDefault();
        if (clamp(target) !== value) onChange(clamp(target));
    }

    function onMouseDown(event) {
        if (disabled) return;
        // Measured once: doing it on every move would force a layout each time.
        const rect = event.currentTarget.getBoundingClientRect();
        const valueAt = (pointer) => Math.round(clamp(min + fractionAt(pointer, rect) * (max - min)));
        let sent = valueAt(event);
        onChange(sent);

        // At most one change per frame, however often the mouse reports.
        let latest = event;
        let frame = 0;
        function send() {
            frame = 0;
            const next = valueAt(latest);
            if (next === sent) return;
            sent = next;
            onChange(next);
        }
        function onMove(move) {
            latest = move;
            if (!frame) frame = requestAnimationFrame(send);
        }
        function onUp() {
            if (frame) {
                cancelAnimationFrame(frame);
                send();
            }
            window.removeEventListener("mousemove", onMove);
            window.removeEventListener("mouseup", onUp);
        }
        window.addEventListener("mousemove", onMove);
        window.addEventListener("mouseup", onUp);
    }

    return { onKeyDown, onMouseDown };
}
