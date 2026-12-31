// A vault of the extension's own, with no browser: the engine as it is built, against the stand-in server of the
// provider's own tests.
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { network, start } from "../src/engine.js";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const loader = join(root, "engine/guacara_web.js");
const skip = !WebAssembly.Suspending
  ? "this Node cannot let WebAssembly wait: 26 or later can"
  : existsSync(loader) ? false : "the engine is not built: node tools/build.mjs engine";

/** The stand-in server, over HTTP on this computer. */
async function standIn() {
  const args = ["build", "--locked", "-p", "guacara-secrets-bitwarden", "--example", "stand_in"];
  const built = spawnSync("cargo", [...args, "--message-format", "json"], { cwd: join(root, "../.."), encoding: "utf8" });
  const { executable } = built.stdout.split("\n").filter((line) => line.includes('"executable":"')).map(JSON.parse).at(-1);
  const child = spawn(executable, { stdio: ["pipe", "pipe", "inherit"] });
  const said = await new Promise((resolve) => child.stdout.once("data", resolve));
  return { ...JSON.parse(said), stop: () => child.stdin.end() };
}

let server;
let ask;
let allowed = true;
const asked = [];
let choice = 0;

before(async () => {
  if (skip) return;
  server = await standIn();
  const page = {
    ...network(async () => allowed),
    person: async (subject) => (asked.push(subject), choice),
  };
  ask = await start(await import(`file://${loader.replaceAll("\\", "/")}`), readFileSync(join(root, "engine/guacara_web_bg.wasm")), page);
});
after(() => server?.stop());

const settings = () => ({ server: server.server, email: server.email, allow_http: true });

test("the providers say what they are set up with", { skip }, async () => {
  const { providers } = await ask({ op: "providers" });
  assert.ok(providers.length > 0);
  for (const { id, name, settings } of providers) assert.ok(id && name && settings.properties);
});

test("a vault is opened, unlocked, listed and read, and forgets all when it is locked", { skip }, async () => {
  const { providers } = await ask({ op: "providers" });
  const open = { op: "open", name: "mine", provider: providers[0].id, settings: settings(), installation: null };
  const opened = await ask(open);
  assert.equal(opened.error ?? null, null);
  assert.equal(opened.lock.state, "locked");

  const site = "https://forge.example";
  assert.equal((await ask({ op: "ask", request: { op: "logins", url: site } })).answer.outcome, "locked");

  allowed = false;
  const kept = await ask({ op: "unlock", secret: server.master });
  assert.notEqual(kept.unlocked?.outcome, "done");
  allowed = true;

  const wrong = await ask({ op: "unlock", secret: "not it" });
  assert.equal(wrong.unlocked.outcome, "refused");
  const right = await ask({ op: "unlock", secret: server.master });
  assert.equal(right.unlocked.outcome, "done");

  const { answer } = await ask({ op: "ask", request: { op: "logins", url: site } });
  assert.equal(answer.outcome, "done");
  assert.ok(answer.logins.length > 0, "a login of the site is listed");
  const [login] = answer.logins;
  const filled = await ask({ op: "ask", request: { op: "fill", url: site, item: login.item, want: ["password"] } });
  assert.equal(filled.answer.filled.password, server.password);
  assert.equal(asked.length, 0, "nobody is asked for a login of this very site");

  // Another site of the same domain: only after a yes.
  const other = { op: "ask", request: { op: "fill", url: "https://www.forge.example", item: login.item, want: ["password"] } };
  choice = -1;
  assert.equal((await ask(other)).answer.outcome, "refused");
  assert.equal(asked.at(-1).ask, "fill");
  choice = 0;
  assert.equal((await ask(other)).answer.filled.password, server.password);

  assert.equal((await ask({ op: "lock" })).lock.state, "locked");
  assert.equal((await ask({ op: "ask", request: { op: "logins", url: site } })).answer.outcome, "locked");
});
