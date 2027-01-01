// A vault of the extension's own, with no browser: the engine as it is built, against the stand-in server of the
// provider's own tests.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";

import { around, start } from "../src/engine.js";
import { loader, root, standIn, unbuilt } from "./stand-in.mjs";

const skip = WebAssembly.Suspending ? unbuilt : "this Node cannot let WebAssembly wait: 26 or later can";

let server;
let ask;
let allowed = true;
const asked = [];
let choice = 0;

before(async () => {
  if (skip) return;
  server = await standIn();
  const page = {
    ...around(async () => allowed),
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
  const { id: provider } = providers.find(({ settings }) => settings.properties.email);
  const open = { op: "open", name: "mine", provider, settings: settings(), installation: null, id: null };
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

test("the code of a second step is asked for once, and again when what was kept is gone", { skip }, async () => {
  const server = await standIn("two-step");
  const kept = new Map();
  const files = {
    read: async (name) => kept.get(name),
    write: async (name, bytes) => void kept.set(name, bytes),
    remove: async (name) => void kept.delete(name),
  };
  let started = 0;
  /** The vault in an engine just started, and how unlocking it with the master password alone ends. */
  const unlocked = async (id) => {
    const glue = await import(`file://${loader.replaceAll("\\", "/")}?again=${(started += 1)}`);
    const ask = await start(glue, readFileSync(join(root, "engine/guacara_web_bg.wasm")), around(async () => true, { files }));
    const { providers } = await ask({ op: "providers" });
    const { id: provider } = providers.find(({ settings }) => settings.properties.email);
    const settings = { server: server.server, email: server.email, allow_http: true };
    await ask({ op: "open", id, name: "mine", provider, settings, installation: null });
    return { ask, ...(await ask({ op: "unlock", secret: server.master })).unlocked };
  };
  try {
    const first = await unlocked("v1");
    assert.equal(first.outcome, "needs_input");
    const [field] = Object.keys(first.form.properties);
    const { unlocked: done } = await first.ask({ op: "unlock", token: first.token, input: { [field]: server.code } });
    assert.equal(done.outcome, "done");
    assert.ok(kept.size > 0);
    for (const name of kept.keys()) assert.match(name, /^v1\/[^/]+$/);
    assert.ok(![...kept.values()].some((bytes) => Buffer.from(bytes).includes(server.master)), "no password is kept");

    assert.equal((await unlocked("v1")).outcome, "done");
    assert.equal((await unlocked("v2")).outcome, "needs_input", "another vault has its own");
    kept.clear();
    assert.equal((await unlocked("v1")).outcome, "needs_input");
  } finally {
    server.stop();
  }
});
