import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import TitleBar from "./components/TitleBar";
import SettingsDialog, { applyTextSize, applyTheme, themeId } from "./components/settings/SettingsDialog";
import AiView from "./components/AiView";
import B2Icon from "./components/B2Icon";
import Home from "./components/Home";
import ToolLogo from "./components/ToolLogo";
import WebToolView from "./components/WebToolView";
import HuisstijlView from "./components/huisstijl/HuisstijlView";
import type { CatalogTool } from "./data/catalog";
import { AI_TAB, CATALOG_TAB, EMPTY_TABS, HUISSTIJL_TAB, closeTab, openTab, restoreTabs, toolForTab, type TabState } from "./lib/tabs";
import { useAi } from "./lib/useAi";
import { useTools } from "./lib/useTools";
import { getSetting, setSetting } from "./store";
import "./themes.css";
import "./App.css";

const TABS_KEY = "openTabs";

function App() {
  const { t } = useTranslation();
  const tools = useTools();
  const ai = useAi(tools);
  const [search, setSearch] = useState("");
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [theme, setTheme] = useState("light");
  // Geopende webtool-tabs (browserachtig; blijven bewaard tussen sessies).
  const [tabs, setTabs] = useState<TabState>(EMPTY_TABS);
  // Een klik op de tabs vóór de opstart-load mag niet overschreven worden.
  const tabsTouchedRef = useRef(false);

  useEffect(() => {
    getSetting("theme", "light").then((saved) => {
      setTheme(themeId(saved));
      applyTheme(saved);
    });
    getSetting("textSize", "standard").then(applyTextSize);
    getSetting<Partial<TabState> | null>(TABS_KEY, null).then((saved) => {
      if (!tabsTouchedRef.current) setTabs(restoreTabs(saved));
    });
  }, []);

  const changeTabs = useCallback((change: (prev: TabState) => TabState) => {
    setTabs((prev) => {
      const next = change(prev);
      tabsTouchedRef.current = true;
      void setSetting(TABS_KEY, next);
      return next;
    });
  }, []);

  const select = (id: string) => changeTabs((prev) => ({ ...prev, active: id }));

  const handleOpenTab = useCallback(
    (tool: CatalogTool) => {
      if (tool.webUrl) changeTabs((prev) => openTab(prev, tool.id));
    },
    [changeTabs],
  );

  return (
    <>
      <TitleBar
        active={tabs.active}
        updateCount={tools.updateCount}
        showAi={ai.status?.available !== false}
        search={search}
        onSelect={select}
        onSearch={(text) => {
          setSearch(text);
          if (text && tabs.active !== CATALOG_TAB) select(CATALOG_TAB);
        }}
        onSettings={() => setSettingsOpen(true)}
      />

      {tabs.open.length > 0 && (
        <nav className="oa-document-tabs app-open" aria-label={t("nav.open")}>
          {tabs.open.map((id) => {
            const tool = toolForTab(id);
            if (!tool) return null;
            return (
              <div key={id} className="oa-document-tab" aria-selected={tabs.active === id}>
                <button aria-current={tabs.active === id ? "page" : undefined} title={tool.name} onClick={() => select(id)}>
                  <ToolLogo tool={tool} size={16} />
                  <span className="oa-truncate">{tool.name}</span>
                </button>
                <button
                  className="oa-icon-button oa-icon-button--small"
                  title={t("tabs.close")}
                  aria-label={`${tool.name}: ${t("tabs.close")}`}
                  onClick={() => changeTabs((prev) => closeTab(prev, id))}
                >
                  <B2Icon id="ui.close" />
                </button>
              </div>
            );
          })}
        </nav>
      )}

      <Home hidden={tabs.active !== CATALOG_TAB} tools={tools} aiConnected={!!ai.status?.enabled && ai.status.clients.some((c) => c.connected)} search={search} onResetSearch={() => setSearch("")} onOpenTab={handleOpenTab} />
      <AiView hidden={tabs.active !== AI_TAB} ai={ai} />
      <HuisstijlView hidden={tabs.active !== HUISSTIJL_TAB} />

      {/* Open tabs blijven gemount zodat hun staat bewaard blijft bij wisselen. */}
      {tabs.open.map((id) => {
        const tool = toolForTab(id);
        if (!tool?.webUrl) return null;
        return <WebToolView key={id} tool={tool} hidden={tabs.active !== id} />;
      })}

      <SettingsDialog
        open={settingsOpen}
        onClose={() => setSettingsOpen(false)}
        theme={theme}
        onThemeChange={setTheme}
        latestVersion={tools.self.latest}
        updates={tools.prefs}
        onUpdatesChange={tools.changePrefs}
        trayMissing={tools.trayMissing}
      />
    </>
  );
}

export default App;
