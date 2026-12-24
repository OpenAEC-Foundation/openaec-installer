import { useState } from "react";
import { useTranslation } from "react-i18next";
import { LAUNCHER, appById } from "../data/catalog";
import { useClock } from "../i18n/useClock";
import { problemMessage } from "../lib/message";
import type { Ai } from "../lib/useAi";
import AppLogo from "./AppLogo";
import B2Icon from "./B2Icon";
import Dialog from "./Dialog";
import PageHead from "./PageHead";
import "./AiView.css";

/**
 * Verbinden met AI. Eén schakelaar voor alles; daaronder hoe een agent zichzelf verbindt,
 * de AI-programma's op deze computer, en per app of een AI erbij mag. De launcher hoort
 * daar zelf ook bij.
 */
export default function AiView({ hidden, ai }: { hidden: boolean; ai: Ai }) {
  const { t } = useTranslation();
  const clock = useClock();
  const [copied, setCopied] = useState<string | null>(null);
  // Een AI-programma leest zijn instellingen alleen bij het starten.
  const [restart, setRestart] = useState<string | null>(null);
  const { status } = ai;
  const problem = ai.problem && problemMessage(ai.problem, clock);

  const copy = async (text: string) => {
    await navigator.clipboard.writeText(text);
    setCopied(text);
    setTimeout(() => setCopied(null), 2000);
  };

  return (
    <main className="page" hidden={hidden}>
      <PageHead title={t("ai.title")} text={t("ai.text")}>
        <label className="oa-switch">
          <span>{t(status?.enabled ? "ai.on" : "ai.off")}</span>
          <input type="checkbox" role="switch" aria-label={t("ai.title")} checked={!!status?.enabled} disabled={!status} onChange={(e) => void ai.enable(e.target.checked)} />
        </label>
      </PageHead>
      {problem && (
        <div className="oa-banner oa-banner--error" role="alert">
          <B2Icon id="status.error" />
          <span>{t(problem.key, problem.params)}</span>
        </div>
      )}

      {status?.asks && (
        <Dialog
          title={t("ai.ask", { name: status.asks })}
          onClose={() => void ai.answer(false)}
          actions={
            <>
              <button className="oa-button" onClick={() => void ai.answer(false)}>
                {t("ai.denyAgent")}
              </button>
              <button className="oa-button oa-button--primary" onClick={() => void ai.answer(true)}>
                {t("ai.allowAgent")}
              </button>
            </>
          }
        >
          <p>{t("ai.askText", { name: status.asks })}</p>
        </Dialog>
      )}

      {status && (
        <section aria-labelledby="ai-agent" className="card ai-agent">
          <h2 id="ai-agent">{t("ai.agent")}</h2>
          <p className="ai-note">{t("ai.agentText")}</p>
          <pre>{status.prompt}</pre>
          <button className="oa-button oa-button--primary" onClick={() => void copy(status.prompt)}>
            {t(copied === status.prompt ? "ai.copied" : "ai.copy")}
          </button>
        </section>
      )}

      {status?.enabled && (
        <>
          <section aria-labelledby="ai-clients">
            <h2 id="ai-clients">{t("ai.clients")}</h2>
            {status.clients.length === 0 && <p className="ai-note">{t("ai.noClients")}</p>}
            <ul className="card-grid">
              {status.clients.map(({ id, name, connected }) => (
                <li key={id} className="card ai-client">
                  <span className="app-name">{name}</span>
                  <span className={connected ? "ai-connected" : "ai-note"}>{restart === id && connected ? t("ai.restart", { name }) : t(connected ? "ai.connected" : "ai.notConnected")}</span>
                  <button
                    className="oa-button"
                    onClick={() => {
                      setRestart(id);
                      void ai.connect(id, !connected);
                    }}
                  >
                    {t(connected ? "ai.disconnect" : "ai.connect")}
                  </button>
                </li>
              ))}
              <li className="card ai-client">
                <span className="app-name">{t("ai.other")}</span>
                <span className="ai-note">{t("ai.otherText")}</span>
                <button className="oa-button" title={status.config} onClick={() => void copy(status.config)}>
                  {t(copied === status.config ? "ai.copied" : "ai.copy")}
                </button>
              </li>
            </ul>
          </section>

          <section aria-labelledby="ai-apps">
            <h2 id="ai-apps">{t("ai.apps")}</h2>
            <ul className="card-grid">
              {status.apps.map(({ id, allowed, supported }) => {
                const app = id === LAUNCHER.id ? LAUNCHER : appById(id);
                if (!app) return null;
                const note = !supported ? t("ai.unsupported") : app === LAUNCHER ? t("ai.launcher") : null;
                return (
                  <li key={id} className="card ai-app">
                    <AppLogo app={app} size={40} />
                    <span className="app-text">
                      <span className="app-name">{app.name}</span>
                      {note && <span className="ai-note">{note}</span>}
                    </span>
                    {supported && (
                      <label className="oa-switch">
                        <input type="checkbox" role="switch" aria-label={t("ai.allow", { name: app.name })} checked={allowed} onChange={(e) => void ai.allowApp(id, e.target.checked)} />
                      </label>
                    )}
                  </li>
                );
              })}
            </ul>
          </section>
        </>
      )}
    </main>
  );
}
