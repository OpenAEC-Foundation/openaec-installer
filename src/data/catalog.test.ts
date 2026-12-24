import { describe, expect, it } from "vitest";
import nl from "../i18n/locales/nl/common.json";
import { APPS, LAUNCHER } from "./catalog";

const pictures = Object.keys(import.meta.glob("/public/{logos,previews}/*"));

// Of elke app op te halen en te herkennen is, test de kern (src-tauri/src/catalog.rs).
describe("de catalogus", () => {
  it("heeft elke app één keer", () => {
    const ids = [LAUNCHER.id, ...APPS.map((app) => app.id)];
    expect(new Set(ids).size).toBe(ids.length);
  });

  it("zet een app in ontwikkeling nooit boven een beta", () => {
    const rank = { beta: 0, alpha: 1, development: 2 };
    for (const kind of ["desktop", "web"]) {
      const stages = APPS.filter((app) => app.kind === kind).flatMap((app) => (app.stage ? [rank[app.stage]] : []));
      expect(stages).toEqual([...stages].sort());
    }
  });

  it.each(APPS)("heeft alles om $name te tonen", (app) => {
    for (const texts of [app.tagline, app.description]) expect(texts.nl && texts.en).toBeTruthy();
    expect(nl.categories).toHaveProperty(app.category);
    for (const picture of [app.logo, app.preview]) if (picture) expect(pictures).toContain(`/public${picture}`);
    expect(app.kind === "web" ? app.webUrl : app.repo).toBeTruthy();
  });
});
