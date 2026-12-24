import type { ReactNode } from "react";

/** De kop van een onderdeel, met rechts een knop of schakelaar voor het geheel. */
export default function PageHead({ title, text, children }: { title: string; text?: string; children?: ReactNode }) {
  return (
    <header className="page-head">
      <div>
        <h1>{title}</h1>
        {text && <p>{text}</p>}
      </div>
      {children}
    </header>
  );
}
