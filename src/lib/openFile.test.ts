import { describe, expect, it } from "vitest";
import { DESKTOP_TOOLS } from "../data/catalog";
import type { InstalledTool } from "./api";
import { fileName, ifcxOpeners } from "./openFile";

const installed = (versions: Record<string, string | null>) =>
  Object.fromEntries(
    Object.entries(versions).map(([id, version]) => [id, { id, version, exePath: `/apps/${id}` } as InstalledTool]),
  );

describe("de keuze na een dubbelklik op een .ifcx", () => {
  it("toont alleen geïnstalleerde tools die het bestand openen", () => {
    const openers = ifcxOpeners(
      DESKTOP_TOOLS,
      installed({ "open-planner-studio": "2026.52.0", "open-speech-studio": "2026.52.0" }),
    );
    expect(openers.map((o) => [o.tool.id, o.outdated])).toEqual([["open-planner-studio", false]]);
  });

  it("zet een te oude versie achteraan, en vertrouwt een onbekende versie", () => {
    const openers = ifcxOpeners(
      DESKTOP_TOOLS,
      installed({ "open-planner-studio": "2026.51.0", "open-calc-studio": null, "open-cad-studio": "26.52.0" }),
    );
    expect(openers.map((o) => [o.tool.id, o.outdated])).toEqual([
      ["open-cad-studio", false],
      ["open-calc-studio", false],
      ["open-planner-studio", true],
    ]);
  });

  it("haalt de naam uit elk soort pad", () => {
    expect(fileName("C:\\Projecten\\Mijn plan.ifcx")).toBe("Mijn plan.ifcx");
    expect(fileName("/home/x/plan.ifcx")).toBe("plan.ifcx");
  });
});
