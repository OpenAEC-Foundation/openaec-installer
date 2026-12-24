import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { LAUNCHER } from "../data/catalog";
import { LANGUAGES, languageName } from "../i18n/config";
import { launcher, type Screen } from "../lib/launcher";
import { TEXT_SIZES, THEMES, type Preferences } from "../lib/preferences";
import { visit } from "../lib/tauri";
import AppLogo from "./AppLogo";
import B2Icon, { GitHubMark } from "./B2Icon";
import PageHead from "./PageHead";
import Progress from "./Progress";
import "./SettingsView.css";

const UPDATES = ["automatic", "notify", "tray"] as const;
const LICENSE = "https://creativecommons.org/licenses/by-sa/4.0/";

interface SettingsViewProps {
  hidden: boolean;
  preferences: Preferences;
  onChange: (next: (now: Preferences) => Partial<Preferences>) => void;
  screen: Screen | null;
}

/** De instellingen. Elke keuze geldt meteen, dus er is niets om op te slaan. */
export default function SettingsView({ hidden, preferences, onChange, screen }: SettingsViewProps) {
  const { t } = useTranslation("settings");

  return (
    <main className="page settings" hidden={hidden}>
      <PageHead title={t("title")} />

      <section aria-labelledby="settings-theme">
        <h2 id="settings-theme">{t("theme.title")}</h2>
        <div className="settings-themes" role="radiogroup" aria-labelledby="settings-theme">
          {THEMES.map((theme) => (
            <label key={theme} className="settings-theme">
              <input type="radio" name="theme" checked={preferences.theme === theme} onChange={() => onChange(() => ({ theme }))} />
              <Miniature theme={theme} />
              <span>{t(`theme.${theme}`)}</span>
            </label>
          ))}
        </div>
      </section>

      <section aria-labelledby="settings-reading">
        <h2 id="settings-reading">{t("reading.title")}</h2>
        <div className="card settings-rows">
          <Row title={t("reading.textSize")}>
            <div className="bar-group" role="group" aria-label={t("reading.textSize")}>
              {TEXT_SIZES.map((textSize) => (
                <button key={textSize} aria-pressed={preferences.textSize === textSize} onClick={() => onChange(() => ({ textSize }))}>
                  {t(`reading.${textSize}`)}
                </button>
              ))}
            </div>
          </Row>
          <Row title={t("reading.language")}>
            <select className="oa-field" aria-label={t("reading.language")} value={preferences.language} onChange={(e) => onChange(() => ({ language: e.target.value }))}>
              <option value="auto">{t("reading.computer")}</option>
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
        <div className="card settings-rows">
          {UPDATES.map((id) => (
            <Row key={id} label title={t(`updates.${id}`)} text={t(id === "tray" && screen?.trayMissing ? "updates.trayMissing" : `updates.${id}Text`)}>
              <span className="oa-switch">
                <input type="checkbox" role="switch" disabled={!screen} checked={!!screen?.settings[id]} onChange={(e) => launcher.set({ [id]: e.target.checked })} />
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

/** Eén instelling. Met `label` hoort de hele rij bij de schakelaar. */
function Row({ title, text, label, children }: { title: string; text?: string; label?: boolean; children: ReactNode }) {
  const Element = label ? "label" : "div";
  return (
    <Element className="settings-row">
      <span className="settings-row-text">
        <b>{title}</b>
        {text && <span>{text}</span>}
      </span>
      {children}
    </Element>
  );
}

/** De launcher in het klein, in de kleuren van het thema zelf. */
function Miniature({ theme }: { theme: Preferences["theme"] }) {
  return (
    <span className="miniature" data-oa-theme={theme} aria-hidden="true">
      <span className="miniature-bar">
        <i />
        <i />
      </span>
      {[0, 1, 2, 3].map((n) => (
        <span key={n} className="miniature-card">
          <i />
          <i />
        </span>
      ))}
    </span>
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
