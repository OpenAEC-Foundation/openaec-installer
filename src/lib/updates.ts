/**
 * De regels voor bijwerken zonder dat iemand kijkt: wat apps in `updates.json`
 * lezen, welke tool vanzelf bijgewerkt mag worden en wat een melding waard is.
 */
import type { CatalogTool } from "../data/catalog";
import type { AppStatus, InstalledTool, ReleaseInfo } from "./api";
import { allCopies, outdatedCopies, pickUpdateVariant } from "./status";

/** Wat de gebruiker in Instellingen > Updates kiest. */
export interface UpdatePrefs {
  /** Apps op de achtergrond bijwerken zodra ze dicht zijn. */
  automatic: boolean;
  /** Een melding als er een update klaarstaat. */
  notify: boolean;
  /** Na het sluiten van het venster in de tray blijven. */
  tray: boolean;
}

export const UPDATE_PREFS: UpdatePrefs = { automatic: false, notify: true, tray: false };

/** Kan de installer deze tool bijwerken, en vraagt Windows daar geen toestemming voor? */
export function canUpdateItself(tool: CatalogTool, installed: InstalledTool | undefined, release: ReleaseInfo | undefined): boolean {
  const copies = outdatedCopies(installed, release);
  // Een setup zonder handtekening alleen als iemand daar zelf op klikt. Een
  // installatie voor de hele pc vraagt om beheerdersrechten: niet uit het niets.
  return copies.length > 0 && !tool.allowUnsigned && copies.every((c) => c.scope === "user" && c.kind !== "msi" && !!c.exePath && !!pickUpdateVariant(release, c));
}

/**
 * Wat apps in `updates.json` lezen. Alleen geïnstalleerde tools, met de kopieën
 * waar een passende setup voor is; elke andere kopie werkt zichzelf bij.
 */
export function statusFile(releases: Record<string, ReleaseInfo>, installed: Record<string, InstalledTool>): Record<string, AppStatus> {
  const apps: Record<string, AppStatus> = {};
  for (const [id, tool] of Object.entries(installed)) {
    const release = releases[id];
    if (!release?.ok || !release.version || !release.checkedAt) continue;
    const copies = allCopies(tool).filter((c) => c.exePath && pickUpdateVariant(release, c));
    if (copies.length === 0) continue;
    apps[id] = {
      latest: release.version,
      ...(release.pageUrl ? { page_url: release.pageUrl } : {}),
      checked_at: Math.floor(release.checkedAt / 1000),
      copies: copies.map((c) => c.exePath!),
    };
  }
  return apps;
}

/** Een ronde samenvoegen met wat al bekend was: een mislukte wist niets, en telt ook niet als controle. */
export function mergeReleases(known: Record<string, ReleaseInfo>, round: ReleaseInfo[], now: number): Record<string, ReleaseInfo> {
  const merged = { ...known };
  for (const r of round) {
    if (r.ok) merged[r.id] = { ...r, checkedAt: now };
    else if (!merged[r.id]?.ok) merged[r.id] = r;
  }
  return merged;
}

/** Een update van een tool of van de installer zelf. */
export interface Ready {
  id: string;
  name: string;
  version: string;
}

/** De updates die nog niet gemeld zijn. `told` is de laatst gemelde versie per tool. */
export function untold(ready: Ready[], told: Record<string, string>): Ready[] {
  return ready.filter((r) => told[r.id] !== r.version);
}
