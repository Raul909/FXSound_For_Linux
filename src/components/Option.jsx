import React from "react";

/** An on/off switch with its label and explanation. */
/** `busy`: a change is in progress. The switch ignores presses but keeps the
 *  keyboard focus, which a disabled button would lose. */
export default function Option({ id, label, description, checked, onChange, disabled, busy }) {
    return (
        <div className="option">
            <div className="option__text">
                <div className="option__label" id={`${id}-label`}>{label}</div>
                <div className="option__desc" id={`${id}-desc`}>{description}</div>
            </div>
            <button
                type="button"
                role="switch"
                aria-checked={checked}
                aria-labelledby={`${id}-label`}
                aria-describedby={`${id}-desc`}
                className={`switch ${checked ? "switch--on" : ""}`}
                onClick={() => { if (!busy) onChange(!checked); }}
                disabled={disabled}
                aria-disabled={busy || undefined}
                aria-busy={busy || undefined}
            >
                <span className="switch__knob" />
            </button>
        </div>
    );
}
