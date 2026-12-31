// Vaults of the browser's own and the app beside each other, with workers and a link that are stand-ins.
import assert from "node:assert/strict";
import { test } from "node:test";

import { Keeper } from "../src/keeper.js";
import { APP, Sources } from "../src/sources.js";

/** A worker whose vault opens with "right", has one login, and asks the page before it unlocks. */
function workers() {
  const made = [];
  const start = () => {
    const worker = { ended: false, asked: [], terminate: () => (worker.ended = true) };
    let open = false;
    const given = new Map();
    const say = (data) => queueMicrotask(() => worker.ended || worker.onmessage({ data }));
    const outside = (message) => new Promise((resolve) => (given.set(7, resolve), say({ ...message, wants: 7 })));
    worker.postMessage = async ({ id, question, given: which, answer }) => {
      if (which) return given.get(which)(answer);
      worker.asked.push(question.op);
      const reply = {
        providers: () => ({ providers: [{ id: "one" }] }),
        open: () => (question.settings.bad ? { error: "a setting is wrong" } : { lock: { state: "locked" } }),
        state: () => ({ lock: { state: open ? "unlocked" : "locked" } }),
        async unlock() {
          if (!(await outside({ origin: "https://vault.example.test" }))) return { error: "not allowed" };
          open = question.secret === "right";
          return { unlocked: { outcome: open ? "done" : "refused" } };
        },
        ask: () => ({ answer: open
          ? { outcome: "done", logins: [{ title: question.request.op, item: "x" }] }
          : { outcome: "locked" } }),
        hang: () => null,
      }[question.op]();
      const said = await reply;
      if (said) say({ id, answer: said });
    };
    made.push(worker);
    return worker;
  };
  return { made, start };
}

const vault = (id, settings = {}) => ({ id, name: `the ${id}`, provider: "one", settings, installation: "i" });

function keeper(options = {}) {
  const { made, start } = workers();
  const allowed = options.allowed ?? (async () => true);
  return { made, keeper: new Keeper({ start, outside: { allowed, person: async () => 0 }, idle: async () => options.idle ?? 0 }) };
}

test("a vault is set up once, and is locked by ending its worker", async () => {
  const { made, keeper: kept } = keeper();
  const mine = vault("mine");
  assert.equal((await kept.ask(mine, { op: "unlock", secret: "wrong" })).unlocked.outcome, "refused");
  assert.equal((await kept.ask(mine, { op: "unlock", secret: "right" })).unlocked.outcome, "done");
  assert.equal((await kept.ask(mine, { op: "ask", request: { op: "logins" } })).answer.outcome, "done");
  assert.deepEqual(made[0].asked, ["open", "unlock", "unlock", "ask"]);

  assert.equal((await kept.ask(mine, { op: "lock" })).lock.state, "locked");
  assert.ok(made[0].ended);
  assert.equal((await kept.ask(mine, { op: "ask", request: {} })).answer.outcome, "locked");
  assert.equal(made.length, 1, "a locked vault needs no worker to say so");
});

test("each vault has a worker of its own", async () => {
  const { made, keeper: kept } = keeper();
  await kept.ask(vault("one"), { op: "unlock", secret: "right" });
  await kept.ask(vault("two"), { op: "state" });
  kept.lock("one");
  assert.deepEqual(made.map(({ ended }) => ended), [true, false]);
});

test("settings that cannot be used leave no worker, and what waits is answered when one is locked", async () => {
  const { made, keeper: kept } = keeper();
  assert.equal((await kept.ask(vault("bad", { bad: true }), { op: "state" })).error, "a setting is wrong");
  assert.ok(made[0].ended);
  const waits = kept.ask(vault("mine"), { op: "hang" });
  await new Promise((resolve) => setTimeout(resolve, 20));
  kept.lock("mine");
  assert.equal((await waits).error, "the vault was locked");
});

test("a server the browser may not reach is said to the worker", async () => {
  const asked = [];
  const { keeper: kept } = keeper({ allowed: async (origin) => (asked.push(origin), false) });
  assert.equal((await kept.ask(vault("mine"), { op: "unlock", secret: "right" })).error, "not allowed");
  assert.deepEqual(asked, ["https://vault.example.test"]);
});

test("an unused vault is locked after its time", async () => {
  const { made, keeper: kept } = keeper({ idle: 0.001 });
  await kept.ask(vault("mine"), { op: "unlock", secret: "right" });
  assert.ok(!made[0].ended);
  await new Promise((resolve) => setTimeout(resolve, 150));
  assert.ok(made[0].ended);
});

test("the providers are asked of a worker that ends", async () => {
  const { made, keeper: kept } = keeper();
  const asked = kept.providers();
  assert.ok(kept.inUse, "the browser is kept from ending it");
  assert.deepEqual((await asked).providers, [{ id: "one" }]);
  assert.ok(made[0].ended && !kept.inUse);
});

const THERE = `${APP}one`;

/** Over the links to the apps `one`, `two` and so on, which answer as `apps` say. */
function places({ apps = [], vaults = [] }) {
  const { keeper: kept } = keeper();
  const names = ["one", "two"].slice(0, apps.length);
  const link = { asked: [] };
  const sources = new Sources({
    apps: async () => names.map((app) => ({ app, name: `Guácara ${app}` })),
    link: (app) => ({ ask: async ({ op }) => (link.asked.push([app, op]), apps[names.indexOf(app)]) }),
    vaults: async () => vaults,
    keeper: kept,
  });
  return { kept, link, sources };
}

test("logins come from every place, each with where it is", async () => {
  const vaults = [vault("mine"), vault("other")];
  const app = { outcome: "done", logins: [{ title: "there", item: "x" }], locked_vaults: 2 };
  const { kept, sources } = places({ apps: [app], vaults });
  await kept.ask(vaults[0], { op: "unlock", secret: "right" });
  const all = await sources.logins("https://a.example.test");
  assert.equal(all.outcome, "done");
  assert.deepEqual(all.logins.map(({ from, title }) => [from, title]), [[THERE, "there"], ["mine", "logins"]]);
  assert.deepEqual([all.locked_vaults, all.locked], [2, [{ id: "other", name: "the other" }]]);
});

test("an app that is closed hides nothing of the browser's own vaults", async () => {
  const vaults = [vault("mine")];
  const { kept, sources } = places({ apps: [{ outcome: "not_running", why: "closed" }], vaults });
  const before = await sources.logins("https://a.example.test");
  assert.equal(before.outcome, "locked");
  await kept.ask(vaults[0], { op: "unlock", secret: "right" });
  const all = await sources.logins("https://a.example.test");
  assert.equal(all.logins.length, 1);
  assert.deepEqual(all.troubles.map(({ from, outcome }) => [from, outcome]), [[THERE, "not_running"]]);
});

test("two apps are one list, and the one that is locked is the one to open", async () => {
  const apps = [{ outcome: "done", logins: [{ title: "a" }], locked_vaults: 0 }, { outcome: "locked", locked_vaults: 1 }];
  const all = await places({ apps }).sources.logins("https://a.example.test");
  assert.deepEqual([all.outcome, all.logins.length, all.locked_vaults, all.raises], ["done", 1, 1, `${APP}two`]);
  assert.deepEqual(all.saves, [{ id: THERE, name: "Guácara one" }]);
});

test("a login is asked for only where it is", async () => {
  const vaults = [vault("mine")];
  const { kept, link, sources } = places({ apps: [{ outcome: "done" }], vaults });
  await kept.ask(vaults[0], { op: "unlock", secret: "right" });
  assert.equal((await sources.of("mine").ask({ op: "fill" })).logins[0].title, "fill");
  assert.deepEqual(link.asked, []);
  await sources.of(THERE).ask({ op: "fill" });
  assert.deepEqual(link.asked, [["one", "fill"]]);
  assert.equal((await sources.of(`${APP}gone`).ask({ op: "fill" })).outcome, "unpaired");
  assert.equal((await sources.of("gone").ask({ op: "fill" })).outcome, "nothing");
});

test("a browser with nothing yet says so", async () => {
  assert.equal((await places({}).sources.logins("https://a.example.test")).outcome, "nowhere");
});
