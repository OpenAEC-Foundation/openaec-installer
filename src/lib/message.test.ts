import { describe, expect, it } from "vitest";
import en from "../i18n/locales/en/common.json";
import nl from "../i18n/locales/nl/common.json";
import type { AppState } from "./launcher";
import { messageFor, problemMessage } from "./message";
import problems from "../../src-tauri/src/problem.rs?raw";

const clock = (seconds: number) => `om ${seconds}`;
const state = (part: Partial<AppState> = {}): AppState => ({
  id: "a", name: "A", status: "installed", version: "1.0", latest: "1.0", size: null, pageUrl: null, publishedAt: null,
  refused: false, ready: false, copies: [], problem: null, work: null, last: null, ...part,
});
const key = (part: Partial<AppState>, everywhere: AppState["problem"] = null) => messageFor({ name: "A" }, state(part), everywhere, clock)?.key;
const copy = { version: "1.0", program: "a.exe", scope: "user" as const, setup: "nsis" as const, oldName: null };

describe("wat er bij een app staat", () => {
  it("is niets als alles goed is, en ook niet na annuleren", () => {
    expect(key({})).toBeUndefined();
    expect(key({ last: { code: "cancelled" } })).toBeUndefined();
  });

  it("is hoe het afliep", () => {
    expect(key({ last: { done: "updated", version: "2", reopened: false, restart: false } })).toBe("done.updated");
    expect(key({ last: { done: "updated", version: "2", reopened: true, restart: false } })).toBe("done.reopened");
    expect(key({ last: { done: "updated", version: "2", reopened: true, restart: true } })).toBe("done.restart");
    expect(key({ last: { code: "notSigned" }, refused: true })).toBe("problem.notSigned");
  });

  it("is waarom er geen knop is", () => {
    expect(key({ status: "notInstalled", latest: "2.0" })).toBe("problem.nothingForSystem");
    expect(key({ status: "updateAvailable", latest: "2.0" })).toBe("problem.noMatchingSetup");
    expect(key({ status: "updateAvailable", latest: "2.0", refused: true })).toBe("app.refused");
  });

  it("herhaalt niet wat al bovenaan staat", () => {
    expect(key({ problem: { code: "offline" } })).toBe("problem.offline");
    expect(key({ problem: { code: "offline" } }, { code: "offline" })).toBeUndefined();
  });

  it("noemt dubbele installaties en een nieuwe naam", () => {
    expect(key({ copies: [copy, copy] })).toBe("app.copies");
    expect(key({ copies: [{ ...copy, setup: "elsewhere" }] })).toBe("app.elsewhere");
    expect(key({ copies: [{ ...copy, oldName: "B" }], status: "updateAvailable", ready: true })).toBe("app.renamed");
  });

  it("noemt de tijd waarop GitHub weer werkt", () => {
    expect(problemMessage({ code: "rateLimited", until: 5 }, clock).params).toEqual({ time: "om 5" });
  });
});

it("elk probleem van de kern heeft een zin in elke taal", () => {
  const codes = [...problems.split("pub enum Problem {")[1].split("\n}")[0].matchAll(/^ {4}([A-Z]\w+)/gm)].map(([, name]) => name[0].toLowerCase() + name.slice(1));
  expect(codes.length).toBeGreaterThan(15);
  for (const texts of [nl, en]) for (const code of codes) expect(texts.problem).toHaveProperty(code);
});
