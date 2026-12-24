import { useState } from "react";
import { useTranslation } from "react-i18next";
import { LAUNCHER, appById } from "../data/catalog";
import { useClock } from "../i18n/useClock";
import { problemMessage } from "../lib/message";
import { pickFolder } from "../lib/huisstijl";
import { WHEN_CLOSED, type Ai, type AiStatus } from "../lib/useAi";
import AppLogo from "./AppLogo";
import B2Icon, { Plus } from "./B2Icon";
import Dialog from "./Dialog";
import PageHead from "./PageHead";
import { Choice, Row } from "./Rows";
import "./AiView.css";

/**
 * AI in je apps: de AI-programma's die verbonden zijn, met een plus voor een volgend, en
 * per app of een AI erbij mag. Het eerste programma verbinden zet AI aan.
 */
export default function AiView({ hidden, ai }: { hidden: boolean; ai: Ai }) {
  const { t } = useTranslation();
  const clock = useClock();
  const [adding, setAdding] = useState(false);
  // Een AI-programma leest zijn instellingen alleen bij het starten.
  const [restart, setRestart] = useState<string | null>(null);
  const { status } = ai;
  const problem = ai.problem && problemMessage(ai.problem, clock);

  return (
    <main className="page" hidden={hidden}>
      <PageHead title={t("ai.title")} text={t("ai.text")}>
        {status?.enabled && (
          <button className="oa-button" onClick={() => void ai.enable(false)}>
            {t("ai.turnOff")}
          </button>
        )}
      </PageHead>
      {problem && (
        <div className="oa-banner oa-banner--error" role="alert">
          <B2Icon id="status.error" />
          <span>{t(problem.key, problem.params)}</span>
        </div>
      )}

      {status && (
        <section aria-labelledby="ai-clients">
          <h2 id="ai-clients">{t("ai.clients")}</h2>
          <ul className="card-grid">
            {status.clients
              .filter((client) => client.connected)
              .map(({ id, name }) => (
                <li key={id} className="card ai-row">
                  <span className="app-text">
                    <span className="app-name">{name}</span>
                    <span className={restart === id ? "ai-note" : "ai-connected"}>{restart === id ? t("ai.restart", { name }) : t("ai.connected")}</span>
                  </span>
                  <button className="oa-button oa-button--quiet" aria-label={t("ai.disconnectName", { name })} onClick={() => void ai.connect(id, false)}>
                    {t("ai.disconnect")}
                  </button>
                </li>
              ))}
            <li>
              <button className="card ai-add" onClick={() => setAdding(true)}>
                <Plus />
                {t("ai.add")}
              </button>
            </li>
          </ul>
        </section>
      )}

      {status?.enabled && (
        <section aria-labelledby="ai-apps">
          <h2 id="ai-apps">{t("ai.apps")}</h2>
          <ul className="card-grid">
            {status.apps.map(({ id, allowed, supported }) => {
              const app = id === LAUNCHER.id ? LAUNCHER : appById(id);
              if (!app) return null;
              const note = !supported ? t("ai.unsupported") : app === LAUNCHER ? t("ai.launcher") : null;
              return (
                <li key={id} className="card ai-row">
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
      )}

      {status?.enabled && <Work ai={ai} status={status} />}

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

      {status && adding && !status.asks && (
        <AddProgram
          status={status}
          onClose={() => setAdding(false)}
          onConnect={(id) => {
            setRestart(id);
            setAdding(false);
            void ai.connect(id, true);
          }}
          // Zolang AI uit staat, laat de launcher zo'n programma niet binnen.
          onByHand={() => void (status.enabled || ai.enable(true))}
        />
      )}
    </main>
  );
}

const FOLDERS = ["readFolder", "writeFolder"] as const;

/** Wat er gebeurt als een app dicht is, en in welke mappen een AI werkt. */
function Work({ ai, status: { work, keepToFolders } }: { ai: Ai; status: AiStatus }) {
  const { t } = useTranslation();

  const pick = async (id: (typeof FOLDERS)[number]) => {
    const folder = await pickFolder();
    if (folder) void ai.work({ ...work, [id]: folder });
  };

  return (
    <>
      <section aria-labelledby="ai-closed">
        <h2 id="ai-closed">{t("ai.closed")}</h2>
        <Choice name={t("ai.closed")} options={WHEN_CLOSED} value={work.whenAppClosed} text={(when) => t(`ai.when.${when}`)} onChoose={(whenAppClosed) => void ai.work({ ...work, whenAppClosed })} />
      </section>
      {keepToFolders.length > 0 && (
        <section aria-labelledby="ai-folders">
          <h2 id="ai-folders">{t("ai.folders", { apps: keepToFolders.join(", ") })}</h2>
          <div className="card rows">
            {FOLDERS.map((id) => (
              <Row key={id} title={t(`ai.${id}`)}>
                <span className="ai-folder">
                  <bdi>{work[id] || t("ai.documents")}</bdi>
                  {work[id] && (
                    <button className="oa-button oa-button--quiet" onClick={() => void ai.work({ ...work, [id]: "" })}>
                      {t("ai.resetFolder")}
                    </button>
                  )}
                  <button className="oa-button" aria-label={`${t(`ai.${id}`)}: ${t("ai.pickFolder")}`} onClick={() => void pick(id)}>
                    {t("ai.pickFolder")}
                  </button>
                </span>
              </Row>
            ))}
          </div>
        </section>
      )}
    </>
  );
}

interface AddProgramProps {
  status: AiStatus;
  onClose: () => void;
  onConnect: (id: string) => void;
  /** De gebruiker zet de verbinding zelf in zijn AI-programma. */
  onByHand: () => void;
}

/** Wat er op deze computer staat, met één klik. Elk ander programma verbindt zichzelf. */
function AddProgram({ status, onClose, onConnect, onByHand }: AddProgramProps) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState<string | null>(null);
  const found = status.clients.filter((client) => !client.connected);

  const copy = async (text: string) => {
    await navigator.clipboard.writeText(text);
    setCopied(text);
    setTimeout(() => setCopied(null), 2000);
  };

  return (
    <Dialog title={t("ai.add")} onClose={onClose} width={520}>
      <section className="ai-found">
        <h3>{t("ai.found")}</h3>
        {found.length === 0 && <p className="ai-note">{t("ai.noneFound")}</p>}
        <ul>
          {found.map(({ id, name }) => (
            <li key={id}>
              <span className="app-name">{name}</span>
              <button className="oa-button" aria-label={t("ai.connectName", { name })} onClick={() => onConnect(id)}>
                {t("ai.connect")}
              </button>
            </li>
          ))}
        </ul>
      </section>

      <section className="ai-other">
        <h3>{t("ai.other")}</h3>
        <p className="ai-note">{t("ai.otherText")}</p>
        <pre>{status.prompt}</pre>
        <button className="oa-button" onClick={() => void copy(status.prompt)}>
          {t(copied === status.prompt ? "ai.copied" : "ai.copyMessage")}
        </button>
        <p className="ai-note">
          {t("ai.byHand")}{" "}
          <button
            className="ai-link"
            title={status.config}
            onClick={() => {
              onByHand();
              void copy(status.config);
            }}
          >
            {t(copied === status.config ? "ai.copied" : "ai.copySetting")}
          </button>
        </p>
      </section>
    </Dialog>
  );
}
