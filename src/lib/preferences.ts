/** Hoe het scherm eruitziet en waar de gebruiker gebleven was. Een keuze geldt meteen. */
import { useCallback, useEffect, useState } from "react";
import { load, type Store } from "@tauri-apps/plugin-store";
import { applyLanguage } from "../i18n/config";
import { EMPTY_TABS, restoreTabs, type TabState } from "./tabs";
import { inTauri } from "./tauri";

/** De thema's van de huisstijl (`openaec/openaec-tokens.css`). */
export const THEMES = ["light", "dark", "blueprint", "high-contrast-light", "high-contrast-dark"] as const;
export const TEXT_SIZES = ["compact", "standard", "large"] as const;

export interface Preferences {
  theme: (typeof THEMES)[number];
  textSize: (typeof TEXT_SIZES)[number];
  /** Een taalcode, of `auto` voor die van de computer. */
  language: string;
  openTabs: TabState;
}

const DEFAULTS: Preferences = { theme: "light", textSize: "standard", language: "auto", openTabs: EMPTY_TABS };
/** Zo heetten de thema's in eerdere versies. */
const EARLIER: Record<string, Preferences["theme"]> = { forge: "dark", openaec: "dark", contrast: "high-contrast-dark" };

let store: Store | null = null;

/** Een bewaarde waarde die niet (meer) bestaat, telt als niet bewaard. */
export function restore(saved: Partial<Record<keyof Preferences, unknown>>): Preferences {
  const one = <T>(list: readonly T[], value: unknown, otherwise: T) => (list.includes(value as T) ? (value as T) : otherwise);
  return {
    theme: one(THEMES, EARLIER[String(saved.theme)] ?? saved.theme, DEFAULTS.theme),
    textSize: one(TEXT_SIZES, saved.textSize, DEFAULTS.textSize),
    language: typeof saved.language === "string" ? saved.language : DEFAULTS.language,
    openTabs: restoreTabs((saved.openTabs ?? null) as Partial<TabState> | null),
  };
}

/** Lees de keuzes en pas ze toe, vóór er iets getekend wordt. */
export async function loadPreferences(): Promise<Preferences> {
  let saved = {};
  try {
    if (inTauri) {
      store = await load("preferences.json", { autoSave: true, defaults: {} });
      saved = Object.fromEntries(await store.entries());
    }
  } catch {
    // Niet te lezen: dan de standaard.
  }
  const preferences = restore(saved);
  await apply(preferences);
  return preferences;
}

function apply({ theme, textSize, language }: Preferences) {
  document.documentElement.dataset.oaTheme = theme;
  document.documentElement.dataset.oaText = textSize;
  return applyLanguage(language);
}

export function usePreferences(saved: Preferences) {
  const [preferences, setPreferences] = useState(saved);
  const change = useCallback((next: (now: Preferences) => Partial<Preferences>) => setPreferences((now) => ({ ...now, ...next(now) })), []);

  useEffect(() => {
    if (preferences === saved) return;
    void apply(preferences);
    for (const [key, value] of Object.entries(preferences)) void store?.set(key, value).catch(() => {});
  }, [preferences, saved]);

  return [preferences, change] as const;
}
