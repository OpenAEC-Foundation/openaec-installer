import { useTranslation } from "react-i18next";
import { inLanguage, type App } from "../data/catalog";
import { launcher, type AppState, type Problem } from "../lib/launcher";
import AppLogo from "./AppLogo";
import AppMessage from "./AppMessage";
import Menu, { type MenuAction } from "./Menu";
import Progress from "./Progress";
import "./AppCard.css";

const megabytes = (bytes: number | null) => (bytes ? `${Math.max(1, Math.round(bytes / 1e6))} MB` : null);

/** Wat je nu met een app kunt doen; loopt er iets, dan hoe ver dat is. */
export function AppButtons({ app, state, onOpenTab }: { app: App; state: AppState | null; onOpenTab: (app: App) => void }) {
  const { t } = useTranslation();
  const web = (label: string) => (
    <button className="oa-button" onClick={() => onOpenTab(app)}>
      {label}
    </button>
  );
  if (app.kind === "web") return web(t("actions.open"));
  if (!state) return null;

  const { work, status, ready, copies, latest, refused } = state;
  if (work) {
    const stoppable = work.step === "queued" || work.step === "downloading" || work.step === "waiting";
    return (
      <>
        {work.step !== "waiting" && <Progress work={work} />}
        {stoppable && (
          <button className="oa-button" onClick={() => launcher.cancel(app.id)}>
            {t("cancel")}
          </button>
        )}
      </>
    );
  }
  if (status === "notInstalled") {
    if (ready)
      return (
        <button className="oa-button" onClick={() => launcher.install(app.id)}>
          {t("actions.install")}
        </button>
      );
    // Hier niet te installeren, maar wel te gebruiken.
    return app.webUrl && (latest || state.problem) && !refused ? web(t("actions.openWeb")) : null;
  }
  return (
    <>
      {copies.some((copy) => copy.program) && (
        <button className="oa-button" onClick={() => launcher.open(app.id)}>
          {t("actions.open")}
        </button>
      )}
      {status === "updateAvailable" && ready && (
        <button className="oa-button oa-button--primary" onClick={() => launcher.update(app.id)}>
          {t("actions.updateTo", { version: latest })}
        </button>
      )}
    </>
  );
}

interface AppCardProps {
  app: App;
  state: AppState | null;
  /** Wat er al bovenaan het scherm staat. */
  everywhere: Problem | null;
  menu: MenuAction[];
  onDetails: (app: App) => void;
  onOpenTab: (app: App) => void;
}

/** Eén app als blok. Een klik op het logo of de naam opent de details. */
export default function AppCard({ app, state, everywhere, menu, onDetails, onOpenTab }: AppCardProps) {
  const { t, i18n } = useTranslation();
  const installed = !!state?.copies.length;
  const download = !installed && state?.ready && !state.work ? [state.latest, megabytes(state.size)].filter(Boolean).join(" · ") : null;

  return (
    <li className="card app-card">
      <button className="app-main" onClick={() => onDetails(app)}>
        <AppLogo app={app} size={64} />
        <span className="app-text">
          <span className="app-name">{app.name}</span>
          <span className="app-tagline">{inLanguage(app.tagline, i18n.language)}</span>
          <span className="app-meta">
            <span>
              {t("home.by")} <b>{app.author ?? "OpenAEC"}</b>
            </span>
            {state?.version ? (
              <span className="app-version">
                {t("home.version")} · <b>{state.version}</b>
              </span>
            ) : (
              app.stage && <span>{t(`stage.${app.stage}`)}</span>
            )}
          </span>
        </span>
      </button>
      <Menu label={t("actions.more", { name: app.name })} actions={menu} />
      <AppMessage app={app} state={state} everywhere={everywhere} />
      <div className="app-foot">
        {!installed && !state?.work && <span className="app-version">{download}</span>}
        <div className={installed || state?.work ? "app-buttons app-buttons--wide" : "app-buttons"}>
          <AppButtons app={app} state={state} onOpenTab={onOpenTab} />
        </div>
      </div>
    </li>
  );
}
