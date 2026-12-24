/**
 * De kern van de launcher (`src-tauri/src/launcher`). Het scherm rekent zelf niets uit:
 * het toont wat de kern zegt, en vraagt hem iets te doen met een opdracht. Dezelfde
 * opdrachten heeft de opdrachtregel, en een AI.
 */
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { LAUNCHER } from "../data/catalog";
import type { Look } from "./look";
import { inTauri } from "./tauri";

/** Wat er misging. De zin erbij staat in de vertalingen, onder `problem`. */
export type Problem = { code: string; until?: number | null; status?: number; exit?: number; detail?: string; id?: string };

export type Work = { step: "queued" | "waiting" | "installing" | "removing" } | { step: "downloading"; received: number; total: number | null };

export type Done =
  | { done: "installed"; version: string; restart: boolean }
  | { done: "updated"; version: string; reopened: boolean; restart: boolean }
  | { done: "current"; version: string }
  | { done: "removed" };

export interface Copy {
  version: string | null;
  program: string | null;
  scope: "user" | "machine";
  /** `elsewhere`: niet door de launcher geïnstalleerd. */
  setup: "nsis" | "inno" | "msi" | "appimage" | "elsewhere" | "unknown";
  oldName: string | null;
}

/** Hoe het nu met een app staat. */
export interface AppState {
  id: string;
  name: string;
  status: "notInstalled" | "installed" | "updateAvailable" | "unknown";
  /** De geïnstalleerde versie; bij meer installaties de oudste. */
  version: string | null;
  latest: string | null;
  size: number | null;
  pageUrl: string | null;
  publishedAt: string | null;
  /** De nieuwste versie is niet te vertrouwen. */
  refused: boolean;
  /** Installeren of bijwerken kan nu. */
  ready: boolean;
  copies: Copy[];
  problem: Problem | null;
  work: Work | null;
  last: Done | Problem | null;
}

export interface Settings extends Look {
  automatic: boolean;
  notify: boolean;
  tray: boolean;
}

export interface Screen {
  ready: boolean;
  checking: boolean;
  checkedAt: number | null;
  /** Waarom de laatste controle voor geen enkele app lukte. */
  problem: Problem | null;
  apps: AppState[];
  launcher: AppState;
  settings: Settings;
  trayMissing: boolean;
}

/** Hoe een opdracht afloopt, staat daarna bij de app zelf. */
const run = (id: string, params: object = {}) => void invoke("run_command", { id, params }).catch(() => {});

export const launcher = {
  check: () => run("apps.check"),
  install: (id: string) => run("apps.install", { id }),
  update: (id: string) => run("apps.update", { id }),
  updateAll: () => run("apps.update"),
  updateLauncher: () => run("launcher.update"),
  open: (id: string) => run("apps.open", { id }),
  uninstall: (id: string) => run("apps.uninstall", { id }),
  cancel: (id: string) => run("apps.cancel", { id }),
  set: (settings: Partial<Settings>) => run("settings.set", settings),
  /** De gebruiker heeft gelezen hoe het afliep. */
  dismiss: (id: string) => void invoke("dismiss", { id }).catch(() => {}),
};

/** Wat er nu te zien is; `null` tot de kern iets gezegd heeft. */
export function useLauncher() {
  const [screen, setScreen] = useState<Screen | null>(null);

  useEffect(() => {
    if (!inTauri) return;
    let live = true;
    const stop = listen<Screen>("changed", ({ payload }) => live && setScreen(payload));
    // Pas vragen als het luisteren begonnen is, zodat er niets tussendoor glipt.
    void stop.then(() => invoke<Screen>("state")).then((now) => live && setScreen((newer) => newer ?? now));
    return () => {
      live = false;
      void stop.then((off) => off());
    };
  }, []);

  return useMemo(() => {
    const states = new Map(screen?.apps.map((app) => [app.id, app]));
    if (screen) states.set(LAUNCHER.id, screen.launcher);
    return { screen, state: (id: string) => states.get(id) ?? null };
  }, [screen]);
}

export type LauncherView = ReturnType<typeof useLauncher>;
