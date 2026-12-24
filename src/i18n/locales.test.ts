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

  it("kiest de taal van de computer, en anders Engels", () => {
    expect(pickLanguage("nl", ["en-GB"])).toBe("nl");
    expect(pickLanguage("auto", ["pt-BR", "nl-NL"])).toBe("nl");
    expect(pickLanguage("auto", ["pt-BR"])).toBe("en");
    expect(languageName("nl")).toBe("Nederlands");
  });
});
