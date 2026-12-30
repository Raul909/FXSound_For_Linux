import { memo } from "react";
import { useT } from "../i18n";
import { sliderHandlers } from "../slider";

/**
 * A single vertical EQ band slider.
 *
 * Renders a draggable vertical slider for one frequency band of the equalizer.
 * The slider maps mouse position to a gain value between -12 dB and +12 dB.
 *
 * Props:
 *   freq     — frequency label to display (e.g. "32", "1K")
 *   value    — current gain in dB (-12 to +12)
 *   onChange — callback receiving the new gain value
 *   disabled — whether the slider is interactive
 */
const EQBand = memo(function EQBand({ freq, value, onChange, disabled }) {
    const t = useT();
    const handlers = sliderHandlers({
        value, onChange, disabled,
        min: -12, max: 12, step: 1, bigStep: 3,
        fractionAt: (pointer, rect) => 1 - (pointer.clientY - rect.top) / rect.height,
    });

    // Calculate thumb position as a percentage (0% = -12dB bottom, 100% = +12dB top)
    const thumbPercent = ((value + 12) / 24) * 100;

    // Calculate the filled region from center (50%) to the thumb position
    const fillTop = value >= 0 ? (100 - thumbPercent) : 50;
    const fillHeight = Math.abs(thumbPercent - 50);

    return (
        <div className="eq-band">
            {/* Current gain value label */}
            <span className="eq-band__value" aria-hidden="true">
                {value > 0 ? `+${value}` : value}
            </span>

            {/* Vertical slider track */}
            <div
                {...handlers}
                className="eq-band__track"
                style={{ cursor: disabled ? "default" : "pointer" }}
                title={disabled ? t("powerOnToAdjust") : undefined}
                role="slider"
                tabIndex={disabled ? -1 : 0}
                aria-label={t("eqBand", { freq })}
                aria-valuemin={-12}
                aria-valuemax={12}
                aria-valuenow={value}
                aria-valuetext={`${value > 0 ? '+' : ''}${value} decibels`}
                aria-disabled={disabled}
                aria-orientation="vertical"
            >
                {/* Center line marking 0 dB */}
                <div className="eq-band__center-line" />

                {/* Filled region from center to thumb (shows boost/cut) */}
                <div
                    className="eq-band__fill"
                    style={{
                        top: `${fillTop}%`,
                        height: `${fillHeight}%`,
                    }}
                />

                {/* Draggable thumb */}
                <div
                    className="eq-band__thumb"
                    style={{ top: `${100 - thumbPercent}%` }}
                />
            </div>

            {/* Frequency label */}
            <span className="eq-band__freq" aria-hidden="true">{freq}</span>
        </div>
    );
});

export default EQBand;
