/** Voor er iets getekend wordt: hoe het eruitziet, en waar de gebruiker gebleven was. */
import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { load, type Store } from "@tauri-apps/plugin-store";
import type { Screen } from "./launcher";
import { applyLook, earlierLook } from "./look";
import { EMPTY_TABS, restoreTabs, type TabState } from "./tabs";
import { inTauri } from "./tauri";

let store: Store | null = null;

export async function start(): Promise<TabState> {
  if (!inTauri) return EMPTY_TABS;
  let saved: Record<string, unknown> = {};
  try {
    store = await load("preferences.json", { autoSave: true, defaults: {} });
    saved = Object.fromEntries(await store.entries());
    const look = earlierLook(saved);
    if (Object.keys(look).length > 0) {
      await invoke("run_command", { id: "settings.set", params: look });
      for (const key of ["theme", "textSize", "language"]) await store.delete(key);
    }
  } catch {
    // Niet te lezen: dan de standaard.
  }
  await invoke<Screen>("state").then(({ settings }) => applyLook(settings), () => {});
  return restoreTabs((saved.openTabs ?? null) as Partial<TabState> | null);
}

/** De open tabbladen. Een volgende start begint waar deze ophield. */
export function useTabs(saved: TabState) {
  const [tabs, setTabs] = useState(saved);
  const change = useCallback((next: (now: TabState) => TabState) => setTabs(next), []);

  useEffect(() => {
    if (tabs !== saved) void store?.set("openTabs", tabs).catch(() => {});
  }, [tabs, saved]);

  return [tabs, change] as const;
}
