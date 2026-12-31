// The link's own state over a stand-in for the browser's native messaging.
import assert from "node:assert/strict";
import { test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

import { HOST, Link } from "../src/link.js";

const PAIRED = { key: "MARKER-KEY", app: "app-id", name: "a test" };

/** A browser whose native host answers with `host(message, say)`. */
function runtime(host, { refuses } = {}) {
  const fake = { opened: 0, open: 0, sent: [], lastError: null };
  fake.connectNative = (name) => {
    assert.equal(name, HOST);
    fake.opened++;
    fake.open++;
    const heard = { message: [], disconnect: [] };
    const event = (kind) => ({ addListener: (listener) => heard[kind].push(listener) });
    let up = true;
    const end = (error) => {
      if (!up) return;
      up = false;
      fake.open--;
      fake.lastError = error ? { message: error } : null;
      for (const listener of heard.disconnect) listener();
      fake.lastError = null;
    };
    fake.end = end;
    if (refuses) queueMicrotask(() => end(refuses));
    return {
      onMessage: event("message"),
      onDisconnect: event("disconnect"),
      postMessage(message) {
        if (!up) throw new Error("the port is closed");
        fake.sent.push(message);
        const say = (more) => up && heard.message.forEach((listener) => listener({ id: message.id, ...more }));
        queueMicrotask(() => host?.(message, say));
      },
      disconnect() {
        if (up) fake.open--;
        up = false;
      },
    };
  };
  return fake;
}

const done = { outcome: "done" };
const agrees = (message, say) => say({ answer: message.ask ? { ...done, op: message.ask.op } : done });
const paired = async () => PAIRED;

test("the link opens once, as the paired key and to the paired app", async () => {
  const fake = runtime(agrees);
  const link = new Link(fake, paired);
  const answers = await Promise.all([link.ask({ op: "status" }), link.ask({ op: "show" })]);
  assert.deepEqual(
    answers.map((each) => each.op),
    ["status", "show"],
  );
  assert.equal(fake.opened, 1);
  assert.deepEqual(fake.sent[0], { id: 1, open: { key: "MARKER-KEY", app: "app-id" } });
  assert.equal(new Set(fake.sent.map((each) => each.id)).size, 3);
  link.close();
  assert.equal(fake.open, 0);
});

test("answers find their own question, in any order", async () => {
  const held = [];
  const fake = runtime((message, say) => (message.ask ? held.push([message, say]) : agrees(message, say)));
  const link = new Link(fake, paired);
  const first = link.ask({ op: "one" });
  const second = link.ask({ op: "two" });
  while (held.length < 2) await sleep(1);
  for (const [message, say] of held.reverse()) say({ answer: { ...done, op: message.ask.op } });
  assert.equal((await first).op, "one");
  assert.equal((await second).op, "two");
  link.close();
});

test("a browser that is not paired starts nothing", async () => {
  const fake = runtime(agrees);
  const link = new Link(fake, async () => null);
  assert.equal((await link.ask({ op: "status" })).outcome, "unpaired");
  assert.equal(fake.opened, 0);
});

test("a browser without the native host, and one whose app is not there", async () => {
  for (const [refuses, outcome] of [
    ["Specified native messaging host not found.", "no_host"],
    ["Access to the specified native messaging host is forbidden.", "no_host"],
    ["No such native application dev.boriken.guacara", "no_host"],
    ["Native host has exited.", "not_running"],
  ]) {
    const link = new Link(runtime(null, { refuses }), paired);
    assert.equal((await link.ask({ op: "status" })).outcome, outcome, refuses);
  }
  const fake = runtime((_, say) => say({ answer: { outcome: "not_running", why: "off" } }));
  const link = new Link(fake, paired);
  assert.equal((await link.ask({ op: "status" })).outcome, "not_running");
  assert.equal(fake.open, 0, "no native host is left behind");
  assert.equal((await link.ask({ op: "status" })).outcome, "not_running");
  assert.equal(fake.opened, 2, "and the next question tries again");
});

test("an app that was closed and opened again is found again", async () => {
  let up = true;
  const fake = runtime((message, say) => {
    if (message.open) up = true;
    say({ answer: up ? done : { outcome: "not_running" } });
  });
  const link = new Link(fake, paired);
  await link.ask({ op: "status" });
  up = false;
  assert.equal((await link.ask({ op: "status" })).outcome, "done");
  assert.equal(fake.opened, 2);
  link.close();
});

test("a native host that ends answers what was waiting", async () => {
  const fake = runtime((message, say) => message.open && agrees(message, say));
  const link = new Link(fake, paired);
  const waiting = link.ask({ op: "fill" });
  while (fake.sent.length < 2) await sleep(1);
  fake.end("Native host has exited.");
  assert.equal((await waiting).outcome, "not_running");
});

test("a relay too old to read a save ends it as not done, and the link goes on", async () => {
  const fake = runtime((message, say) => {
    if (message.ask?.op !== "save") return agrees(message, say);
    say({ id: 0, answer: { outcome: "failed", why: "not a message the relay knows" } });
  });
  const link = new Link(fake, paired);
  const answer = await link.ask({ op: "save", url: "https://example.com", password: "MARKER" });
  assert.equal(answer.outcome, "failed");
  assert.ok(!JSON.stringify(answer).includes("MARKER"));
  assert.equal((await link.ask({ op: "status" })).outcome, "done");
  assert.equal(fake.opened, 1);
  link.close();
});

test("a link nobody uses is let go of", async () => {
  const fake = runtime(agrees);
  const link = new Link(fake, paired, { idle: 20 });
  await link.ask({ op: "status" });
  assert.equal(fake.open, 1);
  await sleep(60);
  assert.equal(fake.open, 0);
  assert.equal((await link.ask({ op: "status" })).outcome, "done");
  link.close();
});

test("pairing shows the code before the answer", async () => {
  const fake = runtime((message, say) => {
    assert.deepEqual(message.pair, { key: "new", name: "a test", app: "app-id" });
    say({ code: "123 456" });
    say({ answer: { ...done, app: "app-id" } });
  });
  const codes = [];
  const asked = { key: "new", name: "a test", app: "app-id" };
  const answer = await new Link(fake, paired).pair(asked, (code) => codes.push(code));
  assert.deepEqual([codes, answer.app, fake.open], [["123 456"], "app-id", 0]);
});

test("the apps that run are asked for with no pairing", async () => {
  const found = [{ app: "app-id", name: "Guácara" }];
  const fake = runtime((message, say) => say({ answer: done, found: message.find && found }));
  const link = new Link(fake, async () => null);
  assert.deepEqual((await link.find()).found, found);
  assert.deepEqual(fake.sent, [{ id: 1, find: {} }]);
  link.close();
});
