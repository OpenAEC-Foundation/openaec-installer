import { useEffect, useId, useRef, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import B2Icon from "./B2Icon";
import "./Dialog.css";

interface DialogProps {
  title: string;
  onClose: () => void;
  width?: number;
  /** De knoppen onderaan. */
  actions?: ReactNode;
  children: ReactNode;
}

/** Een venster over het scherm. Toon het om het te openen; Escape sluit. */
export default function Dialog({ title, onClose, width = 440, actions, children }: DialogProps) {
  const { t } = useTranslation();
  const dialog = useRef<HTMLDialogElement>(null);
  const heading = useId();

  useEffect(() => {
    const element = dialog.current;
    if (!element || element.open) return;
    element.showModal();
    // Begin bij het eerste veld, en anders bij het venster zelf in plaats van het kruisje.
    (element.querySelector("input") ?? element).focus();
  }, []);

  return (
    <dialog
      ref={dialog}
      tabIndex={-1}
      className="oa-dialog dialog"
      style={{ width: `min(${width}px, calc(100vw - 32px))` }}
      aria-labelledby={heading}
      onCancel={(e) => {
        e.preventDefault();
        onClose();
      }}
    >
      <header>
        <h2 id={heading} className="oa-heading oa-heading--dialog">
          {title}
        </h2>
        <button className="oa-icon-button" aria-label={t("close")} title={t("close")} onClick={onClose}>
          <B2Icon id="ui.close" />
        </button>
      </header>
      {children}
      {actions && <div className="oa-dialog-actions">{actions}</div>}
    </dialog>
  );
}
