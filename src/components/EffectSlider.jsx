import { memo } from "react";
import { useT } from "../i18n";
import { sliderHandlers } from "../slider";

/**
 * A horizontal effect slider.
 *
 * Renders a draggable horizontal slider for one audio effect.
 * The slider maps mouse position to an intensity value between 0 and 100.
 *
 * Props:
 *   label    — effect name displayed to the left (e.g. "Fidelity")
 *   value    — current intensity (0–100)
 *   onChange — callback receiving the new value
 *   disabled — whether the slider is interactive
 */
const EffectSlider = memo(function EffectSlider({ label, value, onChange, disabled }) {
    const t = useT();
    const handlers = sliderHandlers({
        value, onChange, disabled,
        min: 0, max: 100, step: 5, bigStep: 10,
        fractionAt: (pointer, rect) => (pointer.clientX - rect.left) / rect.width,
    });

    return (
        <div className="effect-slider">
            {/* Effect name */}
            <span className="effect-slider__label" id={`label-${label.replace(/\s+/g, '-')}`}>{label}</span>

            {/* Horizontal slider track */}
            <div
                {...handlers}
                className="effect-slider__track"
                style={{ cursor: disabled ? "default" : "pointer" }}
                title={disabled ? t("powerOnToAdjust") : undefined}
                role="slider"
                tabIndex={disabled ? -1 : 0}
                aria-labelledby={`label-${label.replace(/\s+/g, '-')}`}
                aria-valuemin={0}
                aria-valuemax={100}
                aria-valuenow={value}
                aria-disabled={disabled}
            >
                {/* Filled portion of the track */}
                <div
                    className="effect-slider__fill"
                    style={{ width: `${value}%` }}
                />

                {/* Draggable thumb */}
                <div
                    className="effect-slider__thumb"
                    style={{ left: `${value}%` }}
                />
            </div>

            {/* Current numeric value */}
            <span className="effect-slider__value" aria-hidden="true">{value}</span>
        </div>
    );
});

export default EffectSlider;
