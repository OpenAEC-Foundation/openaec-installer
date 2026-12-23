import { useTranslation } from "react-i18next";
import type { CatalogTool } from "../data/catalog";
import { fileName, type IfcxOpener } from "../lib/openFile";
import B2Icon from "./B2Icon";
import Modal from "./Modal";
import { ToolLogo } from "./ToolCard";
import "./OpenFileDialog.css";

interface OpenFileDialogProps {
  /** Het bestand waarop de gebruiker dubbelklikte. */
  path: string;
  openers: IfcxOpener[];
  error: string | null;
  onChoose: (tool: CatalogTool) => void;
  onClose: () => void;
}

/** Na een dubbelklik op een `.ifcx`: met welke tool gaat het bestand open? */
export default function OpenFileDialog({ path, openers, error, onChoose, onClose }: OpenFileDialogProps) {
  const { t } = useTranslation();
  return (
    <Modal
      open
      onClose={onClose}
      title={t("openFile.title")}
      width={440}
      footer={
        <button className="oa-button" onClick={onClose}>
          {t("cancel")}
        </button>
      }
    >
      <div className="open-file">
        <p className="open-file-name" title={path}>
          {fileName(path)}
        </p>
        {openers.length === 0 ? (
          <p>{t("openFile.none")}</p>
        ) : (
          <ul className="open-file-list">
            {openers.map(({ tool, outdated }, index) => (
              <li key={tool.id}>
                <button
                  className="open-file-tool"
                  disabled={outdated}
                  autoFocus={index === 0 && !outdated}
                  onClick={() => onChoose(tool)}
                >
                  <ToolLogo tool={tool} size={32} />
                  <span>{tool.name}</span>
                  {outdated ? <small>{t("openFile.outdated")}</small> : <B2Icon id="software.launch" />}
                </button>
              </li>
            ))}
          </ul>
        )}
        {error && (
          <p className="open-file-error" role="alert">
            {error}
          </p>
        )}
      </div>
    </Modal>
  );
}
