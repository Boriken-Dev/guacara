// Which frame is filled, and that nothing is asked for or handed over once the page is another one.
import assert from "node:assert/strict";
import { test } from "node:test";

import { chooseFrame, fillTab, siteOf } from "../src/filling.js";
import { manifestFor } from "../tools/build.mjs";
import { stateOf } from "../ui/states.js";

const SITE = "https://example.com";
const seen = (frameId, origin, has, choosing = false) => ({
  frameId,
  documentId: `d${frameId}`,
  result: { origin, has, choosing },
});

test("only a web page is a site", () => {
  assert.equal(siteOf("https://example.com:8443/a?b#c"), "https://example.com:8443");
  assert.equal(siteOf("http://EXAMPLE.com"), "http://example.com");
  for (const other of ["", "about:blank", "chrome://settings", "file:///etc/passwd", "data:text/html,x"]) {
    assert.equal(siteOf(other), null, other);
  }
});

test("the page comes first, then a frame of its origin, and never another's", () => {
  const all = ["username", "password"];
  const chosen = (...results) => chooseFrame(results, SITE).frame?.frameId;
  assert.equal(chosen(seen(4, SITE, all), seen(0, SITE, all)), 0);
  assert.equal(chosen(seen(0, SITE, ["username"]), seen(4, SITE, all)), 4);
  assert.equal(chosen(seen(0, SITE, []), seen(4, "https://ads.test", all)), undefined);
  assert.equal(chosen(seen(0, SITE, []), seen(4, "null", all)), undefined);
  assert.equal(chosen(seen(0, SITE, []), { frameId: 5, result: null }), undefined);
});

/** A browser with one tab whose address and frames the test sets. */
function browser(frames, { url = `${SITE}/sign-in`, fills = { filled: ["password"], covered: false } } = {}) {
  const fake = { url, injected: [] };
  fake.tabs = {
    query: async () => [{ id: 3, url: fake.url }],
    get: async () => ({ id: 3, url: fake.url }),
  };
  fake.scripting = {
    async executeScript(call) {
      fake.injected.push(call);
      if (call.files) return [];
      return call.args ? [{ result: fills }] : frames;
    },
  };
  return fake;
}

const answering = (answer, seenIt = () => {}) => ({
  asked: [],
  async ask(request) {
    this.asked.push(request);
    seenIt();
    return answer;
  },
});
const values = { outcome: "done", filled: { username: "ana", password: "MARKER" } };

test("the app is asked for what the page has, and only that document gets it", async () => {
  const fake = browser([seen(0, SITE, ["password"])]);
  const link = answering(values);
  const answer = await fillTab(fake, link, "secret:home/x");
  assert.deepEqual(link.asked, [{ op: "fill", url: SITE, item: "secret:home/x", want: ["password"] }]);
  const last = fake.injected.at(-1);
  assert.deepEqual(last.target, { tabId: 3, documentIds: ["d0"] });
  assert.equal(last.args[0], SITE);
  assert.deepEqual(answer, { outcome: "done", filled: ["password"] }, "and the answer holds no value");
});

test("where the browser cannot name a document, its frame is named", async () => {
  const { documentId: _, ...frame } = seen(0, SITE, ["password"]);
  const fake = browser([frame]);
  await fillTab(fake, answering(values), "x");
  assert.deepEqual(fake.injected.at(-1).target, { tabId: 3, frameIds: [0] });
});

test("a tab that went elsewhere while the person was asked gets nothing", async () => {
  const fake = browser([seen(0, SITE, ["password"])]);
  const link = answering(values, () => (fake.url = "https://evil.test/"));
  assert.equal((await fillTab(fake, link, "x")).outcome, "refused");
  assert.ok(!fake.injected.some((call) => call.args));
});

test("nothing is asked for where there is nothing to fill", async () => {
  for (const [frames, options, outcome] of [
    [[], { url: "chrome://settings" }, "refused"],
    [[seen(0, SITE, [])], {}, "nothing"],
    [[seen(0, SITE, [], true)], {}, "nothing"],
    [[seen(2, "https://ads.test", ["password"])], {}, "nothing"],
  ]) {
    const link = answering(values);
    assert.equal((await fillTab(browser(frames, options), link, "x")).outcome, outcome);
    assert.deepEqual(link.asked, []);
  }
});

test("a refusal is passed on without anything else", async () => {
  const link = answering({ outcome: "refused", why: "refused in Guácara", filled: null });
  const fake = browser([seen(0, SITE, ["password"])]);
  assert.deepEqual(await fillTab(fake, link, "x"), { outcome: "refused", why: "refused in Guácara" });
});

test("the popup has words for every way it can go", () => {
  for (const outcome of ["no_host", "not_running", "unpaired", "other_app", "locked", "failed", "a new word"]) {
    const state = stateOf(SITE, { outcome });
    assert.ok(state.title && state.act, outcome);
  }
  assert.match(stateOf(SITE, { outcome: "done", logins: [] }).text, /example\.com/);
  assert.ok(stateOf(null, { outcome: "done" }));
  assert.equal(stateOf(SITE, { outcome: "done", logins: [{}] }), null);
});

test("each browser's manifest asks for the same few permissions", () => {
  const chrome = manifestFor("chrome");
  const firefox = manifestFor("firefox");
  for (const manifest of [chrome, firefox]) {
    assert.deepEqual(manifest.permissions, ["nativeMessaging", "activeTab", "scripting", "storage"]);
    for (const wide of ["host_permissions", "optional_host_permissions", "content_scripts", "externally_connectable"]) {
      assert.equal(manifest[wide], undefined);
    }
  }
  assert.equal(firefox.key, undefined);
  assert.equal(firefox.browser_specific_settings.gecko.id, "guacara@boriken.dev");
  assert.deepEqual(firefox.background, { scripts: ["src/background.js"], type: "module" });
});
