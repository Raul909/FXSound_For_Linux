import React, { useState, useEffect, useLayoutEffect, useCallback, useMemo } from "react";
import { call, subscribe } from "./tauri";
import { PRESETS, PRESET_EQ, PRESET_FX, INITIAL_PRESET } from "./constants";
import { DEFAULT_LANGUAGE, I18nContext, translator } from "./i18n";
import EffectsPanel from "./components/EffectsPanel";
import EqualizerPanel from "./components/EqualizerPanel";
import MicrophonePanel from "./components/MicrophonePanel";
import MovedNotice from "./components/MovedNotice";
import PowerButton from "./components/PowerButton";
import PresetMenu from "./components/PresetMenu";
import Select from "./components/Select";
import SettingsPanel from "./components/SettingsPanel";
import StatusBar from "./components/StatusBar";
import Tabs from "./components/Tabs";
import ThemeSwitch from "./components/ThemeSwitch";
import Visualizer from "./components/Visualizer";

// A built-in preset name. Checked as an own key, so one of your presets
// called "constructor" or "toString" is never mistaken for a built-in one.
const isBuiltIn = (name) => Object.prototype.hasOwnProperty.call(PRESET_EQ, name);

// Dark unless light was chosen: the setting is null until then.
const themeOf = (saved) => (saved === "light" ? "light" : "dark");

const TABS = [
    { id: "eq", label: "tabEq" },
    { id: "fx", label: "tabFx" },
    { id: "mic", label: "tabMic" },
    { id: "settings", label: "tabSettings" },
];

/** A label above a selector in the header. */
function Field({ labelId, label, children }) {
    return (
        <div className="dropdown">
            <div id={labelId} className="dropdown__label">{label}</div>
            <div className="dropdown__row">{children}</div>
        </div>
    );
}

/**
 * Root application component for FXSound.
 *
 * Manages the global state (power, preset, EQ values, effects, output device)
 * and renders the full UI: title bar, controls, visualizer, tabs, and content.
 *
 * The window can be closed while FXSound keeps running, and is then built
 * again from scratch, so all of this state is read back from the backend on
 * mount rather than kept here.
 */
export default function App() {
    const [powered, setPowered] = useState(true);
    const [preset, setPreset] = useState(INITIAL_PRESET);
    const [eq, setEq] = useState([...PRESET_EQ[INITIAL_PRESET]]);
    const [fx, setFx] = useState({ ...PRESET_FX[INITIAL_PRESET] });
    // Presets the user saved or imported: [{ name, eq, effects }].
    const [customPresets, setCustomPresets] = useState([]);
    // Live routing state from the backend: { state, message, devices, output }.
    // Devices are real sinks ({ name, description }) — never invented ones.
    const [audio, setAudio] = useState({ state: "starting", message: null, hint: null, devices: [], output: null });
    const [tab, setTab] = useState("eq");
    const [visualizer, setVisualizer] = useState(true);
    const [language, setLanguage] = useState(DEFAULT_LANGUAGE);
    const t = useMemo(() => translator(language), [language]);
    // The backend has put the saved theme on the page before it was drawn.
    const [theme, setTheme] = useState(() => themeOf(document.documentElement.dataset.theme));
    useLayoutEffect(() => {
        document.documentElement.dataset.theme = theme;
    }, [theme]);

    /**
     * Bring the controls in line with settings the backend has already applied
     * to the engine: the saved session at launch, or an imported file.
     */
    const showSettings = useCallback((saved) => {
        const mine = saved.custom_presets || [];
        const known = saved.preset === "Custom" || isBuiltIn(saved.preset) || mine.some((p) => p.name === saved.preset);
        setCustomPresets(mine);
        setPowered(saved.powered);
        setPreset(known ? saved.preset : "Custom");
        setEq([...saved.eq]);
        setFx({ ...PRESET_FX.Flat, ...saved.effects });
        setVisualizer(saved.visualizer !== false);
        setLanguage(translator(saved.language).language);
        setTheme(themeOf(saved.theme));
    }, []);

    // Restore the last session. The backend has already applied these values to
    // the engine before any audio flowed; this only brings the controls in line.
    // On first launch there is nothing saved, so apply the default preset.
    useEffect(() => {
        let cancelled = false;
        call("get_settings")
            .then((saved) => {
                if (cancelled) return;
                if (saved) {
                    showSettings(saved);
                } else {
                    call("apply_preset_state", {
                        eqBands: PRESET_EQ[INITIAL_PRESET],
                        effects: PRESET_FX[INITIAL_PRESET],
                        preset: INITIAL_PRESET,
                    }).catch(console.error);
                }
            })
            .catch((err) => console.warn("Could not load settings:", err));
        return () => {
            cancelled = true;
        };
    }, [showSettings]);

    // Follow the audio routing: output devices appear and disappear as they are
    // plugged in, and the backend reports problems instead of hanging.
    useEffect(() => {
        let cancelled = false;
        call("get_audio_status")
            .then((status) => {
                if (!cancelled && status) setAudio(status);
            })
            .catch(() => {});
        const stop = subscribe("audio-status", (status) => setAudio(status));
        return () => {
            cancelled = true;
            stop();
        };
    }, []);

    // Tell the backend the window is drawing, a few seconds in. Until then a
    // window started on the GPU counts as failed if FXSound dies, and the next
    // launch goes back to software (graphics.rs). Two animation frames make
    // sure frames are really reaching the screen, not only that the page ran.
    useEffect(() => {
        let raf = 0;
        const timer = setTimeout(() => {
            raf = requestAnimationFrame(() => {
                raf = requestAnimationFrame(() => call("ui_ready").catch(() => {}));
            });
        }, 3000);
        return () => {
            clearTimeout(timer);
            cancelAnimationFrame(raf);
        };
    }, []);

    // Power can also be switched from the tray icon's menu.
    useEffect(() => subscribe("power-changed", (enabled) => setPowered(enabled)), []);

    // ---------- Preset & Power Logic ----------

    /**
     * Apply a named preset — updates EQ bands, effects, and sends
     * each value to the Rust backend.
     */
    const applyPreset = useCallback((name) => {
        const mine = customPresets.find((p) => p.name === name);
        const eqBands = isBuiltIn(name) ? PRESET_EQ[name] : mine?.eq;
        const effects = isBuiltIn(name) ? PRESET_FX[name] : (mine && { ...PRESET_FX.Flat, ...mine.effects });
        if (!eqBands || !effects) return;

        setPreset(name);
        setEq([...eqBands]);
        setFx({ ...effects });

        // Send all EQ band values and effect values to backend in one batch
        call("apply_preset_state", { eqBands, effects, preset: name }).catch(console.error);
    }, [customPresets]);

    /**
     * Toggle processing. Off is a bypass: audio keeps playing, unprocessed.
     * Sent from the click itself rather than from an effect on `powered`, which
     * fired on mount and would overwrite a saved "off" with the initial "on".
     */
    const togglePower = useCallback(() => {
        const next = !powered;
        setPowered(next);
        call("set_power", { enabled: next }).catch(console.error);
    }, [powered]);

    /**
     * Update a single EQ band — called when the user drags an EQ slider.
     * Marks the preset as "Custom" since it no longer matches any named preset.
     */
    const updateEQBand = useCallback((index, value) => {
        setEq((prev) => {
            const newEq = [...prev];
            newEq[index] = value;
            return newEq;
        });
        setPreset("Custom");
        call("set_eq_band", { band: index, gain: value }).catch(console.error);
    }, []);

    /**
     * Update a single effect — called when the user drags an effect slider.
     * Marks the preset as "Custom".
     */
    const updateEffect = useCallback((key, value) => {
        setFx((prev) => ({ ...prev, [key]: value }));
        setPreset("Custom");
        call("set_effect", { effect: key, value }).catch(console.error);
    }, []);

    /**
     * Play to a different output device. The backend moves FXSound's output
     * there and remembers the choice for next time.
     */
    const changeDevice = useCallback((sinkName) => {
        setAudio((prev) => ({ ...prev, output: sinkName }));
        call("set_output_device", { sink: sinkName || null }).catch(console.error);
    }, []);

    /** Show or hide the spectrum (Settings tab); remembered by the backend. */
    const changeVisualizer = useCallback((enabled) => {
        setVisualizer(enabled);
        call("set_visualizer", { enabled }).catch(console.error);
    }, []);

    /** Switch the interface language (Settings tab); the tray follows. */
    const changeLanguage = useCallback((code) => {
        setLanguage(code);
        call("set_language", { language: code }).catch(console.error);
    }, []);

    /** Switch between the dark and the light theme; remembered by the backend. */
    const changeTheme = useCallback((next) => {
        setTheme(next);
        call("set_theme", { theme: next }).catch(console.error);
    }, []);

    // ---------- Render ----------

    // The sound controls do nothing while bypassed; the microphone and the
    // settings don't depend on it.
    const isSoundTab = tab === "eq" || tab === "fx";
    const contentClass = isSoundTab ? "" : "content--settings";
    const offClass = isSoundTab && !powered ? "content--off" : "";

    return (
        <I18nContext.Provider value={t}>
            <div className="app-container" lang={t.language}>
                <div className="app-window">
                    <div className="header">
                        <div className="header__left">
                            <PowerButton powered={powered} onToggle={togglePower} />
                            <span className="header__brand">
                                <span className="header__brand-fx">FX</span>SOUND
                            </span>
                        </div>
                        <div className="header__dropdowns">
                            <Field labelId="preset-label" label={t("preset")}>
                                {/* Like the sliders, presets only apply while processing is on. */}
                                <Select
                                    value={preset}
                                    onChange={(e) => applyPreset(e.target.value)}
                                    disabled={!powered}
                                    title={powered ? undefined : t("powerOnToAdjust")}
                                    aria-labelledby="preset-label"
                                >
                                    {/* Stored by their English name; only the label is translated. */}
                                    {PRESETS.map((name) => (
                                        <option key={name} value={name}>{t(`preset.${name}`)}</option>
                                    ))}
                                    {/* Only once a slider has been moved off a named preset. */}
                                    {preset === "Custom" && <option value="Custom">{t("preset.Custom")}</option>}
                                    {customPresets.length > 0 && (
                                        <optgroup label={t("yourPresets")}>
                                            {customPresets.map(({ name }) => (
                                                <option key={name} value={name}>{name}</option>
                                            ))}
                                        </optgroup>
                                    )}
                                </Select>
                                <PresetMenu
                                    preset={preset}
                                    eq={eq}
                                    fx={fx}
                                    customPresets={customPresets}
                                    onSettings={showSettings}
                                />
                            </Field>
                            <Field labelId="output-label" label={t("outputDevice")}>
                                {/* Not tied to power: audio flows through FXSound when bypassed too.
                                    Devices are chosen by their PulseAudio name. */}
                                <Select
                                    value={audio.output ?? ""}
                                    onChange={(e) => changeDevice(e.target.value)}
                                    disabled={!audio.devices.length}
                                    aria-labelledby="output-label"
                                >
                                    {audio.devices.length
                                        ? audio.devices.map((d) => <option key={d.name} value={d.name}>{d.description}</option>)
                                        : <option value="">{audio.state === "starting" ? t("detecting") : t("noOutputDevice")}</option>}
                                </Select>
                            </Field>
                            <ThemeSwitch theme={theme} onChange={changeTheme} />
                        </div>
                        <MovedNotice />
                    </div>

                    {/* An error the user must act on takes the visualizer's place: no
                        audio flows through FXSound then, and the window keeps its size. */}
                    {audio.state === "error" && audio.hint
                        ? <p className="notice" role="alert">{t.backend(audio.hint)}</p>
                        : <Visualizer powered={powered} enabled={visualizer} theme={theme} />}

                    <Tabs tabs={TABS} active={tab} onSelect={setTab} />
                    <div className={`content ${contentClass} ${offClass}`}>
                        {tab === "eq" && <EqualizerPanel eq={eq} onChange={updateEQBand} disabled={!powered} />}
                        {tab === "fx" && <EffectsPanel fx={fx} onChange={updateEffect} disabled={!powered} />}
                        {tab === "mic" && <MicrophonePanel />}
                        {tab === "settings" && (
                            <SettingsPanel
                                visualizer={visualizer}
                                onVisualizerChange={changeVisualizer}
                                language={language}
                                onLanguageChange={changeLanguage}
                                onImported={showSettings}
                            />
                        )}
                    </div>

                    {/* Built-in names are translated; your own presets keep theirs. */}
                    <StatusBar
                        audio={audio}
                        powered={powered}
                        presetName={isBuiltIn(preset) || preset === "Custom" ? t(`preset.${preset}`) : preset}
                    />
                </div>
            </div>
        </I18nContext.Provider>
    );
}
