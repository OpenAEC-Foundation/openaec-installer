import { useState } from "react";
import { useTranslation } from "react-i18next";
import { LAUNCHER } from "../data/catalog";
import { launcher, type AppState } from "../lib/launcher";
import { visit } from "../lib/tauri";
import AppLogo from "./AppLogo";
import AppMessage from "./AppMessage";
import Progress from "./Progress";
import "./LauncherUpdate.css";

/** Er is een nieuwe versie van de launcher zelf. `closed`: Later gekozen. */
export default function LauncherUpdate({ state, aiConnected }: { state: AppState; aiConnected: boolean }) {
  const { t } = useTranslation();
  const [closed, setClosed] = useState<string | null>(null);
  const { status, latest, version, pageUrl, work } = state;
  if (status !== "updateAvailable" || closed === latest) return null;

  return (
    <section className="card launcher-update" aria-label={t("self.available")}>
      <AppLogo app={LAUNCHER} size={36} />
      <div className="launcher-update-text">
        <b>{t("self.available")}</b>
        <span>
          {t("self.text", { version, latest })}
          {aiConnected && ` ${t("ai.afterUpdate")}`}
        </span>
        <AppMessage app={LAUNCHER} state={state} everywhere={null} />
      </div>
      {work ? (
        <Progress work={work} />
      ) : (
        <div className="launcher-update-buttons">
          {pageUrl && (
            <button className="oa-button oa-button--quiet" onClick={() => visit(pageUrl)}>
              {t("actions.whatsNew")}
            </button>
          )}
          <button className="oa-button" onClick={() => setClosed(latest)}>
            {t("self.later")}
          </button>
          {state.ready && (
            <button className="oa-button oa-button--primary" onClick={launcher.updateLauncher}>
              {t("actions.update")}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
