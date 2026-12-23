import { useTranslation } from "react-i18next";
import type { CatalogTool } from "../data/catalog";
import { oldestVersion } from "../lib/status";
import type { ToolState } from "../lib/useTools";
import Modal from "./Modal";
import ToolLogo from "./ToolLogo";
import { ToolButtons, ToolMessage, type ToolActions } from "./ToolCard";
import "./ToolDetails.css";

interface ToolDetailsProps {
  tool: CatalogTool;
  state: ToolState;
  actions: ToolActions;
  onClose: () => void;
}

/** Alles over één tool: hoe hij eruitziet, wat hij doet en welke versie er is. */
export default function ToolDetails({ tool, state, actions, onClose }: ToolDetailsProps) {
  const { t, i18n } = useTranslation();
  const lang = i18n.language?.startsWith("en") ? "en" : "nl";
  const { release } = state;
  const size = release?.assetSize ? `${Math.round(release.assetSize / 1e6)} MB` : null;
  const released = release?.publishedAt ? new Intl.DateTimeFormat(i18n.language, { dateStyle: "long" }).format(new Date(release.publishedAt)) : null;
  const facts: [string, string][] = [];
  if (tool.kind === "desktop") {
    facts.push([t("details.version"), oldestVersion(state.installed) ?? t("details.notInstalled")]);
    if (release?.ok && release.version) facts.push([t("details.latest"), [release.version, released].filter(Boolean).join(", ")]);
    if (size) facts.push([t("details.size"), size]);
  }
  facts.push([t("home.by"), tool.author ?? "OpenAEC"]);
  if (tool.stage) facts.push([t("details.stage"), t(`stage.${tool.stage}`)]);

  return (
    <Modal open onClose={onClose} title={tool.name} width={620} className="tool-details">
      {tool.preview && <img className="tool-details-shot" src={tool.preview} alt="" />}
      <div className="tool-details-body">
        <div className="tool-details-head">
          <ToolLogo tool={tool} size={48} />
          <p>{tool.description[lang]}</p>
          <div className="tool-buttons">
            <ToolButtons tool={tool} state={state} actions={actions} />
          </div>
        </div>
        <ToolMessage tool={tool} state={state} />
        <dl>
          {facts.map(([label, value]) => (
            <div key={label}>
              <dt>{label}</dt>
              <dd>{value}</dd>
            </div>
          ))}
        </dl>
      </div>
    </Modal>
  );
}
