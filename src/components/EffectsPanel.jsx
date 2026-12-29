import React, { memo, useCallback } from "react";
import { PRESET_FX } from "../constants";
import { useT } from "../i18n";
import EffectSlider from "./EffectSlider";

const EFFECTS = Object.keys(PRESET_FX.Flat);

/** Gives a slider an `onChange` that stays the same, so only the one that moves is drawn again. */
const Effect = memo(function Effect({ name, label, value, onChange, disabled }) {
    const change = useCallback((next) => onChange(name, next), [name, onChange]);
    return <EffectSlider label={label} value={value} onChange={change} disabled={disabled} />;
});

/**
 * The Effects tab.
 *
 * Props:
 *   fx                    — the strength of each effect, 0 to 100
 *   onChange(name, value) — an effect was changed
 *   disabled              — processing is off
 */
export default function EffectsPanel({ fx, onChange, disabled }) {
    const t = useT();
    return (
        <div id="panel-fx" role="tabpanel" aria-labelledby="tab-fx" className="fx-panel">
            {EFFECTS.map((name) => (
                <Effect
                    key={name}
                    name={name}
                    label={t(`fx.${name}`)}
                    value={fx[name]}
                    onChange={onChange}
                    disabled={disabled}
                />
            ))}
        </div>
    );
}
