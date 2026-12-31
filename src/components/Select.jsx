import React from "react";

/**
 * A drop-down list with Tonelynx's own arrow. `className` goes to the box
 * around it; everything else is passed on to the `<select>`.
 */
export default function Select({ className = "", children, ...select }) {
    return (
        <div className={`dropdown__wrapper ${className}`}>
            <select className="dropdown__select" {...select}>{children}</select>
            <svg aria-hidden="true" className="dropdown__arrow" width="10" height="6" viewBox="0 0 10 6">
                <path d="M0 0l5 6 5-6z" />
            </svg>
        </div>
    );
}
