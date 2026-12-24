import { useState } from "react";
import { useTranslation } from "react-i18next";
import { revealItemInDir } from "@tauri-apps/plugin-opener";
import { APPS, LAUNCHER, inLanguage, type App } from "../data/catalog";
import { useClock } from "../i18n/useClock";
import { launcher, type LauncherView } from "../lib/launcher";
import { problemMessage } from "../lib/message";
import { visit } from "../lib/tauri";
import AppCard from "./AppCard";
import AppDetails from "./AppDetails";
import B2Icon from "./B2Icon";
import Dialog from "./Dialog";
import LauncherUpdate from "./LauncherUpdate";
import type { MenuAction } from "./Menu";
import "./Home.css";

const FILTERS = ["all", "desktop", "web"] as const;

interface HomeProps {
  hidden: boolean;
  view: LauncherView;
  aiConnected: boolean;
  /** De zoektekst uit de bovenbalk. */
  search: string;
  onResetSearch: () => void;
  onOpenTab: (app: App) => void;
}

/**
 * De apps in blokken: bovenaan wat er op de computer staat, daaronder wat je kunt
 * installeren met de meest volwassen app eerst, en dan de webtools.
 */
export default function Home({ hidden, view, aiConnected, search, onResetSearch, onOpenTab }: HomeProps) {
  const { t, i18n } = useTranslation();
  const clock = useClock();
  const [filter, setFilter] = useState<(typeof FILTERS)[number]>("all");
  const [details, setDetails] = useState<App | null>(null);
  const [removal, setRemoval] = useState<App | null>(null);
  const { screen, state } = view;

  const words = search.toLowerCase().split(/\s+/).filter(Boolean);
  const found = APPS.filter((app) => {
    const text = [app.name, app.author, inLanguage(app.tagline, i18n.language), inLanguage(app.description, i18n.language), t(`categories.${app.category}`)].join(" ").toLowerCase();
    return (filter === "all" || app.kind === filter) && words.every((word) => text.includes(word));
  });
  const installed = (app: App) => !!state(app.id)?.copies.length;
  const groups = [
    { id: "installed", apps: found.filter(installed) },
    { id: "available", apps: found.filter((app) => app.kind === "desktop" && !installed(app)) },
    { id: "web", apps: found.filter((app) => app.kind === "web") },
  ].filter((group) => group.apps.length > 0);
  const updates = screen?.apps.filter((app) => app.status === "updateAvailable" && app.ready && !app.work).length ?? 0;

  const menuFor = (app: App): MenuAction[] => {
    const now = state(app.id);
    const program = now?.copies.find((copy) => copy.program)?.program;
    const elsewhere = now?.copies.every((copy) => copy.setup === "elsewhere");
    const { webUrl, siteUrl } = app;
    const page = now?.pageUrl;
    const menu: (MenuAction | false)[] = [
      { id: "details", label: t("actions.details"), icon: "status.info", run: () => setDetails(app) },
      app.kind === "desktop" && !!webUrl && { id: "tab", label: t("actions.openWeb"), icon: "software.open-webtab", run: () => onOpenTab(app) },
      !!webUrl && { id: "browser", label: t("tabs.openExternal"), icon: "link.open-external", run: () => visit(webUrl) },
      !!page && { id: "news", label: t("actions.whatsNew"), icon: "file.new", run: () => visit(page) },
      !!siteUrl && { id: "site", label: t("actions.website"), icon: "link.open-external", run: () => visit(siteUrl) },
      // Van een webtool is niet altijd bekend waar hij gemaakt wordt; dan komt de melding hier binnen.
      { id: "feedback", label: t("actions.feedback"), icon: "ui.feedback", run: () => visit(`https://github.com/${app.repo ?? LAUNCHER.repo}/issues/new`) },
      !!program && { id: "reveal", label: t("actions.reveal"), icon: "file.reveal", separate: true, run: () => void revealItemInDir(program).catch(() => {}) },
      installed(app) && !elsewhere && { id: "uninstall", label: t("actions.uninstall"), icon: "edit.delete", danger: true, separate: !program, disabled: !!now?.work, run: () => setRemoval(app) },
    ];
    return menu.filter((action) => action !== false);
  };

  const checked = screen?.checking ? t("home.checking") : screen?.checkedAt ? t("home.checked", { time: clock(screen.checkedAt) }) : t("home.notChecked");
  const everywhere = screen?.problem ?? null;
  const problem = everywhere && problemMessage(everywhere, clock);
  const openTab = (app: App) => {
    setDetails(null);
    onOpenTab(app);
  };

  return (
    <main className="page" hidden={hidden}>
      <div className="home-toolbar">
        <div className="bar-group" role="group" aria-label={t("home.filter")}>
          {FILTERS.map((id) => (
            <button key={id} aria-pressed={filter === id} onClick={() => setFilter(id)}>
              {t(`home.filters.${id}`)}
            </button>
          ))}
        </div>
        <span className="home-checked">{checked}</span>
        <div className="bar-group">
          <button disabled={updates === 0} onClick={launcher.updateAll}>
            {t("home.updateAll")}
          </button>
          <button className="bar-icon" disabled={!screen || screen.checking} title={t("home.check")} aria-label={t("home.check")} onClick={launcher.check}>
            <span className={screen?.checking ? "home-spin" : undefined}>
              <B2Icon id="ui.check-updates" />
            </span>
          </button>
        </div>
      </div>
      {problem && (
        <div className="oa-banner oa-banner--warning" role="status">
          <B2Icon id="status.warning" />
          <span>{t(problem.key, problem.params)}</span>
        </div>
      )}
      {screen && <LauncherUpdate state={screen.launcher} aiConnected={aiConnected} />}
      {groups.map(({ id, apps }) => (
        <section key={id} aria-labelledby={`home-${id}`}>
          <h2 id={`home-${id}`}>{t(`home.${id}`)}</h2>
          <ul className="card-grid">
            {apps.map((app) => (
              <AppCard key={app.id} app={app} state={state(app.id)} everywhere={everywhere} menu={menuFor(app)} onDetails={setDetails} onOpenTab={onOpenTab} />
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

      {details && <AppDetails app={details} state={state(details.id)} everywhere={everywhere} onOpenTab={openTab} onClose={() => setDetails(null)} />}
      {removal && (
        <Dialog
          title={t("uninstall.title", { name: removal.name })}
          onClose={() => setRemoval(null)}
          actions={
            <>
              <button className="oa-button" onClick={() => setRemoval(null)}>
                {t("cancel")}
              </button>
              <button
                className="oa-button oa-button--danger"
                onClick={() => {
                  launcher.uninstall(removal.id);
                  setRemoval(null);
                }}
              >
                {t("actions.uninstall")}
              </button>
            </>
          }
        >
          <p>{t("uninstall.text")}</p>
        </Dialog>
      )}
    </main>
  );
}
