import React, { useCallback, useRef, useState } from "react";
import { call } from "../tauri";
import { useT } from "../i18n";

/** A terminal command, with a button that copies it. */
function Command({ text }) {
    const t = useT();
    const inputRef = useRef(null);
    const [copied, setCopied] = useState(false);

    const copy = useCallback(() => {
        // Left selected, so Ctrl+C still works where the clipboard is refused.
        inputRef.current.select();
        navigator.clipboard?.writeText(text).then(() => setCopied(true)).catch(() => {});
    }, [text]);

    return (
        <div className="moved__action">
            <input ref={inputRef} className="moved__command" readOnly value={text} aria-label={text} onFocus={(e) => e.target.select()} />
            <button type="button" className="settings-btn" onClick={copy}>{t(copied ? "movedCopied" : "movedCopy")}</button>
        </div>
    );
}

/**
 * The app goes on under another name, in a snap of its own: a snap can't be
 * renamed, and this one gets no more versions. A line in the header says so,
 * and opens the steps for taking the settings along.
 */
export default function MovedNotice() {
    const t = useT();
    const dialogRef = useRef(null);
    const [busy, setBusy] = useState(false);
    // { failed, text } after an export.
    const [result, setResult] = useState(null);

    const exportConfig = useCallback(() => {
        setBusy(true);
        setResult(null);
        call("export_settings", { title: t("exportTitle"), filter: t("configFilter") })
            .then((saved) => { if (saved) setResult({ failed: false, text: t("configExported") }); })
            .catch((error) => setResult({ failed: true, text: t("changeFailed", { error }) }))
            .finally(() => setBusy(false));
    }, [t]);

    const importPath = `${t("tabSettings")} → ${t("configFile")} → ${t("importConfig")}`;

    return (
        <>
            <div className="moved" role="note" aria-label={t("movedTitle")}>
                <span>{t("movedTitle")}</span>
                <button type="button" className="moved__open" onClick={() => dialogRef.current.showModal()}>
                    {t("movedHow")}
                </button>
            </div>

            <dialog ref={dialogRef} className="moved__dialog" aria-labelledby="moved-title">
                <h2 id="moved-title">{t("movedTitle")}</h2>
                <p>{t("movedIntro")}</p>
                <ol>
                    <li>
                        {t("movedExport")}
                        <div className="moved__action">
                            <button type="button" className="settings-btn" onClick={exportConfig} disabled={busy}>{t("exportConfig")}</button>
                            {result && (
                                <span className={result.failed ? "option__desc--error" : undefined} role={result.failed ? "alert" : "status"}>
                                    {result.text}
                                </span>
                            )}
                        </div>
                    </li>
                    <li>
                        {t("movedInstall")}
                        <Command text="sudo snap install tonelynx" />
                    </li>
                    <li>
                        {t("movedImport", { path: importPath })}
                        <div className="moved__action">
                            <button type="button" className="settings-btn" onClick={() => call("quit").catch(console.error)}>{t("quit")}</button>
                        </div>
                    </li>
                    <li>
                        {t("movedRemove")}
                        <Command text="sudo snap remove fxsound-linux" />
                    </li>
                </ol>
                <div className="moved__footer">
                    <p>{t("movedWeb")}</p>
                    <button type="button" className="settings-btn" onClick={() => dialogRef.current.close()}>{t("movedClose")}</button>
                </div>
            </dialog>
        </>
    );
}
