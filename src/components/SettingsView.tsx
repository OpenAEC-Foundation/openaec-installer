import { useTranslation } from "react-i18next";
import { LAUNCHER } from "../data/catalog";
import { LANGUAGES, languageName } from "../i18n/config";
import { launcher, type Screen } from "../lib/launcher";
import { TEXT_SIZES, THEMES } from "../lib/look";
import { visit } from "../lib/tauri";
import AppLogo from "./AppLogo";
import B2Icon, { GitHubMark } from "./B2Icon";
import PageHead from "./PageHead";
import Progress from "./Progress";
import { Choice, Row } from "./Rows";
import "./SettingsView.css";

const UPDATES = ["automatic", "notify", "tray"] as const;
const LICENSE = "https://creativecommons.org/licenses/by-sa/4.0/";

/** De instellingen. Elke keuze geldt meteen, dus er is niets om op te slaan. */
export default function SettingsView({ hidden, screen }: { hidden: boolean; screen: Screen | null }) {
  const { t } = useTranslation("settings");
  const settings = screen?.settings;

  return (
    <main className="page settings" hidden={hidden}>
      <PageHead title={t("title")} />

      <section aria-labelledby="settings-look">
        <h2 id="settings-look">{t("look.title")}</h2>
        <p className="settings-note">{t("look.text")}</p>
        <div className="card rows">
          <Row title={t("look.theme")}>
            <Choice name={t("look.theme")} options={THEMES} value={settings?.theme} text={(theme) => t(`theme.${theme}`)} onChoose={(theme) => launcher.set({ theme })} />
          </Row>
          <Row title={t("look.textSize")}>
            <Choice name={t("look.textSize")} options={TEXT_SIZES} value={settings?.textSize} text={(size) => t(`textSize.${size}`)} onChoose={(textSize) => launcher.set({ textSize })} />
          </Row>
          <Row title={t("look.language")}>
            <select className="oa-field" aria-label={t("look.language")} disabled={!settings} value={settings?.language ?? "auto"} onChange={(e) => launcher.set({ language: e.target.value })}>
              <option value="auto">{t("look.computer")}</option>
              {LANGUAGES.map((code) => (
                <option key={code} value={code}>
                  {languageName(code)}
                </option>
              ))}
            </select>
          </Row>
        </div>
      </section>

      <section aria-labelledby="settings-updates">
        <h2 id="settings-updates">{t("updates.title")}</h2>
        <div className="card rows">
          {UPDATES.map((id) => (
            <Row key={id} label title={t(`updates.${id}`)} text={t(id === "tray" && screen?.trayMissing ? "updates.trayMissing" : `updates.${id}Text`)}>
              <span className="oa-switch">
                <input type="checkbox" role="switch" disabled={!settings} checked={!!settings?.[id]} onChange={(e) => launcher.set({ [id]: e.target.checked })} />
              </span>
            </Row>
          ))}
        </div>
      </section>

      <section aria-labelledby="settings-about">
        <h2 id="settings-about">{t("about.title")}</h2>
        <div className="card settings-about">
          <AppLogo app={LAUNCHER} size={48} />
          <div className="settings-about-text">
            <b>{LAUNCHER.name}</b>
            <Version screen={screen} />
            <span>{t("about.text")}</span>
          </div>
          <div className="settings-links">
            <button className="oa-button oa-button--quiet" onClick={() => visit("https://open-aec.com/")}>
              <B2Icon id="link.open-external" />
              open-aec.com
            </button>
            <button className="oa-button oa-button--quiet" onClick={() => visit(`https://github.com/${LAUNCHER.repo}`)}>
              <GitHubMark />
              {t("about.source")}
            </button>
            <button className="oa-button oa-button--quiet" onClick={() => visit(`https://github.com/${LAUNCHER.repo}/issues/new`)}>
              <B2Icon id="ui.feedback" />
              {t("about.feedback")}
            </button>
            <button className="oa-button oa-button--quiet" onClick={() => visit(LICENSE)}>
              <B2Icon id="link.open-external" />
              {t("about.license")}
            </button>
          </div>
        </div>
      </section>
    </main>
  );
}

function Version({ screen }: { screen: Screen | null }) {
  const { t } = useTranslation("settings");
  if (!screen) return null;
  const { version, latest, status, ready, work } = screen.launcher;
  if (work) return <Progress work={work} />;
  const now = t("about.version", { version });
  if (status === "installed") return <span className="settings-current">{`${now} · ${t("about.current")}`}</span>;
  if (status !== "updateAvailable") return <span>{now}</span>;
  return (
    <span>
      {`${now} · ${t("about.available", { version: latest })} `}
      {ready && (
        <button className="oa-button oa-button--primary oa-button--compact" onClick={launcher.updateLauncher}>
          {t("about.update")}
        </button>
      )}
    </span>
  );
}
