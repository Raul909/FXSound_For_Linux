import React, { useState, useRef, useEffect, useCallback } from "react";
import { call } from "../tauri";
import { useT } from "../i18n";
import { shareLink } from "../share";

/**
 * The "⋯" menu beside the preset selector: save the current sound as one of
 * your presets, import or export a preset file, copy a share link, or delete
 * the preset in use. Files are picked in native dialogs opened by the backend.
 *
 * Nothing here runs until the menu is used: no timers, no polling.
 *
 * Props:
 *   preset, eq, fx    — the sound in use
 *   customPresets     — the user's presets ({ name, eq, effects })
 *   onSettings        — called with the settings the backend returns
 */
export default function PresetMenu({ preset, eq, fx, customPresets, onSettings }) {
    const t = useT();
    const [open, setOpen] = useState(false);
    // "menu" | "save" (asking for a name) | "link" (clipboard unavailable)
    const [mode, setMode] = useState("menu");
    const [name, setName] = useState("");
    const [notice, setNotice] = useState(null);
    const [busy, setBusy] = useState(false);
    const rootRef = useRef(null);
    const buttonRef = useRef(null);
    const panelRef = useRef(null);

    const isMine = customPresets.some((p) => p.name === preset);
    const shareName = preset === "Custom" ? t("preset.Custom") : (isMine ? preset : t(`preset.${preset}`));

    const close = useCallback((refocus = true) => {
        setOpen(false);
        setMode("menu");
        setNotice(null);
        if (refocus) buttonRef.current?.focus();
    }, []);

    // Close on Escape or a click outside.
    useEffect(() => {
        if (!open) return undefined;
        const onDown = (e) => {
            if (!rootRef.current?.contains(e.target)) close(false);
        };
        const onKey = (e) => {
            if (e.key === "Escape") close();
        };
        document.addEventListener("mousedown", onDown);
        document.addEventListener("keydown", onKey);
        return () => {
            document.removeEventListener("mousedown", onDown);
            document.removeEventListener("keydown", onKey);
        };
    }, [open, close]);

    // Focus the first item when the menu opens.
    useEffect(() => {
        if (open && mode === "menu") panelRef.current?.querySelector("[role=menuitem]")?.focus();
    }, [open, mode]);

    // Up and down arrows move between items.
    const onPanelKey = useCallback((e) => {
        if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
        const items = [...(panelRef.current?.querySelectorAll("[role=menuitem]:not(:disabled)") ?? [])];
        if (!items.length) return;
        e.preventDefault();
        const i = items.indexOf(document.activeElement);
        const next = e.key === "ArrowDown" ? (i + 1) % items.length : (i - 1 + items.length) % items.length;
        items[next].focus();
    }, []);

    const fail = useCallback(
        (err) => setNotice({
            kind: "error",
            text: String(err).startsWith("error.") ? t(String(err)) : t("changeFailed", { error: err }),
        }),
        [t],
    );
    const dialog = useCallback((title) => ({ title: t(title), filter: t("presetFilter") }), [t]);

    const startSave = useCallback(() => {
        setName(isMine ? preset : "");
        setNotice(null);
        setMode("save");
    }, [isMine, preset]);

    const save = useCallback((e) => {
        e.preventDefault();
        call("save_preset", { name })
            .then((settings) => {
                onSettings(settings);
                setMode("menu");
                setNotice({ kind: "ok", text: t("presetSaved", { name: settings.preset }) });
            })
            .catch(fail);
    }, [name, onSettings, t, fail]);

    const importPreset = useCallback(() => {
        setBusy(true);
        setNotice(null);
        call("import_preset", dialog("importPresetTitle"))
            .then((settings) => {
                if (!settings) return;
                onSettings(settings);
                setNotice({ kind: "ok", text: t("presetImported", { name: settings.preset }) });
            })
            .catch(fail)
            .finally(() => setBusy(false));
    }, [dialog, onSettings, t, fail]);

    const exportPreset = useCallback(() => {
        setBusy(true);
        setNotice(null);
        call("export_preset", dialog("exportPresetTitle"))
            .then((saved) => {
                if (saved) setNotice({ kind: "ok", text: t("presetExported") });
            })
            .catch(fail)
            .finally(() => setBusy(false));
    }, [dialog, t, fail]);

    const link = shareLink(shareName, eq, fx);
    const copyLink = useCallback(() => {
        setNotice(null);
        const clip = navigator.clipboard;
        if (!clip) {
            setMode("link");
            return;
        }
        clip.writeText(link)
            .then(() => setNotice({ kind: "ok", text: t("linkCopied") }))
            .catch(() => setMode("link"));
    }, [link, t]);

    const deletePreset = useCallback(() => {
        setNotice(null);
        call("delete_preset", { name: preset })
            .then((settings) => onSettings(settings))
            .catch(fail);
    }, [preset, onSettings, fail]);

    return (
        <div className="preset-menu" ref={rootRef}>
            <button
                ref={buttonRef}
                type="button"
                className="preset-menu__button"
                aria-haspopup="menu"
                aria-expanded={open}
                aria-label={t("presetMenu")}
                title={t("presetMenu")}
                onClick={() => (open ? close() : setOpen(true))}
            >
                <svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14" fill="currentColor">
                    <circle cx="2.5" cy="7" r="1.4" />
                    <circle cx="7" cy="7" r="1.4" />
                    <circle cx="11.5" cy="7" r="1.4" />
                </svg>
            </button>

            {open && (
                <div className="preset-menu__panel" ref={panelRef} onKeyDown={onPanelKey}>
                    {mode === "save" && (
                        <form className="preset-menu__form" onSubmit={save}>
                            <label htmlFor="preset-name">{t("presetName")}</label>
                            <input
                                id="preset-name"
                                autoFocus
                                maxLength={64}
                                value={name}
                                onChange={(e) => setName(e.target.value)}
                            />
                            <div className="preset-menu__actions">
                                <button type="button" className="preset-menu__small" onClick={() => setMode("menu")}>{t("cancel")}</button>
                                <button type="submit" className="preset-menu__small preset-menu__small--primary" disabled={!name.trim()}>{t("save")}</button>
                            </div>
                        </form>
                    )}

                    {mode === "link" && (
                        <div className="preset-menu__form">
                            <label htmlFor="preset-link">{t("copyThisLink")}</label>
                            <input id="preset-link" readOnly autoFocus value={link} onFocus={(e) => e.target.select()} />
                        </div>
                    )}

                    {mode === "menu" && (
                        <div role="menu" aria-label={t("presetMenu")}>
                            <button type="button" role="menuitem" className="preset-menu__item" onClick={startSave}>{t("savePreset")}</button>
                            <button type="button" role="menuitem" className="preset-menu__item" onClick={importPreset} disabled={busy}>{t("importPreset")}</button>
                            <button type="button" role="menuitem" className="preset-menu__item" onClick={exportPreset} disabled={busy}>{t("exportPreset")}</button>
                            <button type="button" role="menuitem" className="preset-menu__item" onClick={copyLink}>{t("copyLink")}</button>
                            {isMine && (
                                <button type="button" role="menuitem" className="preset-menu__item preset-menu__item--danger" onClick={deletePreset}>
                                    {t("deletePreset", { name: preset })}
                                </button>
                            )}
                        </div>
                    )}

                    {notice && (
                        <p className={`preset-menu__notice preset-menu__notice--${notice.kind}`} role={notice.kind === "error" ? "alert" : "status"}>
                            {notice.text}
                        </p>
                    )}
                    <p className="preset-menu__hint">{t("eqLabHint")}</p>
                </div>
            )}
        </div>
    );
}
