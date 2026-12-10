import React from "react";

/** An on/off switch with its label and explanation. */
export default function Option({ id, label, description, checked, onChange, disabled }) {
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
                onClick={() => onChange(!checked)}
                disabled={disabled}
            >
                <span className="switch__knob" />
            </button>
        </div>
    );
}
