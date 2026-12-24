import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// De huisstijl uit OpenAEC-Blueprint; bij te werken met scripts/sync-openaec.mjs.
import "./openaec/openaec-fonts.css";
import "./openaec/openaec-tokens.css";
import "./openaec/openaec-components.css";
import App from "./App";
import { loadPreferences } from "./lib/preferences";

// Het is een programma, geen webpagina: geen rechtermuisknopmenu en geen toetsen om te
// herladen, te printen of de broncode te zien.
if (import.meta.env.PROD) {
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  document.addEventListener("keydown", (e) => {
    const key = e.key.toLowerCase();
    const command = e.ctrlKey || e.metaKey;
    if (key === "f5" || key === "f12" || (command && ["r", "u", "p"].includes(key)) || (command && e.shiftKey && ["i", "j", "c"].includes(key))) e.preventDefault();
  });
}

void loadPreferences().then((saved) =>
  createRoot(document.getElementById("root")!).render(
    <StrictMode>
      <App saved={saved} />
    </StrictMode>,
  ),
);
