import { useTranslation } from "react-i18next";
import { useClock } from "../i18n/useClock";
import type { Screen } from "../lib/launcher";
import "./StatusBar.css";

/** De onderkant van het venster: links hoe het ervoor staat, rechts sinds wanneer dat geldt. */
export default function StatusBar({ screen, updates }: { screen: Screen | null; updates: number }) {
  const { t } = useTranslation();
  const clock = useClock();
  const installed = screen?.apps.filter((app) => app.copies.length > 0).length ?? 0;
  return (
    <footer className="oa-statusbar statusbar">
      {screen?.ready && (
        <>
          <span>{t("status.installed", { count: installed })}</span>
          {updates > 0 && <span className="statusbar-updates">{t("status.updates", { count: updates })}</span>}
        </>
      )}
      <span className="statusbar-end" role="status">
        {screen?.checking ? t("status.checking") : screen?.checkedAt ? t("status.checked", { time: clock(screen.checkedAt) }) : t("status.notChecked")}
      </span>
      {screen && <span>{t("status.version", { version: screen.launcher.version })}</span>}
    </footer>
  );
}
