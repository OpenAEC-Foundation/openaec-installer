#!/usr/bin/env node
// Vlak voor het inpakken (beforeBundleCommand). Voor macOS maakt Tauri van het hoofdprogramma
// één bestand voor Intel en Apple-chips samen, maar niet van de andere programma's.
import { execFileSync } from "node:child_process";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const UNIVERSAL = "universal-apple-darwin";

if (process.env.TAURI_ENV_TARGET_TRIPLE === UNIVERSAL) {
  const target = resolve(dirname(fileURLToPath(import.meta.url)), "../src-tauri/target");
  const at = (triple) => join(target, triple, "release/launcher-cli");
  execFileSync("lipo", ["-create", "-output", at(UNIVERSAL), at("aarch64-apple-darwin"), at("x86_64-apple-darwin")], { stdio: "inherit" });
}
