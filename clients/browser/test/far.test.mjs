// The link to another machine, with no browser: the modules as built, against the `guacara` command.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { join as path } from "node:path";
import { after, before, test } from "node:test";

import { around, start } from "../src/engine.js";
import { PASSWORD, built, machine } from "./machine.mjs";
import { loader, root } from "./stand-in.mjs";

const skip = !built
  ? "GUACARA_BUILT is not set"
  : existsSync(path(root, "engine/link/noise.mjs")) ? false : "the engine is not built: node tools/build.mjs engine";
let far;
let noise;
let there;

before(async () => {
  if (skip) return;
  far = await import("../src/far.js");
  noise = await import("../engine/link/noise.mjs");
  there = machine();
});
after(() => there?.end());

test("a browser pairs by a PIN, and is then let in by its key alone", { skip }, async () => {
  const mine = noise.generateIdentity();
  const shown = await there.pair("browser");
  const wrong = shown.pin === "000000" ? "111111" : "000000";
  await assert.rejects(far.join(shown.address, wrong, mine), { fault: "refused", message: /not the PIN/ });
  await there.stop();

  const { address, pin, ended } = await there.pair("browser");
  const peer = await far.join(address, pin, mine);
  assert.match(peer, /^sha256:[0-9a-f]{64}$/);
  assert.equal(await ended, 0);

  const serving = await there.serve();
  const asked = { address: serving, peer, certificate: null, protocol: "guacara-secrets/1", timeout_ms: 10_000 };
  const nothing = new Uint8Array([1]);
  // No question the machine knows: it is let in, and told no.
  const carry = far.carrying(mine);
  for (const _ of [1, 2]) await assert.rejects(carry(asked, nothing), { fault: "refused" });

  const stranger = far.carrying(noise.generateIdentity());
  await assert.rejects(stranger(asked, nothing), far.Far);
  const another = { ...asked, peer: (await noise.generateIdentity()).peerId };
  await assert.rejects(far.carrying(mine)(another, nothing), { fault: "refused", message: /not the machine/ });
  await assert.rejects(carry({ ...asked, address: "nowhere" }, nothing), { fault: "wrong" });
  await there.stop();
  await assert.rejects(carry(asked, nothing), { fault: "unreachable" });
});

test("its logins are listed and filled through the engine, as those of any vault", { skip: skip || !WebAssembly.Suspending }, async () => {
  const mine = noise.generateIdentity();
  const { address, pin, ended } = await there.pair("engine");
  const peer = await far.join(address, pin, mine);
  await ended;
  there.asksNobody();
  const serving = await there.serve();

  const page = { ...around(async () => true, { far: far.carrying(mine) }), person: async () => -1 };
  const wasm = readFileSync(path(root, "engine/guacara_web_bg.wasm"));
  const ask = await start(await import(`file://${loader.replaceAll("\\", "/")}`), wasm, page);
  const { providers } = await ask({ op: "providers" });
  const uses = ({ settings }) => Object.values(settings.properties).map((field) => field["x-guacara-use"]);
  const provider = providers.find((each) => uses(each).includes("machine_id")).id;
  const settings = { address: serving, peer };
  const opened = await ask({ op: "open", name: "desk", provider, settings, installation: null });
  assert.equal(opened.error ?? null, null);

  const url = "http://mail.example.test/";
  const { answer } = await ask({ op: "ask", request: { op: "logins", url } });
  assert.equal(answer.outcome, "done", answer.why);
  assert.deepEqual(answer.logins.map(({ title }) => title), ["Mail"]);
  const request = { op: "fill", url, item: answer.logins[0].item, want: ["password"] };
  const filled = await ask({ op: "ask", request });
  assert.equal(filled.answer.filled?.password, PASSWORD, filled.answer.why);
});
