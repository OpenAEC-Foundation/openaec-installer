import { invoke } from "@tauri-apps/api/core";

const origin = "https://open-heatloss-studio.open-aec.com";
const protocol = "openaec.heatloss.save.v1";
interface Saved { token: string; name: string }

/** A fresh channel per frame load. The native tokens never leave the host. */
export function connectHeatloss(frame: HTMLIFrameElement, toolId: string) {
  if (toolId !== "open-heatloss-studio" || new URL(frame.src).origin !== origin ||
      !frame.contentWindow) return;
  const { port1, port2 } = new MessageChannel();
  const files = new Map<string, string>();
  let busy = false;
  port1.onmessage = async ({ data, ports }) => {
    const reply = ports[0];
    if (!reply) return;
    if (busy || !frame.isConnected || frame.closest("[hidden]") ||
        typeof data?.id !== "string" || typeof data?.json !== "string" ||
        typeof data?.suggested !== "string" || typeof data.saveAs !== "boolean") {
      reply.postMessage({ error: "Opslaan is nu niet beschikbaar." });
      reply.close();
      return;
    }
    busy = true;
    try {
      const file = await invoke<Saved | null>("heatloss_save", {
        token: files.get(data.id) ?? null, saveAs: data.saveAs,
        suggested: data.suggested, json: data.json,
      });
      if (file) files.set(data.id, file.token);
      reply.postMessage({ name: file?.name ?? null });
    } catch (error) {
      reply.postMessage({ error: String(error) });
    } finally {
      busy = false;
      reply.close();
    }
  };
  frame.contentWindow.postMessage({ type: protocol }, origin, [port2]);
  return () => port1.close();
}
