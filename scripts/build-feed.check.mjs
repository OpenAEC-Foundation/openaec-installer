// node --test scripts/build-feed.check.mjs — draait ook in de CI (niet in vitest),
// als scripts/build-feed.test.mjs zou vitest hem oppakken zonder node:test-suite.
// Tests voor scripts/build-feed.mjs: de feed moet de werkelijk nieuwste
// gepubliceerde release per repo bevatten, ook als de "latest"-markering van
// GitHub daarachteraan loopt (zie pickLatest).
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { catalogRepos, pickLatest, slim } from "./build-feed.mjs";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");

test("pickLatest pakt de newest gepubliceerde release, prereleases en drafts niet mee", () => {
  const releases = [
    { tag_name: "v2026.48.0", draft: false, prerelease: false, published_at: "2026-11-23T08:41:23Z" },
    { tag_name: "v2026.49.0-rc", draft: false, prerelease: true, published_at: "2026-11-28T09:00:00Z" },
    { tag_name: "v2026.49.0", draft: true, prerelease: false, published_at: "2026-11-29T09:00:00Z" },
    { tag_name: "v2026.47.0", draft: false, prerelease: false, published_at: "2026-11-17T04:29:30Z" },
  ];
  assert.equal(pickLatest(releases).tag_name, "v2026.48.0");
});

test("pickLatest sorteert op publicatiedatum, niet op API-volgorde", () => {
  const releases = [
    { tag_name: "v-old", draft: false, prerelease: false, published_at: "2026-10-31T11:41:03Z", created_at: "2026-11-20T00:00:00Z" },
    { tag_name: "v-new", draft: false, prerelease: false, published_at: "2026-11-17T04:29:30Z", created_at: "2026-11-01T00:00:00Z" },
  ];
  assert.equal(pickLatest(releases).tag_name, "v-new");
});

test("pickLatest geeft null bij geen releases", () => {
  assert.equal(pickLatest([]), null);
  assert.equal(pickLatest(undefined), null);
  assert.equal(pickLatest([{ tag_name: "v1", draft: true, prerelease: false }]), null);
});

test("slim behoudt alleen wat de installer leest", () => {
  const s = slim({
    tag_name: "v1",
    html_url: "https://github.com/a/b/releases/tag/v1",
    published_at: "2026-01-01T00:00:00Z",
    body: "te veel",
    assets: [{ name: "a.exe", browser_download_url: "https://x/a.exe", size: 5, uploader: { login: "bot" } }],
  });
  assert.deepEqual(s, {
    tag_name: "v1",
    html_url: "https://github.com/a/b/releases/tag/v1",
    published_at: "2026-01-01T00:00:00Z",
    assets: [{ name: "a.exe", browser_download_url: "https://x/a.exe", size: 5 }],
  });
});

test("catalogRepos leest alle repo's en SELF_REPO uit de catalogus", () => {
  const source = readFileSync(join(ROOT, "src/data/catalog.ts"), "utf8");
  const repos = catalogRepos(source);
  assert.ok(repos.includes("OpenAEC-Foundation/open-planner-studio"));
  assert.ok(repos.includes("OpenAEC-Foundation/openaec-installer"), "SELF_REPO zit erbij");
  assert.ok(repos.every((r) => /^[\w.-]+\/[\w.-]+$/.test(r)));
  // gesorteerd en uniek
  assert.deepEqual(repos, [...new Set(repos)].sort((a, b) => a.localeCompare(b)));
});
