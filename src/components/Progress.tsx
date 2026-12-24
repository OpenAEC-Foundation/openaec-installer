import { useTranslation } from "react-i18next";
import type { Work } from "../lib/launcher";

/** Hoe ver het is. Zonder bekende grootte loopt de balk heen en weer. */
export default function Progress({ work }: { work: Work }) {
  const { t } = useTranslation();
  const part = work.step === "downloading" && work.total ? Math.min(100, Math.round((work.received / work.total) * 100)) : null;
  const label = t(`work.${work.step}`) + (part === null ? "" : ` ${part}%`);
  return (
    <div className="app-progress" role="progressbar" aria-label={label} aria-valuenow={part ?? undefined}>
      <span>{label}</span>
      <div className="oa-progress">
        <span className={part === null ? "indeterminate" : undefined} style={part === null ? undefined : { width: `${part}%` }} />
      </div>
    </div>
  );
}
