// Another machine for the tests: the `guacara` command, on 127.0.0.1, with one vault of its own. `GUACARA_BUILT` names the
// folder the command was built in, with its feature `memory`.
import { spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";

import { until } from "./browser.mjs";

export const built = process.env.GUACARA_BUILT && resolve(process.env.GUACARA_BUILT);
export const PASSWORD = "far-pass-5e0d";

const CONFIG = `
[instances.desk]
provider = "guacara_secrets_memory"
[[instances.desk.settings.items]]
id = "mail"
title = "Mail"
hosts = ["http://HOST"]
fields = [{ name = "username", value = "ana", public = true }, { name = "password", value = "${PASSWORD}", kind = "password" }]
`;

/** What the command lists of the vault file `bytes`, which `password` opens. */
export function openedHere(bytes, password) {
  const folder = mkdtempSync(join(tmpdir(), "guacara-copy-"));
  try {
    const file = join(folder, "copy.vault");
    const config = join(folder, "guacara.cfg");
    writeFileSync(file, bytes);
    writeFileSync(config, `
[instances.keys]
provider = "guacara_secrets_memory"
[[instances.keys.settings.items]]
id = "copy"
title = "copy"
fields = [{ name = "password", value = ${JSON.stringify(password)}, kind = "password" }]
[instances.copy]
provider = "file"
unlock_with = "secret:keys/copy#password"
settings = { path = ${JSON.stringify(file)} }
`, { mode: 0o600 });
    const env = { ...process.env, GUACARA_NO_REAL_STORE: "1" };
    const args = ["--config", config, "list", "copy"];
    const { stdout, stderr } = spawnSync(join(built, "guacara"), args, { env, encoding: "utf8" });
    return `${stdout}${stderr}`;
  } finally {
    rmSync(folder, { recursive: true, force: true });
  }
}

/**
 * The machine: `pair()` shows a PIN and gives it with its address, and `serve()` its address. `origins`
 * are the browsers it lets in, and `host` is what its login is saved for.
 */
export function machine(origins, host = "mail.example.test") {
  const folder = mkdtempSync(join(tmpdir(), "guacara-machine-"));
  const config = join(folder, "guacara.cfg");
  const allowed = origins ? `browser_origins = ${JSON.stringify(origins)}\n` : "";
  const identity = JSON.stringify(join(folder, "identity.pem"));
  writeFileSync(config, `[serve]\nidentity = ${identity}\n${allowed}${CONFIG.replace("HOST", host)}`, { mode: 0o600 });
  let running;
  const start = async (args, pattern) => {
    const env = { ...process.env, GUACARA_NO_REAL_STORE: "1" };
    const child = spawn(join(built, "guacara"), ["--config", config, ...args], { env, stdio: ["ignore", "pipe", "pipe"] });
    let said = "";
    for (const out of [child.stdout, child.stderr]) out.setEncoding("utf8").on("data", (text) => (said += text));
    const ended = new Promise((done) => child.once("close", done));
    running = { ended, stop: async () => (child.kill(), await ended) };
    try {
      return { ended, found: await until(() => {
        if (child.exitCode !== null) throw new Error(`guacara ended: ${said}`);
        return said.match(pattern);
      }, `${pattern} from guacara`) };
    } catch (error) {
      throw new Error(`${error.message}: ${said}`);
    }
  };
  return {
    async pair(name) {
      const args = ["peers", "pair", name, "--listen", "ws://127.0.0.1:0", "--access", "modify"];
      const { found, ended } = await start(args, /listening (\S+)\s+pin (\d+)/);
      return { address: found[1], pin: found[2], ended };
    },
    /** Has it ask nobody before it gives a value to those paired with it. */
    asksNobody: () => writeFileSync(config, readFileSync(config, "utf8").replace(/^(\[peers\..*\])$/gm, "$1\nconfirm = false")),
    serve: async () => (await start(["serve", "--listen", "ws://127.0.0.1:0"], /listening (\S+)/)).found[1],
    stop: () => running?.stop(),
    async end() {
      await running?.stop();
      rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    },
  };
}
