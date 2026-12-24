import { useEffect, useRef, useState } from "react";
import B2Icon from "./B2Icon";
import "./Menu.css";

export interface MenuAction {
  id: string;
  label: string;
  icon: string;
  run: () => void;
  danger?: boolean;
  disabled?: boolean;
  /** Een streep boven deze keuze. */
  separate?: boolean;
}

/** De knop met drie puntjes en zijn menu. Pijltjes lopen erdoor, Escape sluit. */
export default function Menu({ label, actions }: { label: string; actions: MenuAction[] }) {
  // Bij te weinig ruimte onder de knop gaat het menu naar boven open.
  const [open, setOpen] = useState<"down" | "up" | null>(null);
  const root = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);

  useEffect(() => {
    if (!open) return;
    const items = () => [...(root.current?.querySelectorAll<HTMLButtonElement>(".oa-menu button:not(:disabled)") ?? [])];
    items()[0]?.focus();
    const outside = (e: MouseEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(null);
    };
    const keys = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setOpen(null);
        button.current?.focus();
      } else if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const list = items();
        const at = list.indexOf(document.activeElement as HTMLButtonElement);
        list[(at + (e.key === "ArrowDown" ? 1 : -1) + list.length) % list.length]?.focus();
      } else if (e.key === "Tab") {
        setOpen(null);
      }
    };
    document.addEventListener("mousedown", outside);
    document.addEventListener("keydown", keys);
    return () => {
      document.removeEventListener("mousedown", outside);
      document.removeEventListener("keydown", keys);
    };
  }, [open]);

  const toggle = () => {
    if (open) return setOpen(null);
    const below = window.innerHeight - (button.current?.getBoundingClientRect().bottom ?? 0);
    setOpen(below < actions.length * 28 + 32 ? "up" : "down");
  };

  return (
    <div className="menu" ref={root}>
      <button ref={button} className="oa-icon-button" title={label} aria-label={label} aria-haspopup="menu" aria-expanded={!!open} onClick={toggle}>
        <Dots />
      </button>
      {open && (
        <div className={`oa-menu menu-list menu-list--${open}`} role="menu">
          {actions.map((action) => (
            <div key={action.id} role="none">
              {action.separate && <hr />}
              <button
                role="menuitem"
                className={action.danger ? "oa-danger" : undefined}
                disabled={action.disabled}
                onClick={() => {
                  setOpen(null);
                  action.run();
                }}
              >
                <B2Icon id={action.icon} />
                {action.label}
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

/** Drie losse puntjes: `ui.more` uit de set heeft er een kader om, en dat lijkt zo klein op een teken dat ontbreekt. */
function Dots() {
  return (
    <svg className="oa-icon" width={20} height={20} viewBox="0 0 20 20" fill="currentColor" aria-hidden="true">
      <circle cx="4" cy="10" r="1.6" />
      <circle cx="10" cy="10" r="1.6" />
      <circle cx="16" cy="10" r="1.6" />
    </svg>
  );
}
