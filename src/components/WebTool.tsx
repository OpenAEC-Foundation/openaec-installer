import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import type { App } from "../data/catalog";
import { visit } from "../lib/tauri";
import { connectFiles, frameUrl } from "../lib/webFiles";
import B2Icon from "./B2Icon";
import "./WebTool.css";

/**
 * Een webtool in een tabblad. Hij draait in een frame; een tabblad op de achtergrond
 * blijft bestaan, dus wat iemand daar deed, staat er nog. De balk erboven herlaadt hem,
 * of opent hem in de browser.
 */
export default function WebTool({ app, hidden }: { app: App; hidden: boolean }) {
  const { t } = useTranslation();
  // Een frame van een ander adres is niet te herladen; een nieuw frame wel.
  const [load, setLoad] = useState(0);
  const [loading, setLoading] = useState(true);
  const [problem, setProblem] = useState<string | null>(null);
  const disconnect = useRef<(() => void) | undefined>(undefined);
  useEffect(() => () => disconnect.current?.(), []);
  const url = app.webUrl!;

  return (
    <div className="webtool" hidden={hidden}>
      <div className="webtool-bar">
        <button
          className="oa-icon-button"
          title={t("tabs.reload")}
          aria-label={t("tabs.reload")}
          onClick={() => {
            setLoading(true);
            setLoad(load + 1);
          }}
        >
          <B2Icon id="view.web-reload" />
        </button>
        <span className="oa-truncate" title={url}>
          {url}
        </span>
        {loading && <span>{t("tabs.loading")}</span>}
        <button className="oa-icon-button" title={t("tabs.openExternal")} aria-label={t("tabs.openExternal")} onClick={() => visit(url)}>
          <B2Icon id="link.open-external" />
        </button>
      </div>
      {problem && (
        <div className="oa-banner oa-banner--error" role="alert">
          <B2Icon id="status.error" />
          <span>{t("webFiles.failed", { detail: problem })}</span>
          <button className="oa-icon-button" title={t("close")} aria-label={t("close")} onClick={() => setProblem(null)}>
            <B2Icon id="ui.close" />
          </button>
        </div>
      )}
      <iframe
        key={load}
        src={frameUrl(app, load)}
        title={app.name}
        allow="clipboard-read; clipboard-write; fullscreen"
        onLoad={(e) => {
          disconnect.current?.();
          disconnect.current = connectFiles(e.currentTarget, app, setProblem);
          setLoading(false);
        }}
      />
    </div>
  );
}
