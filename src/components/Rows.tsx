import type { ReactNode } from "react";
import "./Rows.css";

/** Eén instelling. Met `label` hoort de hele rij bij de schakelaar. */
export function Row({ title, text, label, children }: { title: string; text?: string; label?: boolean; children: ReactNode }) {
  const Element = label ? "label" : "div";
  return (
    <Element className="row">
      <span className="row-text">
        <b>{title}</b>
        {text && <span>{text}</span>}
      </span>
      {children}
    </Element>
  );
}

interface ChoiceProps<T extends string> {
  name: string;
  options: readonly T[];
  /** Nog niet bekend: dan is er niets te kiezen. */
  value?: T;
  text: (option: T) => string;
  onChoose: (option: T) => void;
}

/** Eén van een paar mogelijkheden, die allemaal te zien zijn. */
export function Choice<T extends string>({ name, options, value, text, onChoose }: ChoiceProps<T>) {
  return (
    <div className="bar-group" role="group" aria-label={name}>
      {options.map((option) => (
        <button key={option} disabled={!value} aria-pressed={option === value} onClick={() => onChoose(option)}>
          {text(option)}
        </button>
      ))}
    </div>
  );
}
