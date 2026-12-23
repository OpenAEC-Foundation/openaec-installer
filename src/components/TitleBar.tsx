import { useState, useEffect, useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { AI_TAB, CATALOG_TAB, HUISSTIJL_TAB } from "../lib/tabs";
import B2Icon from "./B2Icon";
import OpenAecLogo from "./OpenAecLogo";
import "./TitleBar.css";

interface TitleBarProps {
  active: string;
  updateCount: number;
  showAi: boolean;
  search: string;
  onSelect: (id: string) => void;
  onSearch: (text: string) => void;
  onSettings: () => void;
}

/** De bovenbalk: logo, onderdelen, zoeken, instellingen en de vensterknoppen. */
function TitleBar({ active, updateCount, showAi, search, onSelect, onSearch, onSettings }: TitleBarProps) {
  const { t } = useTranslation();
  const [isMaximized, setIsMaximized] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  const appWindowRef = useRef<any>(null);

  const getWindow = useCallback(async () => {
    if (!appWindowRef.current) {
      const { getCurrentWindow } = await import("@tauri-apps/api/window");
      appWindowRef.current = getCurrentWindow();
    }
    return appWindowRef.current;
  }, []);

  // Ctrl+K springt naar het zoekveld, overal in de app.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        searchRef.current?.focus();
        searchRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const updateMaximizedState = useCallback(async () => {
    try {
      const win = await getWindow();
      const maximized = await win.isMaximized();
      setIsMaximized(maximized);
    } catch { /* not in Tauri */ }
  }, [getWindow]);

  useEffect(() => {
    updateMaximizedState();

    let cleanup: (() => void) | undefined;
    getWindow()
      .then((win) => win.onResized(() => updateMaximizedState()))
      .then((unlisten) => { cleanup = unlisten; })
      .catch(() => {});

    return () => { cleanup?.(); };
  }, [updateMaximizedState, getWindow]);

  const handleMinimize = async () => (await getWindow()).minimize();
  const handleMaximize = async () => (await getWindow()).toggleMaximize();
  const handleClose = async () => (await getWindow()).close();

  const handleDoubleClick = async (e: React.MouseEvent) => {
    if ((e.target as HTMLElement).closest("button, input")) return;
    (await getWindow()).toggleMaximize();
  };

  return (
    <div className="titlebar" onDoubleClick={handleDoubleClick}>
      <div className="titlebar-drag" data-tauri-drag-region />

      <div className="titlebar-brand">
        <OpenAecLogo size={26} />
        <span>
          Open<b>AEC</b>
        </span>
      </div>

      <nav className="bar-group titlebar-nav" aria-label={t("nav.label")}>
        {[
          { id: CATALOG_TAB, label: t("nav.apps") },
          ...(showAi ? [{ id: AI_TAB, label: t("ai.nav") }] : []),
          { id: HUISSTIJL_TAB, label: t("tabs.huisstijl") },
        ].map(({ id, label }) => (
          <button key={id} aria-current={active === id ? "page" : undefined} onClick={() => onSelect(id)}>
            {label}
            {id === CATALOG_TAB && updateCount > 0 && <span className="titlebar-dot" role="img" aria-label={t("nav.updates", { count: updateCount })} />}
          </button>
        ))}
      </nav>

      <label className="titlebar-search">
        <B2Icon id="view.search" />
        <input
          ref={searchRef}
          type="search"
          value={search}
          placeholder={t("search")}
          aria-label={t("search")}
          spellCheck={false}
          onChange={(e) => onSearch(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onSearch("");
          }}
        />
        <kbd>Ctrl K</kbd>
      </label>

      <button className="bar-button" title={t("preferences")} aria-label={t("preferences")} onClick={onSettings}>
        <B2Icon id="ui.settings" />
      </button>

      <div className="titlebar-controls">
        <button
          className="titlebar-button titlebar-minimize"
          onClick={handleMinimize}
          aria-label={t("minimize")}
          tabIndex={-1}
        >
          <svg width="10" height="1" viewBox="0 0 10 1">
            <rect width="10" height="1" fill="currentColor" />
          </svg>
        </button>

        <button
          className="titlebar-button titlebar-maximize"
          onClick={handleMaximize}
          aria-label={isMaximized ? t("restore") : t("maximize")}
          tabIndex={-1}
        >
          {isMaximized ? (
            <svg width="10" height="10" viewBox="0 0 10 10">
              <rect x="0.5" y="2.5" width="7" height="7" fill="none" stroke="currentColor" strokeWidth="1.2" />
              <polyline points="2.5 2.5 2.5 0.5 9.5 0.5 9.5 7.5 7.5 7.5" fill="none" stroke="currentColor" strokeWidth="1.2" />
            </svg>
          ) : (
            <svg width="10" height="10" viewBox="0 0 10 10">
              <rect x="0.5" y="0.5" width="9" height="9" fill="none" stroke="currentColor" strokeWidth="1.2" />
            </svg>
          )}
        </button>

        <button
          className="titlebar-button titlebar-close"
          onClick={handleClose}
          aria-label={t("close")}
          tabIndex={-1}
        >
          <svg width="10" height="10" viewBox="0 0 10 10">
            <line x1="0" y1="0" x2="10" y2="10" stroke="currentColor" strokeWidth="1.2" />
            <line x1="10" y1="0" x2="0" y2="10" stroke="currentColor" strokeWidth="1.2" />
          </svg>
        </button>
      </div>
    </div>
  );
}

export default TitleBar;
