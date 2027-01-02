# OpenAEC Installer

[![Laatste release](https://img.shields.io/github/v/release/OpenAEC-Foundation/openaec-installer?color=D97706&label=release)](https://github.com/OpenAEC-Foundation/openaec-installer/releases/latest)
[![Build and Release](https://github.com/OpenAEC-Foundation/openaec-installer/actions/workflows/release.yml/badge.svg)](https://github.com/OpenAEC-Foundation/openaec-installer/actions/workflows/release.yml)
[![CI](https://github.com/OpenAEC-Foundation/openaec-installer/actions/workflows/ci.yml/badge.svg)](https://github.com/OpenAEC-Foundation/openaec-installer/actions/workflows/ci.yml)
[![Downloads](https://img.shields.io/github/downloads/OpenAEC-Foundation/openaec-installer/total?color=D97706)](https://github.com/OpenAEC-Foundation/openaec-installer/releases)
[![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-D97706)](#downloaden)
[![License: CC BY-SA 4.0](https://img.shields.io/badge/license-CC%20BY--SA%204.0-D97706)](LICENSE)

De centrale hub voor de open source bouwsoftware van de [OpenAEC Foundation](https://open-aec.com/): één plek om alle apps te installeren, bij te werken en te openen, om AI ermee te laten werken en om de huisstijl van je bedrijf te maken. Niet te verwarren met de [OpenAEC Desktop App](https://github.com/OpenAEC-Foundation/openaec-cloud-desktop), de sync-client van de OpenAEC SuperCloud.

## Functies

- **Alle apps in blokken**: eerst wat er geïnstalleerd is, dan wat je kunt installeren met de meest volwassen app voorop, dan de webtools
- **Installeren en bijwerken met één klik**, zonder vragen. Staat een app open, dan wacht de launcher tot je haar sluit, en opent hij haar daarna weer. Er gaat dus nooit werk verloren
- **Bijwerken vanuit de app zelf**: een app die de [afspraak](https://github.com/OpenAEC-Foundation/OpenAEC-Blueprint) volgt, laat het bijwerken aan de launcher over als die er is, en doet het anders zelf
- **Vanzelf bijhouden**, als je dat aanzet: apps bijwerken zodra ze dicht zijn, een melding bij een nieuwe versie, en aan blijven in de tray
- **Eén AI-verbinding**: verbind Claude, Codex, Cursor, VS Code, Antigravity, OpenCode, Pi, Mistral Vibe en andere met één klik, of laat je agent zichzelf verbinden. Het AI-programma bereikt dan de launcher en alle apps die jij toestaat. Zie [Eén AI-verbinding](#eén-ai-verbinding)
- **Alles is een opdracht**: wat het scherm kan, kan ook met `launcher-cli`. Zie [Opdrachten](#opdrachten)
- **Webtools in tabbladen**, die blijven staan zoals je ze achterliet. Een webtool kan via de launcher projecten als bestand openen en bewaren
- **Huisstijlmaker**: begin met de voorbeeldhuisstijl, pas alles in `brand.yaml` aan, bekijk een voorbeeld en sla het op. Rapporten uit elke OpenAEC-app op de computer gebruiken hem daarna. Zie [docs/huisstijl.md](docs/huisstijl.md)
- **Vijf thema's, drie tekstgroottes, Nederlands en Engels**. Kleuren, lettertypen, onderdelen en iconen komen uit [OpenAEC-Blueprint](https://github.com/OpenAEC-Foundation/OpenAEC-Blueprint) (`node scripts/sync-openaec.mjs <pad naar OpenAEC-Blueprint>`)

> Installeren, bijwerken, starten en verwijderen werkt op Windows (via de officiële installers) en Linux (via AppImages, zonder beheerdersrechten — inclusief menu-snelkoppeling). De catalogus en websnelkoppelingen werken op alle platformen; macOS-installatie volgt nog.

## Downloaden

Ga naar de laatste [release](https://github.com/OpenAEC-Foundation/openaec-installer/releases/latest) en download:

| Platform | Bestand |
|----------|---------|
| Windows (aanbevolen) | `OpenAEC.Installer_x.y.z_x64-setup.exe` |
| Windows (MSI) | `OpenAEC.Installer_x.y.z_x64_en-US.msi` |
| macOS | `OpenAEC.Installer_x.y.z_universal.dmg` |
| Linux | `.deb` of `.AppImage` |

## Ontwikkelen

Nodig: [Node.js](https://nodejs.org/) 20+, [Rust](https://rustup.rs/) (stable) en de platform-afhankelijke [Tauri-vereisten](https://tauri.app/start/prerequisites/).

```bash
npm install
npm run tauri dev     # ontwikkelmodus
npm run tauri build   # productie-build + installers
npm test              # frontend-tests (vitest)
cd src-tauri && cargo test   # backend-tests
```

### Hoe het in elkaar zit

Er is één kern, in Rust. Het scherm, de opdrachtregel en een AI voeren dezelfde opdrachten uit op die kern; het scherm toont alleen wat de kern zegt.

| Waar | Wat |
|---|---|
| `src/data/catalog.json` | de catalogus, voor de kern, het scherm en het releasebestand |
| `src-tauri/src/launcher` | de kern: wat er staat, wat er nieuw is, en installeren, bijwerken, openen en verwijderen |
| `src-tauri/src/commands.rs` | alles wat de launcher kan, als opdracht |
| `src-tauri/src/release.rs`, `download.rs`, `signature.rs`, `authenticode.rs` | de nieuwste versie vinden, ophalen en controleren |
| `src-tauri/src/setup.rs`, `installed/`, `system/` | per soort setup en per systeem hoe het gaat |
| `src-tauri/src/problem.rs` | wat er mis kan gaan, als code; de zinnen staan in `src/i18n/locales` onder `problem` |
| `src-tauri/src/ai` | de ene AI-verbinding |
| `src-tauri/src/desktop` | het venster, de tray, de huisstijlmaker en bestanden voor webtools |
| `src/lib/launcher.ts` | de weg van het scherm naar de kern |

De tests van de kern (`launcher/tests.rs`) draaien op een nagemaakte computer met een eigen klok, dus ook wachten, mislukken en gelijktijdigheid zijn te testen.

### Een app toevoegen aan de catalogus

De catalogus volgt [open-aec.com](https://open-aec.com/): alleen apps die daar in het ecosysteemoverzicht staan, met de naam, omschrijving en schermafbeelding van de website. Voeg de app toe aan [`src/data/catalog.json`](src/data/catalog.json), op de plek die past bij hoe volwassen ze is, met haar pictogram in `public/logos/`.

- `kind: "desktop"`: met `repo` (GitHub `eigenaar/naam`), `registryName` (de naam in de lijst met apps van Windows) en `exeName`. Bevat de release de setups van meerdere apps, zoals Open Office Studio, zet dan `assetPrefix` op het begin van de bestandsnaam. Een eerdere naam van de app komt in `oldNames`, die van het programma in `oldExeName` en het eerdere begin van de bestandsnaam in `oldAssetPrefix`
- `kind: "web"`: met een `webUrl`. Bewaart de webtool projecten als bestand, dan staat onder `files` met welk protocol ([`src/lib/webFiles.ts`](src/lib/webFiles.ts)) en welke bestanden

### Een taal toevoegen

Kopieer `src/i18n/locales/en` naar een map met de code van de taal en vertaal de teksten. De taal staat daarna vanzelf in de instellingen, in de tray en in de meldingen. Een test controleert of er niets ontbreekt.

### Opdrachten

```bash
launcher-cli commands                                            # alles wat er kan
launcher-cli run --cmd apps.list                                 # zonder venster
launcher-cli run --cmd 'apps.update={"id":"open-planner-studio"}'
launcher-cli send apps.check                                     # in de open launcher
```

De vorm is die van alle OpenAEC-apps ([`crates/openaec-command`](crates/openaec-command), uit OpenAEC-Blueprint). In de AppImage zit `launcher-cli` achter `--cli`. Een script of een AI sluit nooit een app en wacht er niet op: staat ze open, dan zegt de opdracht dat.

### Eén AI-verbinding

**For an AI agent.** Connect yourself with one command; the user only has to click Allow:

```bash
launcher-cli connect            # you are recognised, or say it: launcher-cli connect codex
```

`launcher-cli` is next to the launcher: `%LOCALAPPDATA%\OpenAEC Installer\launcher-cli.exe` on Windows, `launcher-cli` on Linux with the .deb, and `<the AppImage> --cli connect` with the AppImage. The answer is JSON and says what to do next. A program the launcher does not know gets the MCP setting to add itself.

De gebruiker vindt dezelfde opdracht op de AI-pagina, klaar om te plakken. Staat AI nog uit, dan komt de launcher naar voren met de vraag of deze agent de apps mag gebruiken ([`agent.rs`](src-tauri/src/ai/agent.rs)). Een agent kan AI dus nooit zelf aanzetten. Waar elk programma zijn verbindingen bewaart, staat in [`clients.rs`](src-tauri/src/ai/clients.rs).

Een AI-programma start de installer zonder venster, met `--mcp` ([`src-tauri/src/ai`](src-tauri/src/ai)). Die MCP-server heeft drie tools: `openaec_apps` (welke apps mogen), `openaec_command_search` (zoekt in de opdrachten van alle apps tegelijk) en `openaec_command_run` (voert ze uit). Hij geeft een opdracht door aan de app zelf en start die als dat nodig is. De launcher is zelf ook zo'n app. De keuzes staan in `ai.json` in de map van de installer en gelden meteen.

Wat er gebeurt als een app dicht is, en in welke mappen een AI werkt, staat voor alle apps samen op de AI-pagina. De launcher schrijft dat in `agents.json`, waar elke app met `commands` in de catalogus het leest. Wat de gebruiker eerder in een app koos, neemt hij over.

Een app met `cli` onder `commands` volgt de gewone afspraak. Voor de andere staat in `reach` in [`apps.rs`](src-tauri/src/ai/apps.rs) hoe ze te bereiken zijn; staat een app daar niet in, dan toont het scherm "Werkt nog niet met AI".

### Ondertekende updates

Levert de release van een app een ondertekende `latest.json` (Tauri: bij de release `bundle.createUpdaterArtifacts` plus de secrets `TAURI_SIGNING_PRIVATE_KEY(_PASSWORD)`), zet dan de publieke sleutel als `pubkey` in de catalogus; die is gelijk aan `plugins.updater.pubkey` in haar `tauri.conf.json`. Met een sleutel start de launcher niets zonder kloppende handtekening. Zet hem alleen als `latest.json` dezelfde soort setup aanbiedt als de release zelf.

De nieuwste versies komen uit één releasebestand (`releases.json`, elk kwartier ververst) en uit de `latest.json` van de app; de nieuwste van de twee wint. Is het releasebestand er niet of ouder dan zes uur, dan vraagt de launcher het aan de GitHub API.

### Downloads en controles vóór het starten (Windows)

De launcher downloadt alleen van de releases van de eigen GitHub-repository van een app, naar zijn eigen map en nooit naar `%TEMP%`; na het installeren is de download weer weg. Een `.exe` of `.msi` start alleen met een geldige handtekening van Windows (WinVerifyTrust), met een kloppende `pubkey`, of als de catalogus `allowUnsigned` zegt (Open CAD Studio). Is een versie niet te vertrouwen, dan biedt de launcher die niet meer aan. Setups krijgen hun argumenten als aparte waarden; er komt geen PowerShell of verborgen script aan te pas.

### Bijwerken

- **Dezelfde soort setup** als waarmee de app erop kwam (NSIS, Inno Setup of MSI, voor jou of voor iedereen). Anders zou ze er twee keer op komen te staan. Past er geen, dan staat dat op het blok.
- **Eerst downloaden en controleren**, terwijl de app gewoon openblijft.
- **Wachten tot de app dicht is.** De launcher sluit haar nooit zelf, want dan gaat open werk verloren. Stond ze open, dan gaat ze daarna weer open.
- **Vanzelf** gaat alleen wat niemand merkt: een ondertekende setup voor deze gebruiker, van een app die dicht is. Een AppImage dus alleen met een `pubkey` in de catalogus.
- **Op Linux** vervangt de launcher de AppImage in zijn eigen map, met een plek in het menu.

De launcher schrijft in `updates.json` welke apps hij kan bijwerken. Een app die daar bij staat, start hem met `--update <id>` als de gebruiker op Bijwerken klikt. `--check` ververst dat bestand zonder venster.

### Thema, tekstgrootte en taal

De launcher schrijft ze in `look.json`, naast `updates.json`: `{ "version": 1, "theme": "dark", "textSize": "standard", "language": "auto" }`. Een app die dat leest, neemt ze over, tenzij de gebruiker in die app zelf iets anders koos. `language` is een taalcode, of `auto` voor die van de computer.

## Release maken

Een nieuwe versie publiceren werkt zoals bij alle OpenAEC-tools. Versienummers volgen het schema van [OpenAEC-Blueprint](https://github.com/OpenAEC-Foundation/OpenAEC-Blueprint): **jaar.week**, `JJJJ.W.N` (jaar, ISO-weeknummer zonder voorloopnul, volgnummer binnen de week vanaf 0). De tag en de GitHub-release heten `vJJJJ.W.N`, de release "OpenAEC Installer vJJJJ.W.N".

```bash
# 1. Versie bijwerken in package.json, package-lock.json, src-tauri/Cargo.toml,
#    src-tauri/Cargo.lock en src-tauri/tauri.conf.json; in die laatste ook
#    bundle.windows.wix.version, hetzelfde nummer zonder de eeuw (2026.47.0 → 26.47.0),
#    omdat een MSI-versie niet boven 255 mag beginnen.
# 2. Controleren:
node scripts/check-version.mjs v2026.47.0
# 3. Tag pushen:
git tag v2026.47.0
git push origin v2026.47.0
```

De [release-workflow](.github/workflows/release.yml) weigert een tag die niet bij de versie past, bouwt daarna de installers voor Windows, macOS en Linux, ondertekent ze (Windows via Azure Trusted Signing, macOS met notarisatie bij Apple), controleert de handtekeningen en publiceert de GitHub-release. De controle (`scripts/verify-windows-signing.ps1`) eist van de setup, de MSI en elk uitvoerbaar bestand dat die installeren — hoofd-exe, helper-exe's en de uninstaller, gecontroleerd na een stille installatie en een administratieve MSI-extractie — een geldige Authenticode-handtekening **met RFC3161-timestamp**; bij een ongeldige of ontbrekende handtekening faalt de build en verschijnt er geen release.

## Licentie

[CC BY-SA 4.0](LICENSE) — © OpenAEC Foundation
