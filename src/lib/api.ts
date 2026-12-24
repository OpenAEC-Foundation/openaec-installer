/**
 * Typed wrappers rond de Tauri-commands uit src-tauri/src/lib.rs.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { DESKTOP_TOOLS, SELF_ID, SELF_REPO, type CatalogTool } from "../data/catalog";

export interface InstalledTool {
  id: string;
  displayName: string;
  version: string | null;
  exePath: string | null;
  /** "user" (per gebruiker) of "machine" (voor de hele pc). */
  scope?: "user" | "machine" | null;
  /** Met welk soort setup de tool erop kwam; een update gebruikt dezelfde soort. */
  kind?: "nsis" | "msi" | "inno" | "appimage" | null;
  /**
   * Andere installaties van dezelfde tool, bijvoorbeeld per gebruiker én voor de
   * hele pc. De velden hierboven zijn die van de eerste (HKCU vóór HKLM).
   */
  copies?: InstalledCopy[];
  /** Oude naam waaronder deze installatie in het register staat (de tool is hernoemd). */
  legacyName?: string | null;
  /** UninstallString van die installatie onder de oude naam. */
  legacyUninstall?: string | null;
}

/** Een tweede (of verdere) installatie van een tool. */
export interface InstalledCopy {
  version: string | null;
  exePath: string | null;
  scope?: "user" | "machine" | null;
  kind?: "nsis" | "msi" | "inno" | "appimage" | null;
  /** Oude naam waaronder deze installatie in het register staat (de tool is hernoemd). */
  legacyName?: string | null;
  /** UninstallString van die installatie onder de oude naam. */
  legacyUninstall?: string | null;
}

/** Eén soort setup in een release. */
export interface ReleaseVariant {
  /** "inno" en "innoUser" zet de installer zelf, voor een Inno Setup-installatie. */
  kind: "nsis" | "nsisUser" | "msi" | "appimage" | "inno" | "innoUser";
  assetName: string;
  assetUrl: string;
  signature: string | null;
}

export interface ReleaseInfo {
  id: string;
  ok: boolean;
  error: string | null;
  tag: string | null;
  version: string | null;
  assetName: string | null;
  assetUrl: string | null;
  assetSize: number | null;
  pageUrl: string | null;
  publishedAt: string | null;
  /** Bij error "rate_limited": epoch-seconden waarop de limiet vrijgeeft. */
  rateLimitReset?: number | null;
  /** Handtekening van het asset (base64), als de release er een levert. */
  signature?: string | null;
  /** "manifest" via latest.json, "api" via de GitHub API. */
  source?: "manifest" | "api" | null;
  /** Alle soorten setup in de release, voor een update in dezelfde soort. */
  variants?: ReleaseVariant[];
  /** Wanneer deze versie voor het laatst echt is opgehaald (epoch-ms); zie updates.ts. */
  checkedAt?: number;
}

export interface InstallOutcome {
  path: string;
  /**
   * ranInstaller — setup-UI gestart (Windows);
   * installed — direct geïnstalleerd, klaar voor gebruik (Linux);
   * selfReplaced — eigen AppImage vervangen, herstart nodig (Linux);
   * selfUpdating — eigen setup stil gestart; de installer sluit nu en de setup
   *   start hem opnieuw (Windows, per-gebruiker-installatie).
   */
  mode: "ranInstaller" | "installed" | "selfReplaced" | "selfUpdating";
}

export interface UpdateOutcome {
  /**
   * updated — stil bijgewerkt (Windows); installed — AppImage vervangen (Linux);
   * open — niets gedaan, want de tool staat open (alleen met `when: "closed"`).
   */
  mode: "updated" | "installed" | "open";
  /** De tool stond open en is na het bijwerken weer gestart. */
  relaunched: boolean;
  /** Windows moet opnieuw opstarten om het af te ronden (MSI). */
  restartRequired: boolean;
  /** De installatie onder de oude naam van de tool is na de update verwijderd. */
  removedLegacy?: boolean;
}

/**
 * Wie om de update vroeg: iemand in de installer, iemand in de tool zelf (die
 * sluit zich dan en moet altijd weer open), of niemand (alleen als de tool dicht is).
 */
export type UpdateWhen = "asked" | "fromApp" | "closed";

export interface UpdatePhase {
  id: string;
  /** waiting — wacht tot de gebruiker de tool sluit; installing — setup draait stil. */
  phase: "waiting" | "installing";
}

export interface DownloadProgress {
  id: string;
  downloaded: number;
  total: number | null;
  done: boolean;
}

const toolQuery = (t: CatalogTool) => ({
  id: t.id,
  displayName: t.registryName ?? t.name,
  exeName: t.exeName ?? null,
  legacyNames: t.legacyNames ?? [],
});

export async function getInstalledTools(): Promise<InstalledTool[]> {
  return invoke<InstalledTool[]>("get_installed_tools", { queries: DESKTOP_TOOLS.map(toolQuery) });
}

/** Verwijder alle installaties van een tool; de backend zoekt zelf op hoe. */
export async function uninstallTool(tool: CatalogTool): Promise<void> {
  await invoke("uninstall_tool", { query: toolQuery(tool) });
}

export async function getLatestReleases(): Promise<ReleaseInfo[]> {
  const repos = DESKTOP_TOOLS.filter((t) => t.repo).map((t) => {
    const [owner, repo] = t.repo!.split("/");
    return { id: t.id, owner, repo, pubkey: t.pubkey ?? null, assetPrefix: t.assetPrefix ?? null };
  });
  // De installer controleert in dezelfde ronde zijn eigen laatste versie.
  const [selfOwner, selfName] = SELF_REPO.split("/");
  repos.push({ id: SELF_ID, owner: selfOwner, repo: selfName, pubkey: null, assetPrefix: null });
  return invoke<ReleaseInfo[]>("get_latest_releases", { repos });
}

/**
 * Alleen de laatste release van de installer zelf ophalen, uit het
 * releasebestand (of met 1 API-aanroep als terugval). Wordt bij elke opstart
 * gebruikt, los van de cache voor de tools, zodat een nieuwe versie van de
 * installer meteen wordt opgemerkt.
 */
export async function getSelfRelease(): Promise<ReleaseInfo | null> {
  const [owner, repo] = SELF_REPO.split("/");
  const list = await invoke<ReleaseInfo[]>("get_latest_releases", {
    repos: [{ id: SELF_ID, owner, repo }],
  });
  return list[0] ?? null;
}

export async function downloadAndRunInstaller(
  id: string,
  repo: string,
  url: string,
  fileName: string,
  displayName?: string,
  verify?: { signature?: string | null; pubkey?: string | null; allowUnsigned?: boolean | null },
): Promise<InstallOutcome> {
  return invoke<InstallOutcome>("download_and_run_installer", {
    id,
    repo,
    url,
    fileName,
    displayName: displayName ?? null,
    // Met een sleutel weigert de backend te installeren zonder kloppende handtekening;
    // op Windows ook zonder geldige Authenticode-handtekening (tenzij allowUnsigned).
    signature: verify?.signature ?? null,
    pubkey: verify?.pubkey ?? null,
    allowUnsigned: verify?.allowUnsigned ?? false,
  });
}

/**
 * Werk een geïnstalleerde tool stil bij met dezelfde soort setup. Staat de tool
 * open, dan wacht de backend tot de gebruiker hem sluit (fase "waiting") en
 * start hem na het bijwerken weer.
 */
export async function updateTool(args: {
  id: string;
  repo: string;
  variant: ReleaseVariant;
  displayName: string;
  pubkey?: string | null;
  allowUnsigned?: boolean | null;
  exePath?: string | null;
  legacyUninstall?: string | null;
  when: UpdateWhen;
}): Promise<UpdateOutcome> {
  return invoke<UpdateOutcome>("update_tool", {
    id: args.id,
    repo: args.repo,
    url: args.variant.assetUrl,
    fileName: args.variant.assetName,
    displayName: args.displayName,
    signature: args.variant.signature,
    pubkey: args.pubkey ?? null,
    allowUnsigned: args.allowUnsigned ?? false,
    kind: args.variant.kind,
    exePath: args.exePath ?? null,
    legacyUninstall: args.legacyUninstall ?? null,
    when: args.when,
  });
}

export async function cancelUpdate(id: string): Promise<void> {
  return invoke("cancel_update", { id });
}

export function onUpdatePhase(handler: (p: UpdatePhase) => void): Promise<UnlistenFn> {
  return listen<UpdatePhase>("update-phase", (e) => handler(e.payload));
}

export async function launchTool(exePath: string): Promise<void> {
  return invoke("launch_tool", { exePath });
}

export function onDownloadProgress(
  handler: (p: DownloadProgress) => void,
): Promise<UnlistenFn> {
  return listen<DownloadProgress>("download-progress", (e) => handler(e.payload));
}

/** De opdracht waarmee de installer gestart is: `--update <id>` of `--check`. */
export interface LaunchRequest {
  update: string | null;
  check: boolean;
  show: boolean;
}

/** Eenmalig de opdracht van deze start, daarna doorgegeven opdrachten van een tweede start. */
export async function takeLaunchRequest(): Promise<LaunchRequest | null> {
  return invoke<LaunchRequest | null>("take_launch_request");
}

/** Eén tool in `updates.json` (src-tauri/src/launch.rs). */
export interface AppStatus {
  latest: string;
  page_url?: string;
  checked_at: number;
  copies: string[];
}

/** Schrijf `updates.json`, waarin een app leest of de installer haar bijwerkt (OpenAEC-Blueprint#33). */
export async function writeUpdateStatus(apps: Record<string, AppStatus>): Promise<void> {
  await invoke("write_update_status", { apps });
}

/** Start de installer opnieuw, nadat hij zijn eigen AppImage heeft vervangen. */
export async function restartInstaller(): Promise<void> {
  await invoke("restart");
}

/** Zet het icoon in de tray of haal het weg (`null`). Geeft terug of het er staat. */
export async function setTray(labels: { open: string; check: string; quit: string; status: string } | null): Promise<boolean> {
  return invoke<boolean>("tray", { labels });
}

/** Een melding van het systeem. */
export async function notify(title: string, body: string): Promise<void> {
  await invoke("notify", { title, body });
}

/** `launch-request`: een tweede start gaf iets door. `tick`: elke tien minuten. `check-now`: uit de tray. */
export function onBackground(event: "launch-request" | "tick" | "check-now", handler: () => void): Promise<UnlistenFn> {
  return listen(event, () => handler());
}

/** Sluit de installer (na `--check`). */
export async function quitInstaller(): Promise<void> {
  await invoke("quit");
}

/** Verbinden met AI: één verbinding voor alle apps (src-tauri/src/ai). */
export interface AiStatus {
  /** Onwaar in de snap: die is afgesloten van andere programma's. */
  available: boolean;
  enabled: boolean;
  apps: { id: string; allowed: boolean; supported: boolean }[];
  clients: { id: string; name: string; connected: boolean }[];
  /** De instelling om zelf in een ander AI-programma te plakken. */
  config: string;
}

/** Geef door welke apps er staan, en lees hoe AI is ingesteld. */
export function getAiStatus(apps: { id: string; name: string; exe: string; key?: string; cli?: string }[]): Promise<AiStatus> {
  return invoke("ai_status", { apps });
}

export function setAiEnabled(on: boolean): Promise<AiStatus> {
  return invoke("ai_enable", { on });
}

export function setAiApp(id: string, allowed: boolean): Promise<AiStatus> {
  return invoke("ai_allow_app", { id, allowed });
}

export function setAiClient(client: string, on: boolean): Promise<AiStatus> {
  return invoke("ai_connect", { client, on });
}
