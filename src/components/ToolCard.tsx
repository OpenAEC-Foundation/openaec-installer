import { useTranslation } from "react-i18next";
import type { CatalogTool } from "../data/catalog";
import { allCopies, oldestVersion } from "../lib/status";
import type { ToolState } from "../lib/useTools";
import ToolLogo from "./ToolLogo";
import ToolMenu, { type MenuAction } from "./ToolMenu";
import "./ToolCard.css";

export interface ToolActions {
  onInstall: (tool: CatalogTool) => void;
  /** Stop het wachten tot de tool gesloten is. */
  onCancel: (tool: CatalogTool) => void;
  onLaunch: (tool: CatalogTool) => void;
  /** Open de webversie van de tool binnen de app. */
  onOpenTab: (tool: CatalogTool) => void;
}

/** De knoppen van een tool: installeren, of openen met daarnaast bijwerken; tijdens het werk de voortgang. */
export function ToolButtons({ tool, state, actions }: { tool: CatalogTool; state: ToolState; actions: ToolActions }) {
  const { t } = useTranslation();
  const { status, installed, release, progress, busy, removing, phase } = state;

  if (tool.kind === "web") {
    return (
      <button className="oa-button" onClick={() => actions.onOpenTab(tool)}>
        {t("actions.open")}
      </button>
    );
  }
  if (phase === "waiting") {
    return (
      <button className="oa-button" onClick={() => actions.onCancel(tool)}>
        {t("actions.cancel")}
      </button>
    );
  }
  if (busy) {
    const pct = progress?.total ? Math.min(100, Math.round((progress.downloaded / progress.total) * 100)) : null;
    const label = removing
      ? t("actions.uninstalling")
      : phase === "installing"
        ? t("actions.updating")
        : progress?.done
          ? t("actions.starting")
          : `${t("actions.downloading")}${pct !== null ? ` ${pct}%` : ""}`;
    const known = !removing && !progress?.done && pct !== null;
    return (
      <div className="tool-progress" role="progressbar" aria-label={label} aria-valuenow={known ? pct : undefined}>
        <span>{label}</span>
        <div className="oa-progress">
          <span className={known ? undefined : "indeterminate"} style={known ? { width: `${pct}%` } : undefined} />
        </div>
      </div>
    );
  }
  const canInstall = !!release?.assetUrl;
  return (
    <>
      {installed?.exePath && (
        <button className="oa-button" onClick={() => actions.onLaunch(tool)}>
          {t("actions.launch")}
        </button>
      )}
      {status === "update_available" && canInstall && (
        <button className="oa-button oa-button--primary" onClick={() => actions.onInstall(tool)}>
          {release.version ? t("actions.updateTo", { version: release.version }) : t("actions.update")}
        </button>
      )}
      {status === "not_installed" && canInstall && (
        <button className="oa-button" onClick={() => actions.onInstall(tool)}>
          {t("actions.install")}
        </button>
      )}
    </>
  );
}

/** Wat er over de tool te melden is: een fout, wachten op sluiten, een uitkomst of een aandachtspunt. */
export function ToolMessage({ tool, state }: { tool: CatalogTool; state: ToolState }) {
  const { t, i18n } = useTranslation();
  const { installed, release, status, busy, error, note, phase } = state;
  if (error) return <p className="tool-message tool-message--error">{error}</p>;
  if (phase === "waiting") return <p className="tool-message">{t("update.waiting", { name: tool.name })}</p>;
  if (busy || tool.kind === "web") return null;
  if (note) return <p className="tool-message">{note}</p>;

  if (release && !release.ok) {
    // Bij de GitHub-limiet is "wanneer kan het weer" nuttiger dan "probeer later opnieuw".
    const text =
      release.error === "rate_limited" && release.rateLimitReset
        ? t("errors.rateLimitedUntil", {
            time: new Intl.DateTimeFormat(i18n.language, { timeStyle: "short" }).format(new Date(release.rateLimitReset * 1000)),
          })
        : t([`errors.${release.error}`, "errors.network"]);
    return <p className="tool-message">{text}</p>;
  }
  if (release?.ok && !release.assetUrl) return <p className="tool-message">{t("errors.noInstaller")}</p>;

  const copies = allCopies(installed);
  if (copies.length > 1) {
    const list = copies.map((c) => t(c.scope === "machine" ? "update.copyMachine" : "update.copyUser", { version: c.version ?? "?" })).join(", ");
    return <p className="tool-message">{t("update.duplicate", { count: copies.length, list })}</p>;
  }
  const from = copies.find((c) => c.legacyName)?.legacyName;
  if (from && status === "update_available") return <p className="tool-message">{t("update.renamed", { from, to: tool.name })}</p>;
  return null;
}

interface ToolCardProps {
  tool: CatalogTool;
  state: ToolState;
  actions: ToolActions;
  menu: MenuAction[];
  onDetails: (tool: CatalogTool) => void;
}

/** Eén tool als blok. Een klik op het logo of de naam opent de details. */
export default function ToolCard({ tool, state, actions, menu, onDetails }: ToolCardProps) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language?.startsWith("en") ? "en" : "nl";
  const { installed, release } = state;
  // Staat de tool twee keer op de pc, dan telt de oudste kopie: die bepaalt of er een update is.
  const current = oldestVersion(installed);
  const size = release?.assetSize ? `${Math.max(1, Math.round(release.assetSize / 1e6))} MB` : null;
  const toInstall = !installed && release?.ok && release.assetUrl ? [release.version, size].filter(Boolean).join(" · ") : null;

  return (
    <li className="tool-card">
      <button className="tool-main" onClick={() => onDetails(tool)}>
        <ToolLogo tool={tool} size={64} />
        <span className="tool-text">
          <span className="tool-name">{tool.name}</span>
          <span className="tool-tagline">{tool.tagline[lang]}</span>
          <span className="tool-meta">
            <span>
              {t("home.by")} <b>{tool.author ?? "OpenAEC"}</b>
            </span>
            {current ? (
              <span className="tool-version">
                {t("versions.current")} · <b>{current}</b>
              </span>
            ) : (
              tool.stage && <span>{t(`stage.${tool.stage}`)}</span>
            )}
          </span>
        </span>
      </button>
      <ToolMenu label={t("actions.more", { name: tool.name })} actions={menu} />
      <ToolMessage tool={tool} state={state} />
      <div className="tool-foot">
        {!installed && <span className="tool-version">{toInstall}</span>}
        <div className={installed ? "tool-buttons tool-buttons--wide" : "tool-buttons"}>
          <ToolButtons tool={tool} state={state} actions={actions} />
        </div>
      </div>
    </li>
  );
}
