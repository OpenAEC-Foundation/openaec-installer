/**
 * Hoe alle apps eruitzien. De kern bewaart het en geeft het door aan de apps; dit scherm
 * past het alleen toe.
 */
import { applyLanguage } from "../i18n/config";

/** De thema's van de huisstijl (`openaec/openaec-tokens.css`). */
export const THEMES = ["light", "dark", "blueprint", "high-contrast-light", "high-contrast-dark"] as const;
export const TEXT_SIZES = ["compact", "standard", "large"] as const;

export interface Look {
  theme: (typeof THEMES)[number];
  textSize: (typeof TEXT_SIZES)[number];
  /** Een taalcode, of `auto` voor die van de computer. */
  language: string;
}

export function applyLook({ theme, textSize, language }: Look) {
  document.documentElement.dataset.oaTheme = theme;
  document.documentElement.dataset.oaText = textSize;
  return applyLanguage(language);
}

/** Zo heetten de thema's in eerdere versies. */
const EARLIER: Record<string, Look["theme"]> = { forge: "dark", openaec: "dark", contrast: "high-contrast-dark" };

/** Wat een eerdere versie van dit scherm zelf bewaarde. Wat niet meer bestaat, valt weg. */
export function earlierLook(saved: Record<string, unknown>): Partial<Look> {
  const look: Partial<Look> = {};
  const theme = THEMES.find((theme) => theme === (EARLIER[String(saved.theme)] ?? saved.theme));
  const textSize = TEXT_SIZES.find((size) => size === saved.textSize);
  if (theme) look.theme = theme;
  if (textSize) look.textSize = textSize;
  if (typeof saved.language === "string") look.language = saved.language;
  return look;
}
