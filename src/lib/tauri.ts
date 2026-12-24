import { getCurrentWindow } from "@tauri-apps/api/window";
import { openUrl } from "@tauri-apps/plugin-opener";

/** In een gewone browser (tijdens het ontwikkelen) is er geen launcher om mee te praten. */
export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export const appWindow = inTauri ? getCurrentWindow() : null;

/** Open een pagina in de browser van de gebruiker. */
export const visit = (url: string) => void openUrl(url).catch(() => {});
