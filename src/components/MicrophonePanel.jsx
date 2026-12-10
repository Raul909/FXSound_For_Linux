import React, { useCallback, useEffect, useRef, useState } from "react";
import { call, subscribe } from "../tauri";
import { useT } from "../i18n";
import Option from "./Option";

const MODES = ["off", "light", "standard", "isolation"];

/** A level meter from -60 to 0 dBFS. */
function Meter({ label, db }) {
    const width = Math.max(0, Math.min(100, ((db + 60) / 60) * 100));
    return (
        <div className="meter">
            <span className="meter__label">{label}</span>
            <div className="meter__track">
                <div className="meter__fill" style={{ width: `${width}%` }} />
            </div>
        </div>
    );
}

/**
 * The microphone: a cleaned-up "FXSound Microphone" for calls and
 * recordings (mic.rs, voice.rs). Off until switched on.
 *
 * The meters poll the backend only while this tab is open, the microphone is
 * running and the window is visible: three numbers, ten times a second.
 */
export default function MicrophonePanel() {
    const t = useT();
    // { enabled, mode, auto_gain, monitor, status: { state, message, hint, devices, input } | null }
    const [mic, setMic] = useState(null);
    const [levels, setLevels] = useState({ input: -90, output: -90, voice: 0 });
    const [busy, setBusy] = useState(false);

    useEffect(() => {
        let cancelled = false;
        call("get_mic").then((m) => { if (!cancelled) setMic(m); }).catch(() => {});
        const stop = subscribe("mic-status", (status) => setMic((m) => (m ? { ...m, status } : m)));
        return () => {
            cancelled = true;
            stop();
        };
    }, []);

    const running = Boolean(mic?.enabled && mic?.status?.state === "running");
    useEffect(() => {
        if (!running) return undefined;
        let timer = 0;
        let stopped = false;
        const tick = () => {
            if (stopped) return;
            if (!document.hidden) call("get_mic_levels").then(setLevels).catch(() => {});
            timer = setTimeout(tick, 100);
        };
        tick();
        return () => {
            stopped = true;
            clearTimeout(timer);
        };
    }, [running]);

    // Only the answer to the latest request is shown: an older one arriving
    // late must not bring back an older state.
    const latest = useRef(0);
    const request = useCallback((command, args) => {
        const id = ++latest.current;
        return call(command, args).then((m) => { if (id === latest.current) setMic(m); });
    }, []);

    const update = useCallback((command, args) => {
        request(command, args).catch(console.error);
    }, [request]);

    const setEnabled = useCallback((enabled) => {
        setBusy(true);
        setMic((m) => ({ ...m, enabled, status: enabled ? m.status : null }));
        request("set_mic_enabled", { enabled })
            .catch(console.error)
            .finally(() => setBusy(false));
    }, [request]);

    if (!mic) return null;
    const status = mic.status;
    const devices = status?.devices ?? [];
    const off = !mic.enabled;

    return (
        <div id="panel-mic" role="tabpanel" aria-labelledby="tab-mic" className="mic-panel">
            <Option
                id="opt-mic"
                label={t("micProcess")}
                description={t("micProcessDesc")}
                checked={mic.enabled}
                onChange={setEnabled}
                disabled={busy}
            />
            {mic.problem && (
                <p className="mic-panel__error" role="alert">{t.backend(mic.problem)}</p>
            )}
            {mic.enabled && status?.state === "error" && (
                <p className="mic-panel__error" role="alert">
                    {t.backend(status.message)}
                    {status.hint ? ` ${t.backend(status.hint)}` : ""}
                </p>
            )}

            <div className={`mic-panel__body ${off ? "mic-panel__body--off" : ""}`}>
                <div className="option option--stack">
                    <div className="option__label" id="mic-mode-label">{t("micMode")}</div>
                    <div className="segmented" role="radiogroup" aria-labelledby="mic-mode-label">
                        {MODES.map((m) => (
                            <button
                                key={m}
                                type="button"
                                role="radio"
                                aria-checked={mic.mode === m}
                                className={`segmented__btn ${mic.mode === m ? "segmented__btn--on" : ""}`}
                                onClick={() => update("set_mic_mode", { mode: m })}
                                disabled={off || busy}
                            >
                                {t(`micMode.${m}`)}
                            </button>
                        ))}
                    </div>
                    <div className="option__desc">{t(`micModeDesc.${mic.mode}`)}</div>
                </div>

                <div className="option">
                    <div className="option__text">
                        <div className="option__label" id="mic-input-label">{t("micInput")}</div>
                    </div>
                    <div className="dropdown__wrapper option__select option__select--wide">
                        <select
                            className="dropdown__select"
                            value={status?.input ?? ""}
                            onChange={(e) => call("set_mic_input", { source: e.target.value || null }).catch(console.error)}
                            disabled={off || !devices.length}
                            aria-labelledby="mic-input-label"
                        >
                            {devices.length
                                ? devices.map((d) => <option key={d.name} value={d.name}>{d.description}</option>)
                                : <option value="">{off ? t("micOffDevice") : t("micNoDevice")}</option>}
                        </select>
                        <svg aria-hidden="true" className="dropdown__arrow" width="10" height="6" viewBox="0 0 10 6">
                            <path d="M0 0l5 6 5-6z" fill={off || !devices.length ? "#444" : "#8a8a96"} />
                        </svg>
                    </div>
                </div>

                <Option
                    id="opt-mic-agc"
                    label={t("micAutoGain")}
                    description={t("micAutoGainDesc")}
                    checked={mic.auto_gain}
                    onChange={(enabled) => update("set_mic_auto_gain", { enabled })}
                    disabled={off || busy}
                />
                <Option
                    id="opt-mic-monitor"
                    label={t("micMonitor")}
                    description={t("micMonitorDesc")}
                    checked={mic.monitor}
                    onChange={(enabled) => update("set_mic_monitor", { enabled })}
                    disabled={!running || busy}
                />

                <div className="meters" aria-hidden="true">
                    <Meter label={t("micIn")} db={running ? levels.input : -90} />
                    <Meter label={t("micOut")} db={running ? levels.output : -90} />
                    <span className={`meters__voice ${running && levels.voice > 0.5 ? "meters__voice--on" : ""}`}>
                        {t("micVoice")}
                    </span>
                </div>
            </div>
        </div>
    );
}
