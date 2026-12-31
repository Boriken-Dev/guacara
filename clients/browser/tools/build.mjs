// Writes `build/chrome` (Chrome, Edge, Chromium) and `build/firefox`: the same files, with the manifest each one takes.
// `node tools/build.mjs [chrome|firefox]`. `node tools/build.mjs engine` makes `engine` alone, and then Chrome also loads
// this folder as it is. It needs Rust with the target wasm32-unknown-unknown and the `wasm-bindgen` command.
import { spawnSync } from "node:child_process";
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
    // Its background is a page, which holds the open vaults itself.
    permissions: rest.permissions.filter((each) => each !== "offscreen"),
    // Firefox runs a background page of scripts in place of a service worker.
    background: { scripts: [manifest.background.service_worker], type: "module" },
    browser_specific_settings: {
      gecko: {
        id: "guacara@boriken.dev",
        strict_min_version: "153.0",
        data_collection_permissions: { required: ["none"] },
      },
    },
  };
}

const crate = "guacara_web";

function run(program, args, env = process.env) {
  const { status, error } = spawnSync(program, args, { cwd: join(root, "../.."), env, stdio: ["ignore", "inherit", "inherit"] });
  if (status !== 0) throw new Error(`${program} ${args[0]}: ${error?.message ?? `status ${status}`}`);
}

/** The JavaScript half of the link between machines, of the very revisions the Rust half is built with, into `engine/link`. */
function link() {
  const said = spawnSync("cargo", ["metadata", "--format-version", "1", "--locked"], {
    cwd: join(root, "../.."),
    encoding: "utf8",
    maxBuffer: 1 << 28,
  });
  if (said.status !== 0) throw new Error(said.stderr);
  const { packages } = JSON.parse(said.stdout);
  const from = (name, path) => join(dirname(packages.find((each) => each.name === name).manifest_path), path);
  mkdirSync(join(root, "engine/link"), { recursive: true });
  for (const part of ["ask", "mux", "deflate"]) {
    cpSync(from("cabuya", `bindings/js/src/${part}.mjs`), join(root, `engine/link/${part}.mjs`));
  }
  cpSync(from("coqui-peer-noise", "bindings/js/coqui-peer-noise/src/index.mjs"), join(root, "engine/link/noise.mjs"));
}

/** Builds the vaults' engine, `crates/guacara-web`, into `engine`. */
export function engine() {
  const target = process.env.CARGO_TARGET_DIR ?? join(root, "../../target");
  // Small rather than fast: only the password's derivation is long, and a browser compiles all of it.
  const env = { ...process.env, CARGO_PROFILE_RELEASE_OPT_LEVEL: "s", CARGO_PROFILE_RELEASE_LTO: "true",
    CARGO_PROFILE_RELEASE_CODEGEN_UNITS: "1", CARGO_PROFILE_RELEASE_PANIC: "abort" };
  run("cargo", ["build", "--release", "--locked", "--target", "wasm32-unknown-unknown", "-p", "guacara-web"], env);
  link();
  run("wasm-bindgen", ["--target", "web", "--no-typescript", "--out-dir", join(root, "engine"),
    join(target, "wasm32-unknown-unknown/release", `${crate}.wasm`)]);
}

/** Writes the browser's files to `to` and gives that path. */
export function build(browser, to = join(root, "build", browser)) {
  rmSync(to, { recursive: true, force: true });
  mkdirSync(to, { recursive: true });
  for (const folder of ["src", "ui", "icons", "engine"]) cpSync(join(root, folder), join(to, folder), { recursive: true });
  writeFileSync(join(to, "manifest.json"), `${JSON.stringify(manifestFor(browser), null, 2)}\n`);
  return to;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const named = process.argv.slice(2);
  engine();
  for (const browser of named.length ? named.filter((name) => name !== "engine") : ["chrome", "firefox"]) {
    if (!["chrome", "firefox"].includes(browser)) throw new Error(`no such browser: ${browser}`);
    process.stdout.write(`${build(browser)}\n`);
  }
}
