import React from "react";
import { useT } from "../i18n";

/**
 * Switches between the dark and the light theme: moon on the left, sun on the
 * right, the knob on the one in use.
 *
 * Props:
 *   theme           — "dark" or "light"
 *   onChange(theme) — called with the other one
 */
export default function ThemeSwitch({ theme, onChange }) {
    const t = useT();
    const light = theme === "light";
    return (
        <button
            type="button"
            role="switch"
            aria-checked={light}
            aria-label={t("lightTheme")}
            title={light ? t("useDarkTheme") : t("useLightTheme")}
            className="theme-switch"
            onClick={() => onChange(light ? "dark" : "light")}
        >
            <span className="theme-switch__knob" />
            <svg aria-hidden="true" className="theme-switch__icon theme-switch__icon--moon" viewBox="0 0 10 10">
                <path d="M4 .8A4.3 4.3 0 1 0 9.2 6 3.7 3.7 0 0 1 4 .8z" stroke="none" />
            </svg>
            <svg aria-hidden="true" className="theme-switch__icon theme-switch__icon--sun" viewBox="0 0 10 10">
                <circle cx="5" cy="5" r="2" stroke="none" />
                <path
                    d="M5 .6v1.1M5 8.3v1.1M.6 5h1.1M8.3 5h1.1M1.9 1.9l.8.8M7.3 7.3l.8.8M1.9 8.1l.8-.8M7.3 2.7l.8-.8"
                    fill="none"
                    strokeWidth="1"
                    strokeLinecap="round"
                />
            </svg>
        </button>
    );
}
