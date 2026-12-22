import { invoke } from "@tauri-apps/api/core";

const origin = "https://open-heatloss-studio.open-aec.com";
const protocol = "openaec.heatloss.save.v1";
interface Saved { name: string }

/** A fresh channel per frame load. The native paths never leave the host. */
export function connectHeatloss(frame: HTMLIFrameElement, toolId: string) {
  if (toolId !== "open-heatloss-studio" || new URL(frame.src).origin !== origin ||
      !frame.contentWindow) return;
  const { port1, port2 } = new MessageChannel();

  let busy = false;
  port1.onmessage = async ({ data, ports }) => {
    const reply = ports[0];
    if (!reply) return;
    const open = data?.action === "open";
    if (busy || !frame.isConnected || frame.closest("[hidden]") ||
        (!open && (typeof data?.id !== "string" || typeof data?.json !== "string" ||
        typeof data?.suggested !== "string" || typeof data.saveAs !== "boolean"))) {
      reply.postMessage({ error: "Opslaan is nu niet beschikbaar." });
      reply.close();
      return;
    }
    busy = true;
    try {
      if (open) {
        const opened = await invoke("heatloss_open");
        reply.postMessage({ opened });
        return;
      }
      const file = await invoke<Saved | null>("heatloss_save", {
        token: data.id, saveAs: data.saveAs,
        suggested: data.suggested, json: data.json,
      });
      reply.postMessage({ name: file?.name ?? null });
    } catch (error) {
      reply.postMessage({ error: String(error) });
    } finally {
      busy = false;
      reply.close();
    }
  };
  frame.contentWindow.postMessage({ type: protocol, open: true }, origin, [port2]);
  return () => port1.close();
}
