import { useTranslation } from "react-i18next";
import type { App } from "../data/catalog";
import { useClock } from "../i18n/useClock";
import { launcher, type AppState, type Problem } from "../lib/launcher";
import { messageFor } from "../lib/message";
import B2Icon from "./B2Icon";

/** Wat er bij een app te melden is: hoe iets afliep, of waarom iets niet kan. */
export default function AppMessage({ app, state, everywhere }: { app: Pick<App, "id" | "name">; state: AppState | null; everywhere: Problem | null }) {
  const { t } = useTranslation();
  const clock = useClock();
  const message = state && messageFor(app, state, everywhere, clock);
  if (!message) return null;
  return (
    <p className={`app-message app-message--${message.kind}`} role={message.outcome ? "status" : undefined}>
      <span>{t(message.key, message.params)}</span>
      {message.outcome && (
        <button className="oa-icon-button oa-icon-button--small" title={t("close")} aria-label={t("close")} onClick={() => launcher.dismiss(app.id)}>
          <B2Icon id="ui.close" />
        </button>
      )}
    </p>
  );
}
