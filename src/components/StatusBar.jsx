import React from "react";
import { APP_VERSION } from "../constants";
import { useT } from "../i18n";

/** What Tonelynx is doing: a key in i18n.js, and the colour it is shown in. */
function statusOf(audio, powered) {
    if (audio.state === "error") return { label: "statusOffline", colour: "error" };
    if (audio.state === "starting") return { label: "statusStarting" };
    if (powered) return { label: "statusActive", colour: "active" };
    return { label: "statusBypassed" };
}

/** The output device in use, or why there is none. */
function describeOutput(audio, t) {
    if (audio.state === "error") return t.backend(audio.message) || t("audioUnavailable");
    const device = audio.devices.find((d) => d.name === audio.output);
    if (device?.description) return `${device.description} · 48kHz`;
    return audio.state === "starting" ? t("connecting") : t("noOutputDevice");
}

/**
 * The line at the bottom of the window.
 *
 * Props:
 *   audio      — the routing state from the backend (see App)
 *   powered    — processing on, or bypassed
 *   presetName — the preset in use, as shown to the user
 */
export default function StatusBar({ audio, powered, presetName }) {
    const t = useT();
    const { label, colour } = statusOf(audio, powered);
    const output = describeOutput(audio, t);
    return (
        <div className="status-bar" role="status">
            <div className="status-bar__indicator">
                <div className={`status-bar__dot ${colour ? `status-bar__dot--${colour}` : ""}`} />
                <span className={`status-bar__text ${colour ? `status-bar__text--${colour}` : ""}`}>
                    {t(label)}
                </span>
            </div>
            <span className="status-bar__info" title={output}>{output}</span>
            <span className="status-bar__preset">
                {presetName}
                <span className="status-bar__version">v{APP_VERSION}</span>
            </span>
        </div>
    );
}
