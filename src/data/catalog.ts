/**
 * De catalogus: `catalog.json`, die de kern in Rust ook leest. Hier staat alleen wat het
 * scherm ervan gebruikt; hoe een app geïnstalleerd en herkend wordt, weet de kern
 * (`src-tauri/src/catalog.rs`).
 *
 * De apps staan op volwassenheid. Welke erin staan, hun namen en omschrijvingen komen
 * van https://open-aec.com/. Een app die daar weggaat, gaat ook hier uit de lijst.
 */
import catalog from "./catalog.json";

/** Een tekst per taal; Engels is er altijd. */
export type Texts = { en: string } & Record<string, string>;

export interface App {
  id: string;
  name: string;
  /** `desktop` staat op de computer, `web` draait in een tabblad. */
  kind: "desktop" | "web";
  category: string;
  tagline: Texts;
  description: Texts;
  stage?: "alpha" | "beta" | "development";
  /** De maker, als dat niet OpenAEC is. */
  author?: string;
  repo?: string;
  webUrl?: string;
  siteUrl?: string;
  logo?: string;
  preview?: string;
  /** Deze webtool bewaart zijn projecten via de launcher als bestand (`lib/webFiles.ts`). */
  files?: { protocol: string; query: string; formats: { extension: string }[] };
}

export const APPS = catalog.apps as App[];
export const LAUNCHER = catalog.launcher;

export const appById = (id: string) => APPS.find((app) => app.id === id);

/** De tekst in deze taal, of anders in het Engels. */
export const inLanguage = (texts: Texts, language: string) => texts[language.split("-")[0]] ?? texts.en;
