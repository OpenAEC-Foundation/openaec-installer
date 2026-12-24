import { useTranslation } from "react-i18next";
import { inLanguage, type App } from "../data/catalog";
import type { AppState, Problem } from "../lib/launcher";
import { AppButtons } from "./AppCard";
import AppLogo from "./AppLogo";
import AppMessage from "./AppMessage";
import Dialog from "./Dialog";
import "./AppDetails.css";

interface AppDetailsProps {
  app: App;
  state: AppState | null;
  everywhere: Problem | null;
  onOpenTab: (app: App) => void;
  onClose: () => void;
}

/** Alles over één app: hoe ze eruitziet, wat ze doet en welke versie er is. */
export default function AppDetails({ app, state, everywhere, onOpenTab, onClose }: AppDetailsProps) {
  const { t, i18n } = useTranslation();
  const facts: [string, string][] = [];
  if (app.kind === "desktop" && state) {
    facts.push([t("details.version"), state.version ?? t(state.copies.length ? "details.unknown" : "details.notInstalled")]);
    const released = state.publishedAt && new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(new Date(state.publishedAt));
    if (state.latest) facts.push([t("details.latest"), [state.latest, released].filter(Boolean).join(", ")]);
    if (state.size) facts.push([t("details.size"), `${Math.max(1, Math.round(state.size / 1e6))} MB`]);
    if (state.copies.length > 1) facts.push([t("details.copies"), state.copies.map((copy) => t(`details.${copy.scope}`, { version: copy.version ?? "?" })).join(", ")]);
  }
  facts.push([t("home.by"), app.author ?? "OpenAEC"]);
  if (app.stage) facts.push([t("details.stage"), t(`stage.${app.stage}`)]);

  return (
    <Dialog title={app.name} width={620} onClose={onClose}>
      <div className="app-details">
        {app.preview && <img src={app.preview} alt="" />}
        <div className="app-details-head">
          <AppLogo app={app} size={48} />
          <p>{inLanguage(app.description, i18n.language)}</p>
          <div className="app-buttons">
            <AppButtons app={app} state={state} onOpenTab={onOpenTab} />
          </div>
        </div>
        <AppMessage app={app} state={state} everywhere={everywhere} />
        <dl>
          {facts.map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      </div>
    </Dialog>
  );
}
