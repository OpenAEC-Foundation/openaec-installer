import { useCallback } from "react";
import { useTranslation } from "react-i18next";

/** Van seconden sinds 1970 naar een tijd in de taal van de gebruiker. */
export function useClock() {
  const { language } = useTranslation().i18n;
  return useCallback((seconds: number) => new Intl.DateTimeFormat(language, { timeStyle: "short" }).format(seconds * 1000), [language]);
}
