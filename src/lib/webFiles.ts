/**
 * Bestanden voor webtools. Een webtool mag niet zelf bij bestanden op de computer; de
 * launcher opent en bewaart ze voor hem (`src-tauri/src/desktop/web_files.rs`). Welke
 * webtool dit gebruikt, staat in de catalogus (`files`).
 *
 * Bij elke keer laden krijgt het frame een eigen kanaal. Daarover stuurt het
 * `{action: "open"}` of `{id, json, suggested, saveAs}`, met een poort voor het antwoord:
 * `{opened}`, `{name}` of `{error}`. Paden komen er nooit in voor, ook niet in een fout:
 * wat er misging, ziet alleen de gebruiker.
 *
 * Het frame hoort bij het begin in `formats` welke extensies de launcher kan openen en bewaren,
 * met die voor een nieuw project voorop. Welke het wordt, zegt het met de naam in `suggested`.
 */
import { invoke } from "@tauri-apps/api/core";
import type { App } from "../data/catalog";

/** Het adres in het frame. Een nieuw adres per keer laden voorkomt een oude pagina. */
export function frameUrl(app: App, load: number) {
  const url = new URL(app.webUrl!);
  if (app.files) {
    for (const [name, value] of new URLSearchParams(app.files.query)) url.searchParams.set(name, value);
    url.searchParams.set("reload", String(load));
  }
  return url.href;
}

interface Save {
  id: string;
  json: string;
  suggested: string;
  saveAs: boolean;
}

const isSave = (data: unknown): data is Save => {
  const { id, json, suggested, saveAs } = (data ?? {}) as Partial<Save>;
  return [id, json, suggested].every((part) => typeof part === "string") && typeof saveAs === "boolean";
};

/** Geeft terug hoe je het kanaal weer sluit. */
export function connectFiles(frame: HTMLIFrameElement, app: App, onProblem: (detail: string | null) => void): (() => void) | undefined {
  const { files, webUrl } = app;
  if (!files || !frame.contentWindow) return;
  const { origin } = new URL(webUrl!);
  const { port1, port2 } = new MessageChannel();
  let busy = false;

  const answer = async (data: unknown) => {
    // Een tabblad op de achtergrond mag geen venster openen.
    if (busy || !frame.isConnected || frame.closest("[hidden]")) return { error: "Not available right now." };
    busy = true;
    onProblem(null);
    try {
      if ((data as { action?: string } | null)?.action === "open") return { opened: await invoke("web_file_open", { toolId: app.id }) };
      if (!isSave(data)) return { error: "Unknown request." };
      const { id: token, json, suggested, saveAs } = data;
      const file = await invoke<{ name: string } | null>("web_file_save", { toolId: app.id, token, saveAs, suggested, json });
      return { name: file?.name ?? null };
    } catch (error) {
      onProblem(String(error));
      return { error: "This did not work. The launcher shows why." };
    } finally {
      busy = false;
    }
  };

  port1.onmessage = async ({ data, ports: [reply] }) => {
    if (!reply) return;
    reply.postMessage(await answer(data));
    reply.close();
  };
  frame.contentWindow.postMessage({ type: files.protocol, open: true, formats: files.formats.map((f) => f.extension) }, origin, [port2]);
  return () => port1.close();
}
