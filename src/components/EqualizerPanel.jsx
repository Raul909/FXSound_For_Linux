import React, { memo, useCallback } from "react";
import { EQ_BANDS } from "../constants";
import { useT } from "../i18n";
import EQBand from "./EQBand";

/** Gives a band an `onChange` that stays the same, so only the one that moves is drawn again. */
const Band = memo(function Band({ index, freq, value, onChange, disabled }) {
    const change = useCallback((gain) => onChange(index, gain), [index, onChange]);
    return <EQBand freq={freq} value={value} onChange={change} disabled={disabled} />;
});

/**
 * The Equalizer tab.
 *
 * Props:
 *   eq                    — the gain of each band, in dB
 *   onChange(index, gain) — a band was moved
 *   disabled              — processing is off
 */
export default function EqualizerPanel({ eq, onChange, disabled }) {
    const t = useT();
    return (
        <div id="panel-eq" role="tabpanel" aria-labelledby="tab-eq">
            <div className="eq-panel">
                {EQ_BANDS.map((freq, index) => (
                    <Band
                        key={freq}
                        index={index}
                        freq={freq}
                        value={eq[index]}
                        onChange={onChange}
                        disabled={disabled}
                    />
                ))}
            </div>
            <div className="eq-footer">
                <span className="eq-footer__label">-12 dB</span>
                <span className="eq-footer__title">{t("eqTitle")}</span>
                <span className="eq-footer__label">+12 dB</span>
            </div>
        </div>
    );
}
