import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import AiView from "./components/AiView";
import AppLogo from "./components/AppLogo";
import B2Icon from "./components/B2Icon";
import Home from "./components/Home";
import HuisstijlView from "./components/huisstijl/HuisstijlView";
import SettingsView from "./components/SettingsView";
import StatusBar from "./components/StatusBar";
import TitleBar from "./components/TitleBar";
import WebTool from "./components/WebTool";
import { appById } from "./data/catalog";
import { useLauncher } from "./lib/launcher";
import { applyLook } from "./lib/look";
import { useTabs } from "./lib/start";
import { closeTab, openTab, type TabState } from "./lib/tabs";
import { inTauri } from "./lib/tauri";
import { useAi } from "./lib/useAi";
import "./App.css";

export default function App({ saved }: { saved: TabState }) {
  const { t, i18n } = useTranslation();
  const [{ open, active }, changeTabs] = useTabs(saved);
  const view = useLauncher();
  const ai = useAi(view.screen);
  const [search, setSearch] = useState("");

  // Het venster gaat pas open als er iets in staat.
  useEffect(() => {
    if (inTauri) void invoke("show_window");
  }, []);
  // Ook een opdracht of een agent kan het thema, de tekstgrootte of de taal veranderen.
  const { theme, textSize, language } = view.screen?.settings ?? {};
  useEffect(() => {
    if (theme && textSize && language) void applyLook({ theme, textSize, language });
  }, [theme, textSize, language]);
  // De tray en de meldingen spreken dezelfde taal.
  useEffect(() => {
    if (inTauri) void invoke("set_language", { language: i18n.language });
  }, [i18n.language]);

  const select = (id: string) => changeTabs((now) => ({ ...now, active: id }));
  // Een agent vraagt toestemming, of een huisstijl houdt het sluiten tegen: laat dat zien.
  const asks = ai.status?.asks;
  useEffect(() => {
    if (asks) changeTabs((now) => ({ ...now, active: "ai" }));
  }, [asks, changeTabs]);
  useEffect(() => {
    if (!inTauri) return;
    const stop = listen("unsaved", () => changeTabs((now) => ({ ...now, active: "huisstijl" })));
    return () => void stop.then((end) => end());
  }, [changeTabs]);
  const tabs = open.flatMap((id) => appById(id) ?? []);
  const updates = view.screen?.apps.filter((app) => app.status === "updateAvailable" && app.ready).length ?? 0;

  return (
    <>
      <TitleBar
        active={active}
        updates={updates}
        showAi={ai.status?.available !== false}
        search={search}
        onSelect={select}
        onSearch={(text) => {
          setSearch(text);
          if (text && active !== "apps") select("apps");
        }}
      />

      {tabs.length > 0 && (
        <nav className="oa-document-tabs app-open" aria-label={t("nav.open")}>
          {tabs.map((app) => (
            <div key={app.id} className="oa-document-tab" aria-selected={active === app.id}>
              <button aria-current={active === app.id ? "page" : undefined} title={app.name} onClick={() => select(app.id)}>
                <AppLogo app={app} size={16} />
                <span className="oa-truncate">{app.name}</span>
              </button>
              <button
                className="oa-icon-button oa-icon-button--small"
                title={t("tabs.close")}
                aria-label={`${app.name}: ${t("tabs.close")}`}
                onClick={() => changeTabs((now) => closeTab(now, app.id))}
              >
                <B2Icon id="ui.close" />
              </button>
            </div>
          ))}
        </nav>
      )}

      <Home
        hidden={active !== "apps"}
        view={view}
        aiConnected={!!ai.status?.enabled && ai.status.clients.some((client) => client.connected)}
        search={search}
        onResetSearch={() => setSearch("")}
        onOpenTab={(app) => changeTabs((now) => openTab(now, app.id))}
      />
      <AiView hidden={active !== "ai"} ai={ai} />
      <HuisstijlView hidden={active !== "huisstijl"} />
      <SettingsView hidden={active !== "settings"} screen={view.screen} />
      {tabs.map((app) => (
        <WebTool key={app.id} app={app} hidden={active !== app.id} />
      ))}
      <StatusBar screen={view.screen} updates={updates} />
    </>
  );
}
