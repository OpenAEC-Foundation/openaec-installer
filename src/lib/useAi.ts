/** Verbinden met AI: hoe het is ingesteld, en de knoppen om dat te veranderen. */
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Problem, Screen } from "./launcher";
import { inTauri } from "./tauri";

export interface AiStatus {
  /** Een snap is afgesloten van andere programma's: daar werkt AI niet. */
  available: boolean;
  enabled: boolean;
  apps: { id: string; allowed: boolean; supported: boolean }[];
  clients: { id: string; name: string; connected: boolean }[];
  /** Om zelf in een ander AI-programma te plakken. */
  config: string;
  /** Wat je tegen een agent zegt, zodat hij zichzelf verbindt. */
  prompt: string;
  /** De agent die nu toestemming vraagt. */
  asks: string | null;
  work: AiWork;
  /** De apps die zich aan de gekozen mappen houden. */
  keepToFolders: string[];
}

export const WHEN_CLOSED = ["launch", "headless", "error"] as const;

/** Hoe een AI in de apps werkt. */
export interface AiWork {
  whenAppClosed: (typeof WHEN_CLOSED)[number];
  /** Leeg is de map Documenten. */
  readFolder: string;
  writeFolder: string;
}

export function useAi(screen: Screen | null) {
  const [status, setStatus] = useState<AiStatus | null>(null);
  const [problem, setProblem] = useState<Problem | null>(null);

  const ask = useCallback(async (command: string, params?: Record<string, unknown>) => {
    try {
      setStatus(await invoke<AiStatus>(command, params));
      setProblem(null);
    } catch (e) {
      setProblem(e as Problem);
    }
  }, []);

  // Een app die erbij komt of weggaat, staat meteen goed.
  const installed = screen?.ready ? screen.apps.map((app) => app.copies.map((copy) => `${copy.program} ${copy.version}`)).join() : null;
  useEffect(() => {
    if (inTauri && installed !== null) void ask("ai_status");
  }, [installed, ask]);

  // Een agent vraagt iets, of verbond zichzelf terwijl het venster op de achtergrond stond.
  useEffect(() => {
    if (!inTauri) return;
    const look = () => void ask("ai_status");
    const stop = listen("ai", look);
    window.addEventListener("focus", look);
    return () => {
      void stop.then((end) => end());
      window.removeEventListener("focus", look);
    };
  }, [ask]);

  return {
    status,
    problem,
    enable: (on: boolean) => ask("ai_enable", { on }),
    allowApp: (id: string, allowed: boolean) => ask("ai_allow_app", { id, allowed }),
    work: (work: AiWork) => ask("ai_work", { work }),
    answer: (allow: boolean) => ask("ai_answer", { allow }),
    connect: (client: string, on: boolean) => ask("ai_connect", { client, on }),
  };
}

export type Ai = ReturnType<typeof useAi>;
