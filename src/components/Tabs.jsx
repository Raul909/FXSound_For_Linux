import React from "react";
import { useT } from "../i18n";

/**
 * The row of tab buttons. The left and right arrow keys move between them.
 *
 * Props:
 *   tabs         — [{ id, label }], where label is a key in i18n.js
 *   active       — the id of the open tab
 *   onSelect(id) — called with the tab to open
 */
export default function Tabs({ tabs, active, onSelect }) {
    const t = useT();

    const onKeyDown = (event) => {
        const step = { ArrowLeft: -1, ArrowRight: 1 }[event.key];
        if (!step) return;
        event.preventDefault();
        const index = tabs.findIndex((tab) => tab.id === active);
        const next = tabs[(index + step + tabs.length) % tabs.length].id;
        onSelect(next);
        document.getElementById(`tab-${next}`)?.focus();
    };

    return (
        <div className="tabs" role="tablist" aria-label={t("tabsLabel")}>
            {tabs.map(({ id, label }) => (
                <button
                    key={id}
                    id={`tab-${id}`}
                    role="tab"
                    aria-selected={active === id}
                    aria-controls={`panel-${id}`}
                    tabIndex={active === id ? 0 : -1}
                    onKeyDown={onKeyDown}
                    className={`tabs__btn ${active === id ? "tabs__btn--active" : ""}`}
                    onClick={() => onSelect(id)}
                >
                    {t(label)}
                </button>
            ))}
        </div>
    );
}
