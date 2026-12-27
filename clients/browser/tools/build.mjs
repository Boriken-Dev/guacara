// Writes `build/chrome` (Chrome, Edge, Chromium) and `build/firefox`: the same files, with the manifest each one takes.
// Chrome also loads this folder as it is. `node tools/build.mjs [chrome|firefox]`.
import { cpSync, mkdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The manifest for `browser`. */
export function manifestFor(browser) {
  const manifest = JSON.parse(readFileSync(join(root, "manifest.json"), "utf8"));
  if (browser === "chrome") return manifest;
  const { key: _, minimum_chrome_version: __, ...rest } = manifest;
  return {
    ...rest,
    // Firefox runs a background page of scripts in place of a service worker.
    background: { scripts: [manifest.background.service_worker], type: "module" },
    browser_specific_settings: {
      gecko: {
        id: "guacara@boriken.dev",
        strict_min_version: "128.0",
        data_collection_permissions: { required: ["none"] },
      },
    },
  };
}

/** Writes the browser's files to `to` and gives that path. */
export function build(browser, to = join(root, "build", browser)) {
  rmSync(to, { recursive: true, force: true });
  mkdirSync(to, { recursive: true });
  for (const folder of ["src", "ui", "icons"]) cpSync(join(root, folder), join(to, folder), { recursive: true });
  writeFileSync(join(to, "manifest.json"), `${JSON.stringify(manifestFor(browser), null, 2)}\n`);
  return to;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const named = process.argv.slice(2);
  for (const browser of named.length ? named : ["chrome", "firefox"]) {
    if (!["chrome", "firefox"].includes(browser)) throw new Error(`no such browser: ${browser}`);
    process.stdout.write(`${build(browser)}\n`);
  }
}
