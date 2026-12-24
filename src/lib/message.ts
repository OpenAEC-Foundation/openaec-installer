/** Wat er bij een app te melden is, als sleutel in de vertalingen met zijn gegevens. */
import type { App } from "../data/catalog";
import type { AppState, Problem } from "./launcher";

export interface Message {
  kind: "error" | "info";
  key: string;
  params?: Record<string, unknown>;
  /** Een uitkomst: de gebruiker kan hem wegklikken. */
  outcome?: boolean;
}

/** `clock` maakt van seconden sinds 1970 een tijd in de taal van de gebruiker. */
export function problemMessage(problem: Problem, clock: (seconds: number) => string): Message {
  const { code, ...params } = problem;
  if (code === "rateLimited" && problem.until) return { kind: "error", key: "problem.rateLimitedUntil", params: { time: clock(problem.until) } };
  return { kind: "error", key: `problem.${code}`, params };
}

/** Eén melding: het belangrijkste eerst. `everywhere` staat al bovenaan het scherm. */
export function messageFor(app: Pick<App, "name">, state: AppState, everywhere: Problem | null, clock: (seconds: number) => string): Message | null {
  const { work, last, copies, status, problem } = state;
  const info = (key: string, params?: Message["params"]): Message => ({ kind: "info", key, params });
  if (work) return work.step === "waiting" ? info("app.waiting", { name: app.name }) : null;
  if (last && "code" in last && last.code !== "cancelled") return { ...problemMessage(last, clock), outcome: true };
  if (last && "done" in last) {
    const how = last.done === "updated" && last.reopened ? "reopened" : last.done;
    const restart = "restart" in last && last.restart;
    return { ...info(restart ? "done.restart" : `done.${how}`, last), outcome: true };
  }
  if (state.refused && status !== "installed") return info("app.refused", { version: state.latest });
  if (problem && !everywhere) return { ...problemMessage(problem, clock), kind: "info" };
  if (state.latest && !state.ready) {
    if (status === "notInstalled") return info("problem.nothingForSystem");
    if (status === "updateAvailable") return info("problem.noMatchingSetup");
  }
  if (copies.length > 1) return info("app.copies", { count: copies.length });
  if (copies.some((copy) => copy.setup === "elsewhere")) return info("app.elsewhere");
  const from = copies.find((copy) => copy.oldName)?.oldName;
  if (from && status === "updateAvailable") return info("app.renamed", { from, to: app.name });
  return null;
}
