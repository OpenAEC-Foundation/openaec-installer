import type { CatalogTool } from "../data/catalog";
import type { InstalledTool } from "./api";
import { compareVersions } from "./status";

/** Een geïnstalleerde tool die een `.ifcx` opent, of dat na bijwerken doet. */
export interface IfcxOpener {
  tool: CatalogTool;
  /** De geïnstalleerde versie is te oud: die negeert het bestand. */
  outdated: boolean;
}

/** De tools voor de keuze na een dubbelklik op een `.ifcx`, in de volgorde van de catalogus. */
export function ifcxOpeners(tools: CatalogTool[], installed: Record<string, InstalledTool>): IfcxOpener[] {
  const openers = tools.flatMap((tool) => {
    const found = installed[tool.id];
    if (!tool.opensIfcxSince || !found?.exePath) return [];
    return [{ tool, outdated: !!found.version && compareVersions(found.version, tool.opensIfcxSince) < 0 }];
  });
  return [...openers.filter((o) => !o.outdated), ...openers.filter((o) => o.outdated)];
}

/** De bestandsnaam uit een Windows- of Unix-pad. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).pop() || path;
}
