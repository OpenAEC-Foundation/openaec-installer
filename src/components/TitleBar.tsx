import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { Page } from "../lib/tabs";
import { appWindow } from "../lib/tauri";
import icon from "../../src-tauri/icons/icon.svg";
import B2Icon from "./B2Icon";
import "./TitleBar.css";

interface TitleBarProps {
  active: string;
  updates: number;
  showAi: boolean;
  search: string;
  onSelect: (page: Page) => void;
  onSearch: (text: string) => void;
}

/** De bovenbalk: logo, onderdelen, zoeken, instellingen en de vensterknoppen. */
export default function TitleBar({ active, updates, showAi, search, onSelect, onSearch }: TitleBarProps) {
  const { t } = useTranslation();
  const field = useRef<HTMLInputElement>(null);

  // Ctrl+K springt naar het zoekveld, overal in de launcher.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        field.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const pages: Page[] = showAi ? ["apps", "ai", "huisstijl"] : ["apps", "huisstijl"];
  return (
    <div className="titlebar">
      <div className="titlebar-drag" data-tauri-drag-region />

      <div className="titlebar-brand">
        <img src={icon} alt="" width={24} height={24} />
        <span>
          Open<b>AEC</b>
        </span>
      </div>

      <nav className="bar-group titlebar-nav" aria-label={t("nav.label")}>
        {pages.map((page) => (
          <button key={page} aria-current={active === page ? "page" : undefined} onClick={() => onSelect(page)}>
            {t(`nav.${page}`)}
            {page === "apps" && updates > 0 && <span className="titlebar-dot" role="img" aria-label={t("tray.updates", { count: updates })} />}
          </button>
        ))}
      </nav>

      <label className="titlebar-search">
        <B2Icon id="view.search" />
        <input
          ref={field}
          type="search"
          value={search}
          placeholder={t("nav.search")}
          aria-label={t("nav.search")}
          spellCheck={false}
          onChange={(e) => onSearch(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Escape") onSearch("");
          }}
        />
        <kbd>Ctrl K</kbd>
      </label>

      <button className="bar-button" aria-current={active === "settings" ? "page" : undefined} title={t("nav.settings")} aria-label={t("nav.settings")} onClick={() => onSelect("settings")}>
        <B2Icon id="ui.settings" />
      </button>

      <WindowButtons />
    </div>
  );
}

function WindowButtons() {
  const { t } = useTranslation();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!appWindow) return;
    const look = () => void appWindow!.isMaximized().then(setMaximized);
    look();
    const stop = appWindow.onResized(look);
    return () => void stop.then((off) => off());
  }, []);

  const buttons = [
    { id: "minimize", run: () => appWindow?.minimize() },
    { id: maximized ? "restore" : "maximize", run: () => appWindow?.toggleMaximize() },
    { id: "close", run: () => appWindow?.close() },
  ];
  return (
    <div className="titlebar-controls">
      {buttons.map(({ id, run }) => (
        <button key={id} className={`titlebar-${id}`} aria-label={t(`window.${id}`)} title={t(`window.${id}`)} tabIndex={-1} onClick={() => void run()}>
          <B2Icon id={`window.${id}`} />
        </button>
      ))}
    </div>
  );
}
