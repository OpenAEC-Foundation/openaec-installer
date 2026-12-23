/** Verbinden met AI: hoe het is ingesteld, en de knoppen om dat te veranderen. */
import { useCallback, useEffect, useState } from "react";
import { DESKTOP_TOOLS } from "../data/catalog";
import { getAiStatus, setAiApp, setAiClient, setAiEnabled, type AiStatus } from "./api";
import type { Tools } from "./useTools";

export function useAi({ installed, known }: Tools) {
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const change = useCallback(async (action: Promise<AiStatus>) => {
    try {
      setStatus(await action);
      setError(null);
    } catch (e) {
      setError(String(e));
    }
  }, []);

  // Na elke scan: de AI-verbinding werkt altijd met wat er nu geïnstalleerd is,
  // ook als niemand het scherm voor AI opent.
  useEffect(() => {
    if (!known) return;
    void change(
      getAiStatus(
        DESKTOP_TOOLS.flatMap(({ id, name }) => {
          const exe = installed[id]?.exePath;
          return exe ? [{ id, name, exe }] : [];
        }),
      ),
    );
  }, [installed, known, change]);

  return {
    status,
    error,
    enable: (on: boolean) => change(setAiEnabled(on)),
    allowApp: (id: string, allowed: boolean) => change(setAiApp(id, allowed)),
    connect: (client: string, on: boolean) => change(setAiClient(client, on)),
  };
}

export type Ai = ReturnType<typeof useAi>;
