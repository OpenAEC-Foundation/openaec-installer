/**
 * Catalogus van OpenAEC Foundation tools.
 *
 * - `desktop`-tools hebben installers op GitHub Releases (Windows-setup en
 *   AppImage); de app detecteert de geïnstalleerde versie op Windows via het
 *   register (`registryName` = DisplayName in de Uninstall-sleutel, `exeName` =
 *   fallback om de exe te vinden als het register geen pad geeft) en op Linux
 *   via de eigen beheerde AppImage-map.
 * - `web`-tools draaien in de browser en worden als snelkoppeling geopend.
 *
 * Welke tools erin staan, de namen en de omschrijvingen komen van
 * https://open-aec.com/ (zie ALL_TOOLS); de volgorde is die van MATURITY.
 */

export type ToolKind = "desktop" | "web";

export type Category =
  | "calculatie"
  | "cad"
  | "constructief"
  | "geotechniek"
  | "bim"
  | "planning"
  | "documenten"
  | "ai"
  | "energie"
  | "veld"
  | "gis";

export interface CatalogTool {
  id: string;
  name: string;
  kind: ToolKind;
  category: Category;
  /** GitHub repo als "owner/naam" (alleen desktop-tools). */
  repo?: string;
  /** DisplayName in de Windows Uninstall-registersleutel. */
  registryName?: string;
  /**
   * Begin van de naam van het installer-asset, voor een release met de setups
   * van meerdere apps (zoals Open Office Studio). Zonder prefix telt elk asset.
   */
  assetPrefix?: string;
  /** Verwachte exe-naam (fallback voor pad-detectie). */
  exeName?: string;
  /**
   * Vorige namen in het register (DisplayName). Een installatie onder zo'n naam
   * telt als deze tool; de kaart meldt bij bijwerken dat de naam verandert, en na
   * de update ruimt de installer de installatie onder de oude naam op.
   */
  legacyNames?: string[];
  /**
   * Publieke minisign-sleutel van de tool, gelijk aan `plugins.updater.pubkey`
   * in diens `tauri.conf.json`. Met een sleutel leest de installer eerst de
   * `latest.json` van de release (met terugval op de GitHub API) en installeert
   * hij alleen als de handtekening van de download klopt. Zet hem alleen als die
   * `latest.json` dezelfde soort setup aanbiedt als de API-route: Open PDF
   * Studio ondertekent alleen zijn systeembrede setup, terwijl de installer de
   * per-gebruiker-setup kiest, dus die krijgt (nog) geen sleutel.
   */
  pubkey?: string;
  /**
   * Expliciete opt-out voor de Authenticode-controle van gedownloade
   * installatiebestanden op Windows. Alleen voor community-tools wier releases
   * niet ondertekend zijn. Standaard moet een gedownload `.exe`/`.msi` een
   * geldige handtekening hebben, of via `pubkey` geverifieerd zijn.
   */
  allowUnsigned?: boolean;
  /**
   * De tool houdt zich aan de afspraak voor opdrachten (OpenAEC-Blueprint,
   * docs/opdrachten.md): `key` is hoe hij zichzelf noemt (`planner`), `cli` zijn
   * programma voor de opdrachtregel (`planner-cli`) en `since` de eerste versie
   * die dat meelevert. Zonder dit veld gebruikt AI de oude route van de tool.
   */
  commands?: { key: string; cli: string; since: string };
  /** Web-app of demo-URL. */
  webUrl?: string;
  /** Productpagina op open-aec.com. */
  siteUrl?: string;
  /**
   * Lokaal gebundelde previewafbeelding (van open-aec.com), pad onder /previews/.
   * Staat in het detailvenster van de tool.
   */
  preview?: string;
  /**
   * App-pictogram van de tool, pad onder /logos/ (hetzelfde als op open-aec.com).
   * Zonder logo toont de app het categorie-icoon.
   */
  logo?: string;
  /** Een paar woorden voor op het blok; de hele omschrijving staat in de details. */
  tagline: { nl: string; en: string };
  description: { nl: string; en: string };
  /** Fase op open-aec.com, als die er is (gelezen 2026-10-22). */
  stage?: "alpha" | "beta" | "development";
  /** De maker, als dat niet OpenAEC is. */
  author?: string;
  /**
   * Tijdelijk uit de app gehouden: de tool verdwijnt uit het overzicht, uit de
   * registerscan en uit de release-check; weghalen van deze vlag zet de tool in
   * één keer weer terug. Een tool die niet meer op de website staat, gaat uit de
   * lijst in plaats van hier verborgen te blijven.
   */
  hidden?: boolean;
}

/**
 * Alle entries, inclusief verborgen. Gebruik CATALOG tenzij je bewust ook de verborgen tools nodig hebt.
 *
 * Alleen tools die op https://open-aec.com/ staan, in de volgorde van het
 * ecosysteemoverzicht daar (gelezen 2026-11-19). Namen, omschrijvingen
 * en schermafbeeldingen komen van de website. Kaarten zonder iets
 * om te installeren of te openen (alleen "binnenkort", een standaard of een
 * uitbreiding op een andere tool) en tools die de website als "retired"
 * markeert, staan er niet in.
 */
export const ALL_TOOLS: CatalogTool[] = [
  // ─── Desktop-tools (installers via GitHub Releases) ───
  {
    // Opvolger van Open 3D Viewer Studio: dezelfde app, die nu Viewer, Modeller
    // en BIM Validator bevat. De setup houdt de map en de uninstall-sleutel van
    // de oude naam aan; alleen de DisplayName is nieuw.
    id: "open-bim-suite",
    logo: "/logos/open-bim-suite.svg",
    name: "Open BIM Suite",
    preview: "/previews/open-bim-suite.jpg",
    kind: "desktop",
    category: "bim",
    stage: "development",
    repo: "OpenAEC-Foundation/open-bim-suite",
    registryName: "Open BIM Suite",
    legacyNames: ["Open 3D Viewer Studio"],
    exeName: "open-3d-viewer.exe",
    webUrl: "https://open-3d-viewer.open-aec.com/?product=modeller",
    siteUrl: "https://open-aec.com/open-bim-suite/",
    tagline: { nl: "BIM bekijken, maken en controleren", en: "View, build and check BIM" },
    description: {
      nl: "N in één: de toekomstige everything-app voor BIM. Nu al Viewer, Modeller en BIM Validator in één programma.",
      en: "N in One: the future everything BIM app. Already Viewer, Modeller and BIM Validator in one program.",
    },
  },
  {
    id: "open-cad-studio",
    logo: "/logos/open-cad-studio.svg",
    name: "Open CAD Studio",
    preview: "/previews/open-cad-studio.jpg",
    kind: "desktop",
    category: "cad",
    repo: "HakanSeven12/OpenCADStudio",
    registryName: "Open CAD Studio",
    exeName: "OpenCADStudio.exe",
    // De releases van dit community-project zijn niet Authenticode-ondertekend;
    // de download-URL is gepind op dit repo en landt niet in %TEMP%.
    allowUnsigned: true,
    webUrl: "https://www.opencadstudio.com/app/",
    siteUrl: "https://open-aec.com/open-cad-studio/",
    tagline: { nl: "2D- en 3D-tekenen in DWG", en: "2D and 3D drawing in DWG" },
    description: {
      nl: "Volwaardige 2D- en 3D-CAD in Rust die DWG en DXF leest en schrijft. Communityproject van Hakan Seven.",
      en: "Full 2D and 3D CAD in Rust that reads and writes DWG and DXF. Community project by Hakan Seven.",
    },
    author: "Hakan Seven",
  },
  {
    id: "open-pdf-studio",
    logo: "/logos/open-pdf-studio.png",
    name: "Open PDF Studio",
    preview: "/previews/open-pdf-studio.jpg",
    kind: "desktop",
    category: "documenten",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-pdf-studio",
    registryName: "Open PDF Studio",
    exeName: "open-pdf-studio.exe",
    webUrl: "https://open-pdf-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-pdf-studio/",
    tagline: { nl: "PDF bewerken en meten", en: "Edit and measure PDFs" },
    description: {
      nl: "PDF-editor met eigen Rust-engine: annoteren, meten op schaal, formulieren en redigeren. In 39 talen.",
      en: "PDF editor with its own Rust engine: annotate, measure to scale, fill forms and redact. In 39 languages.",
    },
  },
  {
    id: "open-calculations-studio",
    logo: "/logos/open-calculations-studio.png",
    name: "Open CalcSheet Studio",
    preview: "/previews/open-calculations-studio.jpg",
    kind: "desktop",
    category: "constructief",
    stage: "beta",
    repo: "OpenAEC-Foundation/Open-CalcSheet-Studio",
    registryName: "Open CalcSheet Studio",
    legacyNames: ["Open Calculations Studio"],
    exeName: "open-calcsheet-studio.exe",
    webUrl: "https://open-calculations-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-calcsheet-studio/",
    tagline: { nl: "Constructieve berekeningen", en: "Structural calculations" },
    description: {
      nl: "Constructieve handberekeningen met eenheden, formules, tekeningen en IFC-export.",
      en: "Structural hand calculations with units, formulas, drawings and IFC export.",
    },
  },
  {
    id: "open-planner-studio",
    logo: "/logos/open-planner-studio.png",
    name: "Open Planner Studio",
    preview: "/previews/open-planner-studio.jpg",
    kind: "desktop",
    category: "planning",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-planner-studio",
    registryName: "Open Planner Studio",
    exeName: "open-planner-studio.exe",
    pubkey:
      "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDI4QUM4RjA4QTg3QzkwQ0QKUldUTmtIeW9DSStzS0RyRytOY0VQNVBqREY2cm5NakpIMlBnb2ZIVm8rWE12YmI0aTYyUlI0MnMK",
    webUrl: "https://open-planner-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-planner-studio/",
    tagline: { nl: "Planning en Gantt", en: "Planning and Gantt" },
    description: {
      nl: "Planning voor bouw, GWW en civiel: Gantt, kritiek pad, resources en voortgang.",
      en: "Scheduling for construction, infrastructure and civil works: Gantt, critical path, resources and progress.",
    },
  },
  {
    id: "open-pointcloud-studio",
    logo: "/logos/open-pointcloud-studio.png",
    name: "Open Pointcloud Studio",
    preview: "/previews/open-pointcloud-studio.jpg",
    kind: "desktop",
    category: "bim",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-pointcloud-studio",
    registryName: "Open Pointcloud Studio",
    exeName: "open-pointcloud-studio.exe",
    webUrl: "https://open-pointcloud-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-pointcloud-studio/",
    tagline: { nl: "Puntenwolken en scans", en: "Point clouds and scans" },
    description: {
      nl: "Puntenwolken openen, meten en doorsnijden: LAS, LAZ, E57 en complete scanprojecten.",
      en: "Open, measure and section point clouds: LAS, LAZ, E57 and complete scan projects.",
    },
  },
  {
    id: "open-calc-studio",
    logo: "/logos/open-calc-studio.png",
    name: "Open Calc Studio",
    preview: "/previews/open-calc-studio.jpg",
    kind: "desktop",
    category: "calculatie",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-calc-studio",
    registryName: "Open Calc Studio",
    // Deze tool zet mainBinaryName in tauri.conf.json, waardoor de binary niet
    // de Cargo-naam (open-calc-studio) krijgt maar de productnaam.
    exeName: "Open Calc Studio.exe",
    webUrl: "https://open-calc-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-calc-studio/",
    tagline: { nl: "Begroten en ramen", en: "Cost estimating" },
    description: {
      nl: "Kostenramingen en begrotingen voor bouw, GWW en civiele projecten.",
      en: "Cost estimates and budgets for buildings, infrastructure and civil works.",
    },
  },
  {
    // De release bevat ook de losse apps (Writer, Spreadsheet, …); de installer
    // neemt de setup van Open Office Studio zelf.
    id: "open-office-studio",
    logo: "/logos/open-office-studio.png",
    name: "Open Office Studio",
    preview: "/previews/open-office-studio.jpg",
    kind: "desktop",
    category: "documenten",
    stage: "alpha",
    repo: "OpenAEC-Foundation/open-office-studio",
    assetPrefix: "Open.Office.Studio_",
    registryName: "Open Office Studio",
    exeName: "open-office-studio.exe",
    siteUrl: "https://open-aec.com/open-office-studio/",
    tagline: { nl: "Tekst, rekenblad en mail", en: "Documents, sheets and mail" },
    description: {
      nl: "Tekst, rekenblad, presentaties, notities, e-mail en Access-databases op je eigen computer.",
      en: "Documents, spreadsheets, presentations, notes, email and Access databases on your own computer.",
    },
  },
  {
    id: "open-geotechniek-studio",
    logo: "/logos/open-geotechniek-studio.png",
    name: "Open Geotechniek Studio",
    preview: "/previews/open-geotechniek-studio.jpg",
    kind: "desktop",
    category: "geotechniek",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-geotechniek-studio",
    registryName: "Open Geotechniek Studio",
    exeName: "open-geotechniek-studio.exe",
    webUrl: "https://open-geotechniek-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-geotechniek-studio/",
    tagline: { nl: "Sonderingen en grondonderzoek", en: "CPTs and soil data" },
    description: {
      nl: "Bekijk en analyseer sonderingen (CPT, GEF en BRO-xml) voor fundering en grondwerk.",
      en: "View and analyse cone penetration tests (CPT, GEF and BRO-xml) for foundations and earthworks.",
    },
  },
  {
    id: "open-field-studio",
    logo: "/logos/open-field-studio.png",
    name: "Open Field Studio",
    preview: "/previews/open-field-studio.jpg",
    kind: "desktop",
    category: "veld",
    stage: "beta",
    repo: "OpenAEC-Foundation/Open-Field-Studio",
    registryName: "Open Field Studio",
    exeName: "open-field-studio.exe",
    webUrl: "https://open-field-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-field-studio/",
    tagline: { nl: "Inspectie en oplevering", en: "Inspection and handover" },
    description: {
      nl: "Inspectie en oplevering: gebreken op de plattegrond, checklists (NEN 2767) en handtekeningen. Werkt offline.",
      en: "Inspection and handover: defects on the floor plan, checklists (NEN 2767) and signatures. Works offline.",
    },
  },
  {
    id: "monty-ifc-viewer",
    logo: "/logos/monty-ifc-viewer.png",
    name: "Monty IFC Viewer",
    preview: "/previews/monty-ifc-viewer.jpg",
    kind: "desktop",
    category: "bim",
    repo: "OpenAEC-Foundation/monty-ifc-viewer",
    registryName: "Monty IFC Viewer",
    exeName: "monty-ifc-viewer.exe",
    webUrl: "https://monty-ifc-viewer.open-aec.com/",
    siteUrl: "https://open-aec.com/monty-ifc-viewer/",
    tagline: { nl: "IFC bekijken op de bouw", en: "View IFC on site" },
    description: {
      nl: "IFC-viewer voor montage op de bouw: open BIM-modellen snel bekijken op tablet en telefoon.",
      en: "IFC viewer for assembly on site: quickly inspect open BIM models on tablet and phone.",
    },
  },
  {
    id: "open-paint-studio",
    logo: "/logos/open-paint-studio.png",
    name: "Open Paint Studio",
    preview: "/previews/open-paint-studio.jpg",
    kind: "desktop",
    category: "documenten",
    stage: "alpha",
    repo: "OpenAEC-Foundation/open-paint-studio",
    // De setup registreert zich onder de productnaam uit tauri.conf.json.
    registryName: "OpenAEC Paint Studio",
    exeName: "openaec-paint-studio.exe",
    siteUrl: "https://open-aec.com/open-paint-studio/",
    tagline: { nl: "Beelden bewerken en schetsen", en: "Edit images and sketch" },
    description: {
      nl: "Eenvoudige beeldbewerker: schetsen en markeren, met bewerkbare vectorobjecten en MCP voor AI.",
      en: "Simple image editor: sketch and mark up, with editable vector objects and MCP for AI.",
    },
  },
  {
    id: "open-bim-validator",
    logo: "/logos/open-bim-validator.svg",
    name: "Open BIM Validator",
    preview: "/previews/open-bim-validator.jpg",
    kind: "desktop",
    category: "bim",
    repo: "OpenAEC-Foundation/OpenAEC-BIM-validator",
    // De setup registreert zich onder de productnaam uit tauri.conf.json.
    registryName: "BIM Validator",
    exeName: "openaec-bim-validator.exe",
    siteUrl: "https://open-aec.com/open-bim-validator/",
    tagline: { nl: "BIM-modellen controleren", en: "Check BIM models" },
    description: {
      nl: "Modellen samen controleren: IFC-modellen naast elkaar, toetsen aan IDS, botsingen zoeken en issues vastleggen in BCF.",
      en: "Check models together: IFC models side by side, checked against IDS, clashes found and issues recorded in BCF.",
    },
  },
  {
    // De sync-client van de OpenAEC SuperCloud (repo openaec-cloud-desktop); tot
    // versie 0.4 heette hij "OpenAEC Storage". Een systeemvak-app: sluiten verbergt
    // het venster, afsluiten gaat via het systeemvak. De setup is per gebruiker.
    // In het register heet hij "OpenAEC Desktop App"; hier de naam van de kaart op
    // de website.
    id: "openaec-cloud-desktop",
    logo: "/logos/openaec-cloud-desktop.svg",
    name: "OpenAEC SuperCloud",
    preview: "/previews/openaec-cloud-desktop.jpg",
    kind: "desktop",
    category: "documenten",
    stage: "development",
    repo: "OpenAEC-Foundation/openaec-cloud-desktop",
    registryName: "OpenAEC Desktop App",
    exeName: "openaec-cloud.exe",
    pubkey:
      "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IEY1Nzg3M0JEQzQxRTNBQjQKUldTME9oN0V2WE40OWZRMCs3eHNSQkxhTEhuOHp1Q0s4dWdOKzJaQXFmK3NQdFJyMCtVTjhDSU8K",
    siteUrl: "https://open-aec.com/openaec-cloud/",
    tagline: { nl: "Je eigen cloud", en: "Your own cloud" },
    description: {
      nl: "Eigen cloud, account en inlog voor het hele OpenAEC-ecosysteem. Zelf gehost en open.",
      en: "Own cloud, account and sign-in for the whole OpenAEC ecosystem. Self-hosted and open.",
    },
  },
  {
    id: "open-speech-studio",
    logo: "/logos/open-speech-studio.png",
    name: "Open Speech Studio",
    preview: "/previews/open-speech-studio.jpg",
    kind: "desktop",
    category: "ai",
    stage: "beta",
    repo: "OpenAEC-Foundation/open-speech-studio",
    registryName: "Open Speech Studio",
    exeName: "open-speech-studio.exe",
    siteUrl: "https://open-aec.com/open-speech-studio/",
    tagline: { nl: "Spraak naar tekst en notulen", en: "Speech to text and minutes" },
    description: {
      nl: "Lokale spraak-naar-tekst en notulen voor bouwoverleg, zonder cloud.",
      en: "Local speech-to-text and meeting notes for project meetings, without the cloud.",
    },
  },

  // ─── Webtools (openen in een tabblad of de browser) ───
  {
    id: "y-app",
    name: "Y-app",
    preview: "/previews/y-app.jpg",
    kind: "web",
    category: "planning",
    stage: "beta",
    webUrl: "https://y-app.impertio.app",
    siteUrl: "https://open-aec.com/y-app/",
    tagline: { nl: "Mail, uren en projecten", en: "Mail, hours and projects" },
    description: {
      nl: "De everything-app: mail, ERP, uren, offertes, projecten en planning in één tool, op ERPNext.",
      en: "The everything app: mail, ERP, hours, quotes, projects and planning in one tool, on ERPNext.",
    },
  },
  {
    id: "pile-plan-studio",
    logo: "/logos/pile-plan-studio.png",
    name: "Open Pile Plan Studio",
    preview: "/previews/pile-plan-studio.jpg",
    kind: "desktop",
    category: "constructief",
    stage: "beta",
    repo: "OpenAEC-Foundation/pile-plan-studio",
    registryName: "Open Pile Plan Studio",
    exeName: "pile-plan-studio.exe",
    webUrl: "https://pile-plan-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-pile-plan-studio/",
    tagline: { nl: "Palenplannen", en: "Pile plans" },
    description: {
      nl: "Vergelijk en optimaliseer paalconfiguraties per belastinglocatie tot een praktisch paalplan.",
      en: "Compare and optimise pile configurations per load location into a practical pile plan.",
    },
  },
  {
    id: "open-energy-studio",
    logo: "/logos/open-energy-studio.png",
    name: "Open Energy Studio",
    preview: "/previews/open-energy-studio.jpg",
    kind: "web",
    category: "energie",
    stage: "beta",
    webUrl: "https://open-energy-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-energy-studio/",
    tagline: { nl: "Energieprestatie en label", en: "Energy performance and label" },
    description: {
      nl: "Energieprestatie volgens NTA 8800: BENG, energielabel en TOjuli, met rapport.",
      en: "Energy performance to NTA 8800: BENG, energy label and summer overheating, with report.",
    },
  },
  {
    id: "ifccad",
    logo: "/logos/ifccad.svg",
    name: "IFCCAD",
    preview: "/previews/ifccad.jpg",
    kind: "web",
    category: "cad",
    stage: "development",
    webUrl: "https://ifccad-explorer.open-aec.com/",
    siteUrl: "https://open-aec.com/ifccad/",
    tagline: { nl: "CAD-formaat op IFCX", en: "CAD format on IFCX" },
    description: {
      nl: "Open CAD-formaat op IFCX, met native alpha, maatvoering en DWG/DXF-uitwisseling via de Format Explorer.",
      en: "Open CAD format using IFCX, with a native alpha, dimensions and DWG/DXF exchange through the Format Explorer.",
    },
  },
  {
    id: "open-heatloss-studio",
    logo: "/logos/open-heatloss-studio.png",
    name: "Open Heatloss Studio",
    preview: "/previews/open-heatloss-studio.jpg",
    kind: "web",
    category: "energie",
    stage: "alpha",
    webUrl: "https://open-heatloss-studio.open-aec.com/",
    siteUrl: "https://open-aec.com/open-heatloss-studio/",
    tagline: { nl: "Warmteverlies per ruimte", en: "Heat loss per room" },
    description: {
      nl: "Warmteverliesberekening per ruimte volgens NEN 12831: transmissie en ventilatie.",
      en: "Heat loss calculation per room to NEN 12831: transmission and ventilation.",
    },
  },
  {
    id: "open-books",
    logo: "/logos/open-books.svg",
    name: "Open Books Studio",
    preview: "/previews/open-books.jpg",
    kind: "web",
    category: "documenten",
    stage: "development",
    webUrl: "https://open-books.open-aec.com/",
    siteUrl: "https://open-aec.com/open-books/",
    tagline: { nl: "Oude bouwkundige boeken", en: "Historic building books" },
    description: {
      nl: "Oude bouwkundige boeken ingescand en doorzoekbaar, voor onderzoek en restauratie.",
      en: "Old building books scanned and searchable, for research and restoration.",
    },
  },
];

/**
 * De volgorde in de app: de meest volwassen tool bovenaan.
 *
 * Eerst de fase (geen fase of beta, dan alpha, dan in ontwikkeling), daarbinnen
 * hoe lang de tool al wordt uitgebracht, hoe vaak hij is gedownload en hoeveel
 * meldingen er zijn opgelost (cijfers van GitHub, 2026-12-23). Open CAD Studio,
 * Open PDF Studio en Open Planner Studio steken daar ver bovenuit. Monty en
 * Open BIM Validator hebben geen fase, maar wel maar drie releases; zij staan
 * daarom na de beta's. Een nieuwe tool krijgt hier een plek; een test bewaakt dat.
 */
export const MATURITY: readonly string[] = [
  "open-cad-studio",
  "open-pdf-studio",
  "open-planner-studio",
  "open-calc-studio",
  "open-pointcloud-studio",
  "open-calculations-studio",
  "open-geotechniek-studio",
  "pile-plan-studio",
  "open-field-studio",
  "open-speech-studio",
  "monty-ifc-viewer",
  "open-bim-validator",
  "open-office-studio",
  "open-paint-studio",
  "open-bim-suite",
  "openaec-cloud-desktop",
  "y-app",
  "open-energy-studio",
  "open-heatloss-studio",
  "ifccad",
  "open-books",
];

const maturityOf = (tool: CatalogTool) => {
  const at = MATURITY.indexOf(tool.id);
  return at === -1 ? MATURITY.length : at;
};

/** De zichtbare catalogus op volwassenheid, zonder wat tijdelijk verborgen is. */
export const CATALOG: CatalogTool[] = ALL_TOOLS.filter((t) => !t.hidden).sort((a, b) => maturityOf(a) - maturityOf(b));

export const DESKTOP_TOOLS = CATALOG.filter((t) => t.kind === "desktop");
export const WEB_TOOLS = CATALOG.filter((t) => t.kind === "web");

/**
 * De installer zelf. Staat bewust niet in CATALOG (hij hoort niet als kaart in
 * het overzicht), maar wordt wel meegenomen in de release-check zodat de app
 * kan zien of er een nieuwere versie van zichzelf is en zich kan bijwerken.
 * Onze eigen setup installeert per gebruiker → bijwerken vraagt geen
 * beheerdersrechten.
 */
export const SELF_ID = "openaec-installer";
export const SELF_REPO = "OpenAEC-Foundation/openaec-installer";
