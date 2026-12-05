import { describe, expect, it } from "vitest";
import { ALL_TOOLS, CATALOG, DESKTOP_TOOLS, WEB_TOOLS, descriptionLang } from "./catalog";
import { tabbableTools } from "../lib/tabs";

describe("Open Pile Plan Studio", () => {
  it("biedt de desktop-app en de browsertab aan via dezelfde vermelding", () => {
    const desktop = DESKTOP_TOOLS.find((tool) => tool.id === "pile-plan-studio");
    expect(desktop).toMatchObject({
      repo: "OpenAEC-Foundation/pile-plan-studio",
      registryName: "Open Pile Plan Studio",
      exeName: "pile-plan-studio.exe",
      webUrl: "https://pile-plan-studio.open-aec.com/",
    });
    expect(tabbableTools().find((tool) => tool.id === "pile-plan-studio")).toBe(desktop);
  });
});

describe("verborgen tools", () => {
  const hidden = ALL_TOOLS.filter((t) => t.hidden);

  it("laat verborgen tools uit de zichtbare catalogus", () => {
    expect(CATALOG).toHaveLength(ALL_TOOLS.length - hidden.length);
    for (const tool of hidden) {
      expect(CATALOG.map((t) => t.id)).not.toContain(tool.id);
    }
  });

  it("neemt verborgen tools niet mee in de afgeleide lijsten", () => {
    // DESKTOP_TOOLS voedt de registerscan en de release-check; WEB_TOOLS en de
    // tabbladen bepalen wat er te openen is. Verborgen hoort nergens op te duiken.
    const ids = [...DESKTOP_TOOLS, ...WEB_TOOLS, ...tabbableTools()].map((t) => t.id);
    for (const tool of hidden) {
      expect(ids).not.toContain(tool.id);
    }
  });

  it("houdt de ids van alle entries uniek", () => {
    const ids = ALL_TOOLS.map((t) => t.id);
    expect(new Set(ids).size).toBe(ids.length);
  });
});

describe("omschrijvingen", () => {
  it("heeft voor elke tool een Nederlandse, Engelse en Duitse omschrijving", () => {
    for (const tool of ALL_TOOLS) {
      for (const lang of ["nl", "en", "de"] as const) {
        expect(tool.description[lang]?.trim(), `${tool.id} (${lang})`).toBeTruthy();
      }
    }
  });

  it("kiest de omschrijving bij de interfacetaal, anders Nederlands", () => {
    expect(descriptionLang("de-DE")).toBe("de");
    expect(descriptionLang("en-GB")).toBe("en");
    expect(descriptionLang("nl")).toBe("nl");
    expect(descriptionLang("es")).toBe("nl");
    expect(descriptionLang(undefined)).toBe("nl");
  });
});

describe("publieke sleutels", () => {
  it("zijn base64 van een minisign-sleutelbestand, zoals in tauri.conf.json", () => {
    for (const tool of ALL_TOOLS.filter((t) => t.pubkey)) {
      const lines = atob(tool.pubkey!).trim().split("\n");
      expect(lines, tool.id).toHaveLength(2);
      expect(lines[0], tool.id).toMatch(/^untrusted comment: minisign public key: [0-9A-F]{16}$/);
      expect(lines[1], tool.id).toMatch(/^RW[A-Za-z0-9+/]{54}$/);
    }
  });

  it("horen alleen bij desktop-tools met een repo", () => {
    for (const tool of ALL_TOOLS.filter((t) => t.pubkey)) {
      expect(tool.kind, tool.id).toBe("desktop");
      expect(tool.repo, tool.id).toBeTruthy();
    }
  });
});
