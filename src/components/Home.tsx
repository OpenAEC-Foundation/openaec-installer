import { useCallback, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { openUrl, revealItemInDir } from "@tauri-apps/plugin-opener";
import { DESKTOP_TOOLS, SELF_REPO, WEB_TOOLS, type CatalogTool } from "../data/catalog";
import type { Tools } from "../lib/useTools";
import B2Icon from "./B2Icon";
import Modal from "./Modal";
import SelfUpdateBanner from "./SelfUpdateBanner";
import ToolDetails from "./ToolDetails";
import type { MenuAction } from "./ToolMenu";
import ToolCard, { type ToolActions } from "./ToolCard";
import "./Home.css";

const FILTERS = ["all", "desktop", "webOnly"] as const;

const visit = (url: string) => () => void openUrl(url).catch(() => {});

interface HomeProps {
  hidden: boolean;
  tools: Tools;
  aiConnected: boolean;
  /** De zoektekst uit de bovenbalk. */
  search: string;
  onResetSearch: () => void;
  onOpenTab: (tool: CatalogTool) => void;
}

/**
 * De apps in blokken: bovenaan wat er op de computer staat, daaronder wat je
 * kunt installeren met de meest volwassen tool eerst, en dan de webtools.
 */
export default function Home({ hidden, tools, aiConnected, search, onResetSearch, onOpenTab }: HomeProps) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language?.startsWith("en") ? "en" : "nl";
  const [filter, setFilter] = useState<(typeof FILTERS)[number]>("all");
  const [details, setDetails] = useState<CatalogTool | null>(null);
  const [removal, setRemoval] = useState<CatalogTool | null>(null);
  const [bannerClosed, setBannerClosed] = useState(false);

  const visible = useCallback(
    (tool: CatalogTool) => {
      const q = search.trim().toLowerCase();
      return !q || [tool.name, tool.tagline[lang], tool.description[lang], t(`categories.${tool.category}`)].some((text) => text.toLowerCase().includes(q));
    },
    [search, lang, t],
  );

  const groups = useMemo(() => {
    const desktop = filter === "webOnly" ? [] : DESKTOP_TOOLS.filter(visible);
    return [
      { id: "installed", list: desktop.filter((tool) => tools.installed[tool.id]) },
      { id: "available", list: desktop.filter((tool) => !tools.installed[tool.id]) },
      { id: "web", list: filter === "desktop" ? [] : WEB_TOOLS.filter(visible) },
    ].filter((group) => group.list.length > 0);
  }, [visible, filter, tools.installed]);

  const actions: ToolActions = {
    onInstall: (tool) => void tools.install(tool),
    onCancel: tools.cancel,
    onLaunch: (tool) => void tools.launch(tool),
    onOpenTab,
  };

  const menuFor = (tool: CatalogTool): MenuAction[] => {
    const { installed, release, busy } = tools.stateOf(tool);
    const menu: MenuAction[] = [{ id: "details", label: t("actions.details"), icon: "status.info", run: () => setDetails(tool) }];
    if (tool.kind === "desktop" && tool.webUrl) menu.push({ id: "tab", label: t("tabs.openHere"), icon: "software.open-webtab", run: () => onOpenTab(tool) });
    if (tool.webUrl) menu.push({ id: "browser", label: t("tabs.openExternal"), icon: "link.open-external", run: visit(tool.webUrl) });
    if (release?.pageUrl) menu.push({ id: "news", label: t("actions.whatsNew"), icon: "file.new", run: visit(release.pageUrl) });
    if (tool.siteUrl) menu.push({ id: "site", label: t("actions.website"), icon: "link.open-external", run: visit(tool.siteUrl) });
    // Een webtool zonder eigen repo in de catalogus: de melding komt dan bij de installer binnen.
    menu.push({ id: "feedback", label: t("actions.feedback"), icon: "ui.feedback", run: visit(`https://github.com/${tool.repo ?? SELF_REPO}/issues/new`) });
    if (installed) {
      const exe = installed.exePath;
      if (exe) menu.push({ id: "reveal", label: t("actions.reveal"), icon: "file.reveal", separate: true, run: () => void revealItemInDir(exe).catch(() => {}) });
      menu.push({ id: "uninstall", label: t("actions.uninstall"), icon: "edit.delete", danger: true, separate: !exe, disabled: busy, run: () => setRemoval(tool) });
    }
    return menu;
  };

  const { self } = tools;
  const checked = tools.refreshing
    ? t("refreshing")
    : tools.lastRefresh
      ? t("home.checked", { time: new Intl.DateTimeFormat(i18n.language, { timeStyle: "short" }).format(tools.lastRefresh) })
      : t("home.notChecked");

  return (
    <div className="home" hidden={hidden}>
      <main className="home-scroll">
        <div className="home-toolbar">
          <div className="bar-group" role="group" aria-label={t("home.filter")}>
            {FILTERS.map((id) => (
              <button key={id} aria-pressed={filter === id} onClick={() => setFilter(id)}>
                {t(`home.${id}`)}
              </button>
            ))}
          </div>
          <span className="home-checked">{checked}</span>
          <div className="bar-group">
            <button disabled={tools.updateCount === 0} onClick={() => void tools.updateAll()}>
              {t("home.updateAll")}
            </button>
            <button className="bar-icon" disabled={tools.refreshing} title={t("home.check")} aria-label={t("home.check")} onClick={() => tools.refresh(true)}>
              <span className={tools.refreshing ? "home-spin" : undefined}>
                <B2Icon id="ui.check-updates" />
              </span>
            </button>
          </div>
        </div>
        {self.updateAvailable && !bannerClosed && (
          <SelfUpdateBanner
            currentVersion={self.version}
            latestVersion={self.latest!}
            pageUrl={self.release?.pageUrl}
            canInstall={!!self.release?.assetUrl}
            {...self.state}
            aiConnected={aiConnected}
            onUpdate={self.update}
            onDismiss={() => setBannerClosed(true)}
          />
        )}
        {groups.map(({ id, list }) => (
          <section key={id} aria-labelledby={`home-${id}`}>
            <h2 id={`home-${id}`}>{t(`home.${id}`)}</h2>
            <ul className="tool-grid">
              {list.map((tool) => (
                <ToolCard key={tool.id} tool={tool} state={tools.stateOf(tool)} actions={actions} menu={menuFor(tool)} onDetails={setDetails} />
              ))}
            </ul>
          </section>
        ))}
        {groups.length === 0 && (
          <div className="oa-empty">
            <span>{t("home.nothing")}</span>
            <button
              className="oa-button"
              onClick={() => {
                onResetSearch();
                setFilter("all");
              }}
            >
              {t("home.reset")}
            </button>
          </div>
        )}
      </main>

      {details && (
        <ToolDetails
          tool={details}
          state={tools.stateOf(details)}
          actions={{
            ...actions,
            onOpenTab: (tool) => {
              setDetails(null);
              onOpenTab(tool);
            },
          }}
          onClose={() => setDetails(null)}
        />
      )}
      {removal && (
        <Modal
          open
          onClose={() => setRemoval(null)}
          title={t("uninstall.title", { name: removal.name })}
          width={400}
          footer={
            <div className="home-dialog-actions">
              <button className="oa-button" onClick={() => setRemoval(null)}>
                {t("cancel")}
              </button>
              <button
                className="oa-button oa-button--danger"
                onClick={() => {
                  void tools.uninstall(removal);
                  setRemoval(null);
                }}
              >
                {t("actions.uninstall")}
              </button>
            </div>
          }
        >
          <p className="home-dialog-text">{t("uninstall.text")}</p>
        </Modal>
      )}
    </div>
  );
}
