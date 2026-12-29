import React, { useState, useEffect, useLayoutEffect, useCallback, useMemo } from "react";
import { call, subscribe } from "./tauri";

import { PRESETS, PRESET_EQ, PRESET_FX, EQ_BANDS, INITIAL_PRESET, APP_VERSION } from "./constants";
import EQBand from "./components/EQBand";
import EffectSlider from "./components/EffectSlider";
import Visualizer from "./components/Visualizer";
import SettingsPanel from "./components/SettingsPanel";
import PresetMenu from "./components/PresetMenu";
import ThemeSwitch from "./components/ThemeSwitch";
import MicrophonePanel from "./components/MicrophonePanel";
import { DEFAULT_LANGUAGE, I18nContext, translator } from "./i18n";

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

// Helper wrappers to give stable references via useCallback at the child level
// Wrapped in React.memo to prevent unnecessary re-renders when other App state changes
const EQBandWrapper = React.memo(function EQBandWrapper({ freq, index, value, updateEQBand, disabled }) {
  const handleChange = useCallback((val) => updateEQBand(index, val), [index, updateEQBand]);
  return <EQBand freq={freq} value={value} onChange={handleChange} disabled={disabled} />;
});

const EffectSliderWrapper = React.memo(function EffectSliderWrapper({ label, effectKey, value, updateEffect, disabled }) {
  const handleChange = useCallback((val) => updateEffect(effectKey, val), [effectKey, updateEffect]);
  return <EffectSlider label={label} value={value} onChange={handleChange} disabled={disabled} />;
});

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

  // ---------- Dropdown Data ----------

  // Configuration for the two dropdown selectors (preset + output device).
  // Options are {value, label} pairs: sinks are selected by their PulseAudio
  // name but displayed by their human-readable description.
  const dropdowns = useMemo(() => [
    {
      id: "PRESET",
      label: t("preset"),
      value: preset,
      // Presets are stored by their English name; only the label is translated.
      options: [
        ...PRESETS.map((name) => ({ value: name, label: t(`preset.${name}`) })),
        // Shown only once the user has moved a slider off a named preset.
        ...(preset === "Custom" ? [{ value: "Custom", label: t("preset.Custom") }] : []),
        // Saved and imported presets keep the name they were given.
        ...(customPresets.length
          ? [{ group: t("yourPresets"), options: customPresets.map((p) => ({ value: p.name, label: p.name })) }]
          : []),
      ],
      onChange: applyPreset,
      // Like the sliders, presets only apply while processing is on.
      disabled: !powered,
    },
    {
      id: "OUTPUT-DEVICE",
      label: t("outputDevice"),
      value: audio.output ?? "",
      options: audio.devices.length
        ? audio.devices.map((d) => ({ value: d.name, label: d.description }))
        : [{ value: "", label: audio.state === "starting" ? t("detecting") : t("noOutputDevice") }],
      onChange: changeDevice,
      // Audio still flows through FXSound when bypassed, so the device can
      // always be changed.
      disabled: !audio.devices.length,
    },
  ], [preset, powered, audio, customPresets, applyPreset, changeDevice, t]);

  // Effect sliders: their keys in PRESET_FX, labelled in the current language
  const effectSliders = useMemo(
    () => ["fidelity", "ambiance", "dynamic", "surround", "bass"].map((key) => ({ key, label: t(`fx.${key}`) })),
    [t],
  );

  // What the status bar reports: the device in use, or why there is none.
  const statusInfo = useMemo(() => {
    if (audio.state === "error") return t.backend(audio.message) || t("audioUnavailable");
    const name = audio.devices.find((d) => d.name === audio.output)?.description;
    if (!name) return audio.state === "starting" ? t("connecting") : t("noOutputDevice");
    return `${name} · 48kHz`;
  }, [audio, t]);

  const statusLabel =
    audio.state === "error" ? t("statusOffline")
      : audio.state === "starting" ? t("statusStarting")
        : powered ? t("statusActive") : t("statusBypassed");
  const statusMod =
    audio.state === "error" ? "error"
      : audio.state === "running" && powered ? "active" : null;

  // The sound controls do nothing while bypassed; the microphone and the
  // settings don't depend on it.
  const isSoundTab = tab === "eq" || tab === "fx";

  // ---------- Render ----------

  return (
    <I18nContext.Provider value={t}>
    <div className="app-container" lang={t.language}>
      <div className="app-window">

        {/* ---- Header: Brand + Power Button + Dropdowns ---- */}
        <div className="header">
          <div className="header__left">
            <button
              className={`power-btn ${powered ? "power-btn--on" : "power-btn--off"}`}
              onClick={togglePower}
              aria-label={t("togglePower")}
              title={powered ? t("powerOff") : t("powerOn")}
              aria-pressed={powered}
            >
              <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24">
                <path d="M13 3h-2v10h2V3zm4.83 2.17l-1.42 1.42C17.99 7.86 19 9.81 19 12c0 3.87-3.13 7-7 7s-7-3.13-7-7c0-2.19 1.01-4.14 2.58-5.42L6.17 5.17C4.23 6.82 3 9.26 3 12c0 4.97 4.03 9 9 9s9-4.03 9-9c0-2.74-1.23-5.18-3.17-6.83z" />
              </svg>
            </button>
            <span className="header__brand">
              <span className="header__brand-fx">FX</span>SOUND
            </span>
          </div>

          <div className="header__dropdowns">
            {dropdowns.map(({ id, label, value: val, options, onChange, disabled }) => (
              <div key={id} className="dropdown">
                <div id={`dropdown-label-${id}`} className="dropdown__label">{label}</div>
                <div className="dropdown__row">
                  <div className="dropdown__wrapper">
                    <select
                      value={val}
                      onChange={(e) => onChange(e.target.value)}
                      disabled={disabled}
                      className="dropdown__select"
                      title={disabled && !powered ? t("powerOnToAdjust") : undefined}
                      aria-labelledby={`dropdown-label-${id}`}
                    >
                      {options.map((opt) => (opt.group
                        ? (
                          <optgroup key={opt.group} label={opt.group}>
                            {opt.options.map((o) => <option key={o.value} value={o.value}>{o.label}</option>)}
                          </optgroup>
                        )
                        : <option key={opt.value} value={opt.value}>{opt.label}</option>
                      ))}
                    </select>
                    <svg aria-hidden="true" className="dropdown__arrow" width="10" height="6" viewBox="0 0 10 6">
                      <path d="M0 0l5 6 5-6z" />
                    </svg>
                  </div>
                  {id === "PRESET" && (
                    <PresetMenu
                      preset={preset}
                      eq={eq}
                      fx={fx}
                      customPresets={customPresets}
                      onSettings={showSettings}
                    />
                  )}
                </div>
              </div>
            ))}
            <ThemeSwitch theme={theme} onChange={changeTheme} />
          </div>
        </div>

        {/* ---- Visualizer ---- */}
        {/* An error the user must act on takes the visualizer's place: no
            audio flows through FXSound then, and the window keeps its size. */}
        {audio.state === "error" && audio.hint
          ? <p className="notice" role="alert">{t.backend(audio.hint)}</p>
          : <Visualizer powered={powered} enabled={visualizer} theme={theme} />}

        {/* ---- Tab Buttons ---- */}
        <div className="tabs" role="tablist" aria-label={t("tabsLabel")}>
          {TABS.map(({ id, label }) => (
            <button
              key={id}
              id={`tab-${id}`}
              role="tab"
              aria-selected={tab === id}
              aria-controls={`panel-${id}`}
              tabIndex={tab === id ? 0 : -1}
              onKeyDown={(e) => {
                if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
                  e.preventDefault();
                  const step = e.key === "ArrowRight" ? 1 : -1;
                  const index = TABS.findIndex((t) => t.id === tab);
                  const newTab = TABS[(index + step + TABS.length) % TABS.length].id;
                  setTab(newTab);
                  document.getElementById(`tab-${newTab}`)?.focus();
                }
              }}
              className={`tabs__btn ${tab === id ? "tabs__btn--active" : ""}`}
              onClick={() => setTab(id)}
            >
              {t(label)}
            </button>
          ))}
        </div>

        {/* ---- Tab Content ---- */}
        <div className={`content ${isSoundTab ? "" : "content--settings"} ${isSoundTab && !powered ? "content--off" : ""}`}>
          {/* Equalizer Tab */}
          {tab === "eq" && (
            <div id="panel-eq" role="tabpanel" aria-labelledby="tab-eq">
              <div className="eq-panel">
                {EQ_BANDS.map((freq, index) => (
                  <EQBandWrapper
                    key={freq}
                    freq={freq}
                    index={index}
                    value={eq[index]}
                    updateEQBand={updateEQBand}
                    disabled={!powered}
                  />
                ))}
              </div>
              <div className="eq-footer">
                <span className="eq-footer__label">-12 dB</span>
                <span className="eq-footer__title">{t("eqTitle")}</span>
                <span className="eq-footer__label">+12 dB</span>
              </div>
            </div>
          )}

          {/* Effects Tab */}
          {tab === "fx" && (
            <div id="panel-fx" role="tabpanel" aria-labelledby="tab-fx" className="fx-panel">
              {effectSliders.map(({ label, key }) => (
                <EffectSliderWrapper
                  key={key}
                  label={label}
                  effectKey={key}
                  value={fx[key]}
                  updateEffect={updateEffect}
                  disabled={!powered}
                />
              ))}
            </div>
          )}

          {/* Microphone Tab */}
          {tab === "mic" && <MicrophonePanel />}

          {/* Settings Tab */}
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

        {/* ---- Status Bar ---- */}
        <div className="status-bar" role="status">
          <div className="status-bar__indicator">
            <div className={`status-bar__dot ${statusMod ? `status-bar__dot--${statusMod}` : ""}`} />
            <span className={`status-bar__text ${statusMod ? `status-bar__text--${statusMod}` : ""}`}>
              {statusLabel}
            </span>
          </div>
          <span className="status-bar__info" title={statusInfo}>{statusInfo}</span>
          <span className="status-bar__preset">
            {/* Built-in names are translated; your own presets keep theirs. */}
            {isBuiltIn(preset) || preset === "Custom" ? t(`preset.${preset}`) : preset}
            <span className="status-bar__version">v{APP_VERSION}</span>
          </span>
        </div>

      </div>
    </div>
    </I18nContext.Provider>
  );
}
