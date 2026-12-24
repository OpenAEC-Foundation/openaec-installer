/** Webtools in tabbladen, naast de vaste onderdelen van de launcher. Pure logica. */
import { appById } from "../data/catalog";

/** De vaste onderdelen. Instellingen staat achter het tandwiel. */
export const PAGES = ["apps", "ai", "huisstijl", "settings"] as const;
export type Page = (typeof PAGES)[number];

export interface TabState {
  /** Ids van de geopende webtools, op volgorde. */
  open: string[];
  /** Een vast onderdeel, of een id uit `open`. */
  active: string;
}

export const EMPTY_TABS: TabState = { open: [], active: "apps" };

/** Open een webtool. Staat hij al open, dan gaat zijn tabblad naar voren. */
export function openTab(state: TabState, id: string): TabState {
  return { open: state.open.includes(id) ? state.open : [...state.open, id], active: id };
}

/** Sluit een tabblad. Was het voor, dan komt de rechterbuur naar voren, of anders de linker. */
export function closeTab(state: TabState, id: string): TabState {
  const index = state.open.indexOf(id);
  if (index === -1) return state;
  const open = state.open.filter((tab) => tab !== id);
  if (state.active !== id) return { open, active: state.active };
  return { open, active: open[index] ?? open[index - 1] ?? "apps" };
}

/** Alleen webtools die nog bestaan. Wie bij de instellingen stopte, begint weer bij de apps. */
export function restoreTabs(saved: Partial<TabState> | null): TabState {
  const open = (saved?.open ?? []).filter((id) => appById(id)?.webUrl);
  const active = saved?.active ?? "";
  return { open, active: open.includes(active) || ["ai", "huisstijl"].includes(active) ? active : "apps" };
}
