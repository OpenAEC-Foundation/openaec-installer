/**
 * Alles over de tools zelf: welke zijn geïnstalleerd, welke versies zijn er, en
 * installeren, bijwerken, starten en verwijderen. Het scherm (App, Home) toont
 * alleen wat hier uitkomt.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { DESKTOP_TOOLS, SELF_ID, SELF_REPO, type CatalogTool } from "../data/catalog";
import {
  cancelUpdate,
  downloadAndRunInstaller,
  getInstalledTools,
  getLatestReleases,
  getSelfRelease,
  launchTool,
  onDownloadProgress,
  onUpdatePhase,
  quitInstaller,
  takeLaunchRequest,
  uninstallTool,
  updateTool,
  writeUpdateStatus,
  type DownloadProgress,
  type InstalledTool,
  type ReleaseInfo,
  type UpdateOutcome,
  type UpdatePhase,
} from "./api";
import { compareVersions, deriveStatus, outdatedCopies, pickUpdateVariant, type ToolStatus } from "./status";
import { getSetting, setSetting } from "../store";

// ".v2" sinds het gekozen asset platform-afhankelijk is: een cache van een
// oudere versie kan nog Windows-installers bevatten, wat op Linux een
// "AppImage verwacht"-fout bij het installeren zou geven. ".v3" sinds releases
// een handtekening meedragen: zonder die handtekening weigert een tool met
// sleutel te installeren. ".v4" sinds releases alle soorten setup meegeven
// (`variants`); zonder die lijst kan een update de juiste soort niet kiezen.
const RELEASE_CACHE_KEY = "releaseCache.v4";
// Een ronde leest het releasebestand op GitHub Pages (één aanvraag, buiten de
// API-limiet) en alleen bij een probleem daarmee per tool de GitHub API (60 per
// uur per netwerk). Een uur cache is dus genoeg; met Controleren op updates
// forceer je altijd een check.
const RELEASE_CACHE_TTL_MS = 60 * 60 * 1000;

interface ReleaseCache {
  /** Tijdstip van de laatste ronde die iets bruikbaars opleverde. */
  ts: number;
  data: ReleaseInfo[];
  /** Epoch-ms waarop de GitHub-limiet vrijgeeft; tot dan heeft proberen geen zin. */
  rateLimitReset?: number | null;
}

/** Het venster tonen en naar voren halen (het start verborgen, voor `--check`). */
async function showWindow() {
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    const win = getCurrentWindow();
    await win.show();
    await win.unminimize();
    await win.setFocus();
  } catch {
    // buiten Tauri
  }
}

/** Wat een kaart over één tool moet weten. */
export interface ToolState {
  status: ToolStatus;
  installed?: InstalledTool;
  release?: ReleaseInfo;
  progress?: DownloadProgress;
  busy?: boolean;
  removing?: boolean;
  error?: string;
  note?: string;
  /** Fase van een lopende update: wachten tot de tool dicht is, of stil installeren. */
  phase?: UpdatePhase["phase"];
}

export function useTools() {
  const { t } = useTranslation();
  // Eigen versie, voor de zelf-update-check.
  const [appVersion, setAppVersion] = useState("");
  // Verse zelf-versie-check bij opstart (los van de tool-cache). Krijgt
  // voorrang op de gecachete waarde zodat een nieuwe installer-versie meteen
  // wordt gemeld.
  const [selfReleaseFresh, setSelfReleaseFresh] = useState<ReleaseInfo | null>(null);

  const [installed, setInstalled] = useState<Record<string, InstalledTool>>({});
  const [releases, setReleases] = useState<Record<string, ReleaseInfo>>({});
  const [refreshing, setRefreshing] = useState(false);
  const [lastRefresh, setLastRefresh] = useState<Date | null>(null);

  const [progress, setProgress] = useState<Record<string, DownloadProgress>>({});
  const [busy, setBusy] = useState<Record<string, boolean>>({});
  const [errors, setErrors] = useState<Record<string, string>>({});
  const [notes, setNotes] = useState<Record<string, string>>({});
  const [phases, setPhases] = useState<Record<string, UpdatePhase["phase"]>>({});
  // `--update <id>` van een app (knop Bijwerken): start zodra versies en
  // installaties bekend zijn.
  const [pendingUpdate, setPendingUpdate] = useState<string | null>(null);
  const [scanned, setScanned] = useState(false);
  // Pas waar als een scan echt gelukt is: anders lijkt alles verwijderd.
  const [known, setKnown] = useState(false);
  const refreshingRef = useRef(false);

  const [removing, setRemoving] = useState<Record<string, boolean>>({});

  const scanInstalled = useCallback(async () => {
    try {
      const list = await getInstalledTools();
      setInstalled(Object.fromEntries(list.map((i) => [i.id, i])));
      setKnown(true);
    } catch {
      // buiten Tauri (bijv. vite preview) — laat leeg
    } finally {
      setScanned(true);
    }
  }, []);

  const fetchReleases = useCallback(async (force: boolean) => {
    if (refreshingRef.current) return;
    refreshingRef.current = true;
    setRefreshing(true);
    try {
      const cache = await getSetting<ReleaseCache | null>(RELEASE_CACHE_KEY, null);
      // Toon altijd meteen wat we al weten, ook als we zo meteen verversen.
      const known: Record<string, ReleaseInfo> = Object.fromEntries(
        (cache?.data ?? []).map((r) => [r.id, r]),
      );
      if (cache?.data?.length) {
        setReleases(known);
        if (cache.ts) setLastRefresh(new Date(cache.ts));
        // Ook zonder nieuwe ronde krijgen de apps de laatst bekende versies.
        void writeUpdateStatus(cache.data).catch(() => {});
      }

      // Vers genoeg? Dan geen aanroepen verspillen. Ook bij een bereikte
      // GitHub-limiet toch proberen: de versies komen eerst uit het
      // releasebestand, dat niet onder die limiet valt.
      if (!force && cache?.ts && Date.now() - cache.ts < RELEASE_CACHE_TTL_MS) return;

      const data = await getLatestReleases();
      // Samenvoegen in plaats van vervangen: een mislukte ronde (bijv. de
      // GitHub-limiet) mag eerder opgehaalde versie-info nooit wissen.
      const merged = { ...known };
      for (const r of data) {
        if (r.ok || !merged[r.id]?.ok) merged[r.id] = r;
      }
      setReleases(merged);
      void writeUpdateStatus(Object.values(merged)).catch(() => {});

      const anyOk = data.some((r) => r.ok);
      const resetSec = data.find((r) => r.rateLimitReset)?.rateLimitReset ?? null;
      const ts = anyOk ? Date.now() : (cache?.ts ?? 0);
      if (anyOk) setLastRefresh(new Date(ts));
      await setSetting<ReleaseCache>(RELEASE_CACHE_KEY, {
        ts,
        data: Object.values(merged),
        rateLimitReset: resetSec ? resetSec * 1000 : null,
      });
    } catch {
      // invoke-fout — bestaande data laten staan
    } finally {
      refreshingRef.current = false;
      setRefreshing(false);
    }
  }, []);

  const refresh = useCallback(
    (force: boolean) => {
      void scanInstalled();
      void fetchReleases(force);
    },
    [scanInstalled, fetchReleases],
  );

  // Opstart: venster tonen, eerste scan + release-fetch.
  useEffect(() => {
    import("@tauri-apps/api/app")
      .then(({ getVersion }) => getVersion())
      .then(setAppVersion)
      .catch(() => setAppVersion(""));
    // Altijd bij opstart de eigen versie checken (1 call), los van de 6-uurs
    // tool-cache. Zo verschijnt de update-melding meteen bij een nieuwe
    // installer-versie, zonder de rate limit met de hele toollijst te belasten.
    getSelfRelease()
      .then((self) => {
        if (self?.ok) setSelfReleaseFresh(self);
      })
      .catch(() => {});
    // `--check`: zonder venster controleren, updates.json schrijven en stoppen.
    // `--update <id>`: venster tonen, vers controleren en die tool bijwerken.
    takeLaunchRequest()
      .catch(() => null)
      .then(async (request) => {
        if (request?.check) {
          await fetchReleases(true);
          await quitInstaller().catch(() => {});
          return;
        }
        void showWindow();
        if (request?.update) setPendingUpdate(request.update);
        refresh(Boolean(request?.update));
      });
  }, [refresh, fetchReleases]);

  // Een tweede start (bijvoorbeeld Bijwerken in een app terwijl de installer al
  // open is) geeft zijn opdracht door; die wordt hier opgepakt.
  useEffect(() => {
    const timer = window.setInterval(() => {
      takeLaunchRequest()
        .then((request) => {
          if (request?.update) {
            setPendingUpdate(request.update);
            void showWindow();
            refresh(true);
          } else if (request?.check) {
            refresh(true);
          }
        })
        .catch(() => {});
    }, 1500);
    return () => window.clearInterval(timer);
  }, [refresh]);

  // Wanneer het venster focus terugkrijgt (bijv. na het doorlopen van een
  // installer) de geïnstalleerde tools opnieuw scannen.
  useEffect(() => {
    const onFocus = () => void scanInstalled();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [scanInstalled]);

  // Fasen van een stille update: wachten op sluiten, dan installeren.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onUpdatePhase((p) => {
      setPhases((prev) => ({ ...prev, [p.id]: p.phase }));
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  // Download-voortgang uit de backend.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    onDownloadProgress((p) => {
      setProgress((prev) => ({ ...prev, [p.id]: p }));
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  // Bijwerken: stil, met dezelfde soort setup als de bestaande installatie.
  // Staat de tool open, dan wacht de backend tot de gebruiker hem sluit. Staat
  // de tool twee keer op de pc (per gebruiker en voor de hele pc), dan wordt
  // elke verouderde kopie na elkaar bijgewerkt, elk in zijn eigen soort.
  const handleUpdate = useCallback(
    async (tool: CatalogTool) => {
      const release = releases[tool.id];
      const current = installed[tool.id];
      setErrors(({ [tool.id]: _drop, ...rest }) => rest);
      setNotes(({ [tool.id]: _drop, ...rest }) => rest);
      const copies = outdatedCopies(current, release);
      const plans = copies.map((copy) => ({ copy, variant: pickUpdateVariant(release, copy) }));
      const missing = plans.filter((x) => !x.variant);
      if (plans.length === 0) return;
      if (missing.length === plans.length) {
        const kind = [missing[0]?.copy.kind, missing[0]?.copy.scope].filter(Boolean).join(", ");
        setErrors((er) => ({ ...er, [tool.id]: t("update.noMatchingSetup", { kind }) }));
        return;
      }
      setBusy((b) => ({ ...b, [tool.id]: true }));
      const failures: string[] = [];
      let last: UpdateOutcome | null = null;
      let done = 0;
      let renamedFrom: string | null = null;
      try {
        for (const { copy, variant } of plans) {
          if (!variant) {
            failures.push(t("update.noMatchingSetup", { kind: [copy.kind, copy.scope].filter(Boolean).join(", ") }));
            continue;
          }
          try {
            last = await updateTool({
              id: tool.id,
              repo: tool.repo ?? "",
              variant,
              displayName: tool.name,
              pubkey: tool.pubkey,
              allowUnsigned: tool.allowUnsigned,
              exePath: copy.exePath,
              legacyUninstall: copy.legacyUninstall,
            });
            if (last.removedLegacy && copy.legacyName) renamedFrom = copy.legacyName;
            done += 1;
          } catch (e) {
            failures.push(String(e));
          }
          setProgress(({ [tool.id]: _drop, ...rest }) => rest);
          setPhases(({ [tool.id]: _drop, ...rest }) => rest);
        }
        const version = release?.version ?? "";
        if (last && done > 0) {
          const key =
            last.mode !== "updated"
              ? "installedDone"
              : done > 1
                ? "update.doneCopies"
                : last.restartRequired
                  ? "update.restartRequired"
                  : last.relaunched
                    ? "update.doneRelaunched"
                    : "update.done";
          const renamed = renamedFrom ? ` ${t("update.renamedDone", { from: renamedFrom, to: tool.name })}` : "";
          setNotes((n) => ({ ...n, [tool.id]: t(key, { version, count: done }) + renamed }));
        }
        if (failures.length > 0) {
          setErrors((er) => ({ ...er, [tool.id]: `${t("errors.updateFailed")}: ${failures.join(" · ")}` }));
        }
        void scanInstalled();
      } finally {
        setBusy(({ [tool.id]: _drop, ...rest }) => rest);
        setProgress(({ [tool.id]: _drop, ...rest }) => rest);
        setPhases(({ [tool.id]: _drop, ...rest }) => rest);
      }
    },
    [releases, installed, t, scanInstalled],
  );

  // De update uit `--update <id>`, zodra de versies vers zijn en de scan klaar is.
  useEffect(() => {
    if (!pendingUpdate || !scanned || refreshing) return;
    setPendingUpdate(null);
    const tool = DESKTOP_TOOLS.find((x) => x.id === pendingUpdate);
    if (!tool) return;
    const status = deriveStatus(tool, installed[tool.id], releases[tool.id]);
    if (status === "update_available") void handleUpdate(tool);
    else if (status === "installed_latest")
      setNotes((n) => ({ ...n, [tool.id]: t("update.alreadyCurrent", { version: installed[tool.id]?.version ?? "" }) }));
  }, [pendingUpdate, scanned, refreshing, installed, releases, handleUpdate, t]);

  const handleCancelUpdate = useCallback((tool: CatalogTool) => {
    void cancelUpdate(tool.id);
  }, []);

  const handleInstall = useCallback(
    async (tool: CatalogTool) => {
      const release = releases[tool.id];
      if (!release?.assetUrl || !release.assetName) return;
      // Een geïnstalleerde tool met een bekende installatiesoort wordt stil
      // bijgewerkt; een nieuwe installatie doorloopt gewoon de setup.
      const current = installed[tool.id];
      if (current?.kind && deriveStatus(tool, current, release) === "update_available") {
        return handleUpdate(tool);
      }
      setBusy((b) => ({ ...b, [tool.id]: true }));
      setErrors(({ [tool.id]: _drop, ...rest }) => rest);
      setNotes(({ [tool.id]: _drop, ...rest }) => rest);
      try {
        const outcome = await downloadAndRunInstaller(
          tool.id,
          tool.repo ?? "",
          release.assetUrl,
          release.assetName,
          tool.name,
          { signature: release.signature, pubkey: tool.pubkey, allowUnsigned: tool.allowUnsigned },
        );
        // Op Linux is de tool direct geïnstalleerd (geen setup-UI): andere
        // melding, en meteen opnieuw scannen zodat de status verspringt.
        setNotes((n) => ({
          ...n,
          [tool.id]: t(outcome.mode === "installed" ? "installedDone" : "installerStarted"),
        }));
        if (outcome.mode === "installed") void scanInstalled();
      } catch (e) {
        setErrors((er) => ({
          ...er,
          [tool.id]: `${t("errors.installFailed")}: ${String(e)}`,
        }));
      } finally {
        setBusy(({ [tool.id]: _drop, ...rest }) => rest);
        setProgress(({ [tool.id]: _drop, ...rest }) => rest);
      }
    },
    [releases, installed, t, scanInstalled, handleUpdate],
  );

  const handleLaunch = useCallback(
    async (tool: CatalogTool) => {
      const exe = installed[tool.id]?.exePath;
      if (!exe) return;
      try {
        await launchTool(exe);
      } catch (e) {
        setErrors((er) => ({ ...er, [tool.id]: String(e) }));
      }
    },
    [installed],
  );

  // Verwijderen: de backend zoekt zelf op hoe (register of AppImage-map), zodat
  // het scherm nooit een opdracht doorgeeft. Een tool die twee keer op de pc
  // staat, gaat helemaal weg.
  const handleUninstall = useCallback(
    async (tool: CatalogTool) => {
      setBusy((b) => ({ ...b, [tool.id]: true }));
      setRemoving((r) => ({ ...r, [tool.id]: true }));
      setErrors(({ [tool.id]: _drop, ...rest }) => rest);
      setNotes(({ [tool.id]: _drop, ...rest }) => rest);
      try {
        await uninstallTool(tool);
        setNotes((n) => ({ ...n, [tool.id]: t("uninstall.done") }));
      } catch (e) {
        setErrors((er) => ({ ...er, [tool.id]: `${t("uninstall.failed")}: ${String(e)}` }));
      } finally {
        await scanInstalled();
        setBusy(({ [tool.id]: _drop, ...rest }) => rest);
        setRemoving(({ [tool.id]: _drop, ...rest }) => rest);
      }
    },
    [t, scanInstalled],
  );

  const hasUpdate = useCallback(
    (tool: CatalogTool) => deriveStatus(tool, installed[tool.id], releases[tool.id]) === "update_available",
    [installed, releases],
  );

  // ── Zelf-update: eigen versie vergelijken met de laatste release ──
  // Verse opstart-check heeft voorrang op de gecachete waarde.
  const selfRelease = selfReleaseFresh ?? releases[SELF_ID];
  const selfLatest = selfRelease?.ok ? selfRelease.version : null;
  const selfUpdateAvailable =
    !!appVersion && !!selfLatest && compareVersions(appVersion, selfLatest) < 0;

  const handleSelfUpdate = useCallback(async () => {
    if (!selfRelease?.assetUrl || !selfRelease.assetName) return;
    setBusy((b) => ({ ...b, [SELF_ID]: true }));
    setErrors(({ [SELF_ID]: _drop, ...rest }) => rest);
    setNotes(({ [SELF_ID]: _drop, ...rest }) => rest);
    try {
      const outcome = await downloadAndRunInstaller(
        SELF_ID,
        SELF_REPO,
        selfRelease.assetUrl,
        selfRelease.assetName,
      );
      // Windows: de setup werkt de installer stil bij en start hem opnieuw; deze
      // installer moet daarvoor nu dicht.
      if (outcome.mode === "selfUpdating") {
        setNotes((n) => ({ ...n, [SELF_ID]: t("selfUpdate.updating") }));
        await quitInstaller().catch(() => {});
        return;
      }
      // Op Linux is de eigen AppImage al vervangen — alleen nog herstarten.
      setNotes((n) => ({
        ...n,
        [SELF_ID]: t(
          outcome.mode === "selfReplaced" ? "selfUpdate.restartToApply" : "selfUpdate.started",
        ),
      }));
    } catch (e) {
      setErrors((er) => ({ ...er, [SELF_ID]: `${t("errors.installFailed")}: ${String(e)}` }));
    } finally {
      setBusy(({ [SELF_ID]: _drop, ...rest }) => rest);
      setProgress(({ [SELF_ID]: _drop, ...rest }) => rest);
    }
  }, [selfRelease, t]);

  const updateCount = useMemo(() => DESKTOP_TOOLS.filter(hasUpdate).length, [hasUpdate]);

  // Alles bijwerken: een voor een, zodat elke update zo nodig kan wachten tot de
  // gebruiker die app sluit.
  // Tijdens Alles bijwerken kan de gebruiker een tool verwijderen of zelf
  // bijwerken. Kijk dus per tool hoe het er dan voor staat, niet bij de klik.
  const now = useRef({ hasUpdate, busy, handleInstall });
  now.current = { hasUpdate, busy, handleInstall };
  const handleUpdateAll = useCallback(async () => {
    for (const tool of DESKTOP_TOOLS.filter(now.current.hasUpdate)) {
      if (now.current.hasUpdate(tool) && !now.current.busy[tool.id]) await now.current.handleInstall(tool);
    }
  }, []);

  const stateOf = useCallback(
    (tool: CatalogTool): ToolState => ({
      status: deriveStatus(tool, installed[tool.id], releases[tool.id]),
      installed: installed[tool.id],
      release: releases[tool.id],
      progress: progress[tool.id],
      busy: busy[tool.id],
      removing: removing[tool.id],
      error: errors[tool.id],
      note: notes[tool.id],
      phase: phases[tool.id],
    }),
    [installed, releases, progress, busy, removing, errors, notes, phases],
  );

  return {
    installed,
    known,
    refreshing,
    lastRefresh,
    updateCount,
    stateOf,
    refresh,
    install: handleInstall,
    cancel: handleCancelUpdate,
    launch: handleLaunch,
    uninstall: handleUninstall,
    updateAll: handleUpdateAll,
    self: {
      version: appVersion,
      latest: selfLatest,
      release: selfRelease,
      updateAvailable: selfUpdateAvailable,
      state: { busy: busy[SELF_ID], progress: progress[SELF_ID], error: errors[SELF_ID], note: notes[SELF_ID] },
      update: handleSelfUpdate,
    },
  };
}

export type Tools = ReturnType<typeof useTools>;
