import { describe, expect, it } from "vitest";
import i18next, { LANGUAGES, languageName, pickLanguage } from "./config";

const keys = (value: unknown, path = ""): string[] =>
  typeof value === "object" && value ? Object.entries(value).flatMap(([key, inner]) => keys(inner, path ? `${path}.${key}` : key)) : [path];

describe("talen", () => {
  it("heeft in elke taal dezelfde teksten", () => {
    for (const part of ["common", "settings", "huisstijl"]) {
      const [first, ...rest] = LANGUAGES.map((language) => keys(i18next.getResourceBundle(language, part)).sort());
      expect(first.length).toBeGreaterThan(5);
      for (const other of rest) expect(other).toEqual(first);
    }
  });

  it("laat in elke taal dezelfde plekken open voor een naam of getal", () => {
    const places = (language: string, part: string, key: string) => [...new Set(i18next.getFixedT(language, part)(key, { skipInterpolation: true }).match(/{{\w+}}/g))].sort();
    for (const part of ["common", "settings", "huisstijl"]) {
      for (const key of keys(i18next.getResourceBundle("en", part))) for (const language of LANGUAGES) expect(places(language, part, key), `${language} ${key}`).toEqual(places("en", part, key));
    }
  });

  it("kiest de taal van de computer, en anders Engels", () => {
    expect(pickLanguage("nl", ["en-GB"])).toBe("nl");
    expect(pickLanguage("auto", ["pt-BR", "nl-NL"])).toBe("nl");
    expect(pickLanguage("auto", ["pt-BR"])).toBe("en");
    expect(languageName("nl")).toBe("Nederlands");
  });
});
