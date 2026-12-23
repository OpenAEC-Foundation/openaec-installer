import { useState } from "react";
import { useTranslation } from "react-i18next";
import { toolForTab } from "../lib/tabs";
import type { Ai } from "../lib/useAi";
import ToolLogo from "./ToolLogo";
import "./AiView.css";

/**
 * Verbinden met AI. Eén schakelaar voor alles; daaronder de AI-programma's op
 * deze computer en per app of een AI erbij mag.
 */
export default function AiView({ hidden, ai }: { hidden: boolean; ai: Ai }) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);
  // Een AI-programma leest zijn instellingen alleen bij het starten.
  const [restart, setRestart] = useState<string | null>(null);
  const { status, error } = ai;

  const copy = async () => {
    if (!status) return;
    await navigator.clipboard.writeText(status.config);
    setCopied(true);
    setTimeout(() => setCopied(false), 2000);
  };

  return (
    <main className="home-scroll ai-view" hidden={hidden}>
      <section className="ai-head">
        <div>
          <h1>{t("ai.title")}</h1>
          <p>{t("ai.text")}</p>
        </div>
        <label className="oa-switch">
          <span>{t(status?.enabled ? "ai.on" : "ai.off")}</span>
          <input type="checkbox" role="switch" aria-label={t("ai.title")} checked={!!status?.enabled} disabled={!status} onChange={(e) => void ai.enable(e.target.checked)} />
        </label>
      </section>
      {error && (
        <p className="ai-error" role="alert">
          {error}
        </p>
      )}

      {status?.enabled && (
        <>
          <section aria-labelledby="ai-clients">
            <h2 id="ai-clients">{t("ai.clients")}</h2>
            {status.clients.length === 0 && <p className="ai-note">{t("ai.noClients")}</p>}
            <ul className="tool-grid">
              {status.clients.map((client) => (
                <li key={client.id} className="tool-card ai-client">
                  <span className="tool-name">{client.name}</span>
                  <span className={client.connected ? "ai-connected" : "ai-note"}>
                    {restart === client.id && client.connected ? t("ai.restart", { name: client.name }) : t(client.connected ? "ai.connected" : "ai.notConnected")}
                  </span>
                  <button
                    className="oa-button"
                    onClick={() => {
                      setRestart(client.id);
                      void ai.connect(client.id, !client.connected);
                    }}
                  >
                    {t(client.connected ? "ai.disconnect" : "ai.connect")}
                  </button>
                </li>
              ))}
              <li className="tool-card ai-client">
                <span className="tool-name">{t("ai.other")}</span>
                <span className="ai-note">{t("ai.otherText")}</span>
                <button className="oa-button" title={status.config} onClick={() => void copy()}>
                  {t(copied ? "ai.copied" : "ai.copy")}
                </button>
              </li>
            </ul>
          </section>

          <section aria-labelledby="ai-apps">
            <h2 id="ai-apps">{t("ai.apps")}</h2>
            {status.apps.length === 0 && <p className="ai-note">{t("ai.noApps")}</p>}
            <ul className="tool-grid">
              {status.apps.map(({ id, allowed, supported }) => {
                const tool = toolForTab(id);
                if (!tool) return null;
                return (
                  <li key={id} className="tool-card ai-app">
                    <ToolLogo tool={tool} size={40} />
                    <span className="tool-text">
                      <span className="tool-name">{tool.name}</span>
                      {!supported && <span className="ai-note">{t("ai.unsupported")}</span>}
                    </span>
                    {supported && (
                      <label className="oa-switch">
                        <input type="checkbox" role="switch" aria-label={t("ai.allow", { name: tool.name })} checked={allowed} onChange={(e) => void ai.allowApp(id, e.target.checked)} />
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
