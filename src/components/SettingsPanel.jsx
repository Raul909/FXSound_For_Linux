import React, { useEffect, useState, useCallback } from "react";
import { call } from "../tauri";
import { LANGUAGES, useT } from "../i18n";

/** An on/off switch with its label and explanation. */
function Option({ id, label, description, checked, onChange, disabled }) {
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

/**
 * App options: the interface language, the visualizer, running in the
 * background (#518), starting at login, drawing on the GPU, and quitting,
 * which closing the window may no longer do.
 *
 * Props:
 *   visualizer, onVisualizerChange(enabled) — whether the spectrum is drawn
 *   language, onLanguageChange(code)       — the interface language
 * (both live in App, which renders them).
 */
export default function SettingsPanel({ visualizer, onVisualizerChange, language, onLanguageChange }) {
    const t = useT();
    // { runInBackground, tray, autostart } from the backend; null until known.
    const [options, setOptions] = useState(null);
    const [error, setError] = useState(null);
    // One autostart change at a time: a second click waits for the first.
    const [autostartBusy, setAutostartBusy] = useState(false);

    useEffect(() => {
        let cancelled = false;
        call("get_app_options")
            .then((o) => { if (!cancelled) setOptions(o); })
            .catch(() => { if (!cancelled) setOptions({ runInBackground: false, tray: false, autostart: false }); });
        return () => { cancelled = true; };
    }, []);

    const setRunInBackground = useCallback((enabled) => {
        setOptions((o) => ({ ...o, runInBackground: enabled }));
        call("set_run_in_background", { enabled }).catch(console.error);
    }, []);

    const setAutostart = useCallback((enabled) => {
        setError(null);
        setAutostartBusy(true);
        setOptions((o) => ({ ...o, autostart: enabled }));
        call("set_autostart", { enabled })
            .then((actual) => setOptions((o) => ({ ...o, autostart: actual })))
            .catch((err) => {
                setOptions((o) => ({ ...o, autostart: !enabled }));
                setError(t("changeFailed", { error: err }));
            })
            .finally(() => setAutostartBusy(false));
    }, [t]);

    const setGpu = useCallback((enabled) => {
        setOptions((o) => ({ ...o, gpu: enabled, gpuFailed: false }));
        call("set_gpu_rendering", { enabled }).catch(console.error);
    }, []);

    const reopenHint = options?.tray ? t("reopenTray") : t("reopenMenu");
    // Why the GPU option is in the state it is, after its description.
    const gpuNote = !options ? ""
        : options.gpuEnv ? t("gpuEnv")
            : options.gpuFailed ? t("gpuFailed")
                : options.gpu !== options.gpuInUse ? t("gpuRestart") : "";

    return (
        <div id="panel-settings" role="tabpanel" aria-labelledby="tab-settings" className="settings-panel">
            <div className="option">
                <div className="option__text">
                    <div className="option__label" id="opt-language-label">{t("language")}</div>
                    <div className="option__desc" id="opt-language-desc">{t("languageDesc")}</div>
                </div>
                <div className="dropdown__wrapper option__select">
                    <select
                        className="dropdown__select"
                        value={language}
                        onChange={(e) => onLanguageChange(e.target.value)}
                        aria-labelledby="opt-language-label"
                        aria-describedby="opt-language-desc"
                    >
                        {LANGUAGES.map(({ code, name }) => (
                            <option key={code} value={code} lang={code}>{name}</option>
                        ))}
                    </select>
                    <svg aria-hidden="true" className="dropdown__arrow" width="10" height="6" viewBox="0 0 10 6">
                        <path d="M0 0l5 6 5-6z" fill="#e63462" />
                    </svg>
                </div>
            </div>
            <Option
                id="opt-visualizer"
                label={t("visualizer")}
                description={t("visualizerDesc")}
                checked={visualizer}
                onChange={onVisualizerChange}
            />
            <Option
                id="opt-background"
                label={t("runInBackground")}
                description={`${t("runInBackgroundDesc")} ${reopenHint}`}
                checked={!!options?.runInBackground}
                onChange={setRunInBackground}
                disabled={!options}
            />
            <Option
                id="opt-autostart"
                label={t("autostart")}
                description={t("autostartDesc")}
                checked={!!options?.autostart}
                onChange={setAutostart}
                disabled={!options || autostartBusy}
            />
            <Option
                id="opt-gpu"
                label={t("gpu")}
                description={gpuNote ? `${t("gpuDesc")} ${gpuNote}` : t("gpuDesc")}
                checked={options?.gpuEnv ? !!options.gpuInUse : !!options?.gpu}
                onChange={setGpu}
                disabled={!options || options.gpuEnv}
            />
            {error && <p className="settings-panel__error" role="alert">{error}</p>}
            <div className="settings-panel__footer">
                <span className="option__desc">{t("quitDesc")}</span>
                <button type="button" className="quit-btn" onClick={() => call("quit").catch(console.error)}>
                    {t("quit")}
                </button>
            </div>
        </div>
    );
}
