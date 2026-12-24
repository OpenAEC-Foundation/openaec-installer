import { describe, expect, it } from "vitest";
import type { CatalogTool } from "../data/catalog";
import type { InstalledTool, ReleaseInfo } from "./api";
import { canUpdateItself, mergeReleases, statusFile, untold } from "./updates";

const tool = { id: "calc", name: "Calc", kind: "desktop" } as CatalogTool;
const release = (more: Partial<ReleaseInfo> = {}) =>
  ({
    id: "calc",
    ok: true,
    version: "2026.52.0",
    pageUrl: "https://github.com/x",
    checkedAt: 1_793_286_000_500,
    variants: [
      { kind: "nsis", assetName: "a.exe", assetUrl: "u", signature: null },
      { kind: "msi", assetName: "a.msi", assetUrl: "u", signature: null },
    ],
    ...more,
  }) as ReleaseInfo;
const installed = (more: Partial<InstalledTool> = {}) => ({ id: "calc", version: "2026.51.0", exePath: "C:/calc.exe", scope: "user", kind: "nsis", ...more }) as InstalledTool;

describe("canUpdateItself", () => {
  it("werkt alleen vanzelf bij wat geen vraag van Windows geeft", () => {
    expect(canUpdateItself(tool, installed(), release())).toBe(true);
    expect(canUpdateItself(tool, installed({ scope: "machine" }), release())).toBe(false);
    expect(canUpdateItself(tool, installed({ kind: "msi" }), release())).toBe(false);
    expect(canUpdateItself({ ...tool, allowUnsigned: true }, installed(), release())).toBe(false);
  });

  it("doet niets als de tool al bij is of er geen passende setup is", () => {
    expect(canUpdateItself(tool, installed({ version: "2026.52.0" }), release())).toBe(false);
    expect(canUpdateItself(tool, installed({ kind: "appimage" }), release())).toBe(false);
  });
});

describe("statusFile", () => {
  it("noemt alleen tools en kopieën die de installer kan bijwerken", () => {
    const two = installed({ copies: [{ version: "2026.50.0", exePath: "C:/oud.exe", scope: "user", kind: "appimage" }] as InstalledTool["copies"] });
    expect(statusFile({ calc: release(), pdf: release({ id: "pdf" }) }, { calc: two })).toEqual({
      calc: { latest: "2026.52.0", page_url: "https://github.com/x", checked_at: 1_793_286_000, copies: ["C:/calc.exe"] },
    });
  });

  it("zwijgt over een tool waarvan de laatste versie onbekend is", () => {
    expect(statusFile({ calc: release({ ok: false }) }, { calc: installed() })).toEqual({});
    expect(statusFile({ calc: release({ checkedAt: undefined }) }, { calc: installed() })).toEqual({});
  });
});

it("maakt een oude versie niet weer vers na een mislukte controle", () => {
  const merged = mergeReleases({ calc: release({ checkedAt: 1000 }) }, [release({ ok: false, version: null })], 9000);
  expect(merged.calc).toMatchObject({ ok: true, version: "2026.52.0", checkedAt: 1000 });
  expect(mergeReleases(merged, [release()], 9000).calc.checkedAt).toBe(9000);
});

it("meldt elke versie één keer", () => {
  const ready = [
    { id: "calc", name: "Calc", version: "2" },
    { id: "pdf", name: "PDF", version: "5" },
  ];
  expect(untold(ready, { calc: "2", pdf: "4" }).map((r) => r.id)).toEqual(["pdf"]);
});
