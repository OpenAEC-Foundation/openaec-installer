/** Elke map in `locales` is een taal. Een nieuwe taal is dus alleen een nieuwe map. */
import i18next from "i18next";
import { initReactI18next } from "react-i18next";

const files = import.meta.glob<Record<string, unknown>>("./locales/*/*.json", { eager: true, import: "default" });
const resources: Record<string, Record<string, Record<string, unknown>>> = {};
for (const [path, texts] of Object.entries(files)) {
  const [, language, part] = path.match(/([\w-]+)\/(\w+)\.json$/)!;
  (resources[language] ??= {})[part] = texts;
}

export const LANGUAGES = Object.keys(resources).sort();

/** Zoals de taal zichzelf noemt: "Nederlands", "English". */
export function languageName(code: string) {
  const name = new Intl.DisplayNames([code], { type: "language" }).of(code) ?? code;
  return name.charAt(0).toUpperCase() + name.slice(1);
}

/** Bij `auto` de eerste taal van de computer die er is, en anders Engels. */
export function pickLanguage(choice: string, computer: readonly string[] = navigator.languages) {
  return [choice, ...computer].map((code) => code.split("-")[0]).find((code) => LANGUAGES.includes(code)) ?? "en";
}

export function applyLanguage(choice: string) {
  const language = pickLanguage(choice);
  document.documentElement.lang = language;
  return i18next.changeLanguage(language);
}

void i18next.use(initReactI18next).init({
  resources,
  lng: "en",
  fallbackLng: "en",
  ns: Object.keys(resources.en),
  defaultNS: "common",
  interpolation: { escapeValue: false },
});

export default i18next;
