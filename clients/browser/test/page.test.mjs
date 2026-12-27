// The fields a page is filled in, in a real browser over pages made for it: the part that runs in the page is given to
// each one as the worker gives it, in a world of its own.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createServer } from "node:http";
import { after, before, test } from "node:test";

import { launch, skip } from "./browser.mjs";

const script = readFileSync(new URL("../src/page.js", import.meta.url), "utf8");
const VALUES = { username: "ana", password: "MARKER-PASSWORD", code: "123456" };

let browser;
let server;
let tab;
let html = "";
let origin;

before(async () => {
  if (skip) return;
  server = createServer((request, response) => {
    response.setHeader("content-type", "text/html; charset=utf-8");
    response.end(request.url === "/inner" ? form() : request.url === "/around" ? around() : html);
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));
  origin = `http://127.0.0.1:${server.address().port}`;
  // Every frame in one process, so that one session reaches them all.
  browser = await launch(["--disable-site-isolation-trials", "--disable-features=IsolateSandboxedIframes"]);
  tab = await browser.open("about:blank");
  await tab.call("Emulation.setDeviceMetricsOverride", { width: 1000, height: 700, deviceScaleFactor: 1, mobile: false });
});

after(async () => {
  tab?.close();
  await browser?.stop();
  server?.close();
});

const form = (more = "") => `<form action="/sent"><input name="user" autocomplete="username">
  <input name="pass" type="password" autocomplete="current-password">${more}<button>Sign in</button></form>`;

/** A page that puts the first one's sign-in form in a frame. */
const around = () => `<iframe src="${origin}/inner" width="400" height="200"></iframe>`;

/** Shows `body`, runs the part in the page and in each frame that is asked for, and gives a way to ask it. */
async function page(body, { path = "/" } = {}) {
  html = `<!doctype html><meta charset="utf-8"><title>t</title><body>${body}
    <script>
      window.heard = [];
      for (const kind of ["input", "change", "submit"])
        addEventListener(kind, (event) => { heard.push(kind); if (kind === "submit") event.preventDefault(); }, true);
    </script>`;
  tab.events.length = 0;
  await tab.call("Page.navigate", { url: `${origin}${path}` });
  await tab.run(() => new Promise((done) => (document.readyState === "complete" ? done() : addEventListener("load", done))));
  const world = async (frameId) => {
    const { executionContextId } = await tab.call("Page.createIsolatedWorld", { frameId, worldName: "test" });
    const run = async (expression) => {
      const reply = await tab.call("Runtime.evaluate", {
        expression,
        contextId: executionContextId,
        returnByValue: true,
      });
      assert.equal(reply.exceptionDetails, undefined, reply.exceptionDetails?.exception?.description);
      return reply.result.value;
    };
    await run(`${script};0`);
    return {
      look: () => run("guacaraPage.look()"),
      save: (from = origin) => run(`guacaraPage.save(${JSON.stringify(from)})`),
      fill: (values = VALUES, from = origin) =>
        run(`guacaraPage.fill(${JSON.stringify(from)}, ${JSON.stringify(values)})`),
    };
  };
  const { frameTree } = await tab.call("Page.getFrameTree");
  const main = await world(frameTree.frame.id);
  return {
    ...main,
    frame: () => world(frameTree.childFrames[0].frame.id),
    innermost: () => world(frameTree.childFrames[0].childFrames[0].frame.id),
    values: () =>
      tab.run(() => Object.fromEntries([...document.querySelectorAll("input")].map((each) => [each.name, each.value]))),
    heard: () => tab.run(() => window.heard),
  };
}

test("a sign-in form is filled, told of it, and not sent", { skip }, async () => {
  const at = await page(form());
  assert.deepEqual(await at.look(), { origin, has: ["username", "password"], choosing: false, typed: false });
  assert.deepEqual(await at.fill(), { filled: ["username", "password"], covered: false });
  assert.deepEqual(await at.values(), { user: "ana", pass: "MARKER-PASSWORD" });
  assert.deepEqual(await at.heard(), ["input", "change", "input", "change"]);
});

test("look reports a typed password and save reads the sign-up form on demand", { skip }, async () => {
  const at = await page('<form><input autocomplete="email" value="ana@example.test">' +
    '<input type="password" autocomplete="new-password" value="MARKER">' +
    '<input type="password" autocomplete="new-password" value="MARKER"></form>');
  const looked = await at.look();
  assert.equal(looked.typed, true);
  assert.ok(!JSON.stringify(looked).includes("MARKER"));
  assert.equal(await at.save("https://other.test"), null);
  assert.deepEqual(await at.save(), { username: "ana@example.test", password: "MARKER" });
  assert.deepEqual(await at.heard(), []);
});

test("a change of password is saved as the new one, with or without hints", { skip }, async () => {
  for (const hints of [['current-password', 'new-password', 'new-password'], ['off', 'off', 'off']]) {
    const at = await page(`<form><input name="user" value="ana">
      <input type="password" autocomplete="${hints[0]}" value="old">
      <input type="password" autocomplete="${hints[1]}" value="next">
      <input type="password" autocomplete="${hints[2]}" value="next"></form>`);
    assert.deepEqual(await at.save(), { username: "ana", password: "next" });
  }
});

test("the page's replacement value getter is outside the isolated read", { skip }, async () => {
  const at = await page(form());
  await tab.run(() => {
    const descriptor = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value");
    document.querySelector('[name="user"]').value = "ana";
    document.querySelector('[name="pass"]').value = "typed";
    Object.defineProperty(HTMLInputElement.prototype, "value", {
      ...descriptor,
      get() {
        window.heard.push("getter");
        return "OVERRIDE";
      },
    });
  });
  assert.equal((await at.look()).typed, true);
  assert.deepEqual(await at.save(), { username: "ana", password: "typed" });
  assert.deepEqual(await at.heard(), []);
});

test("only the values that are given are filled", { skip }, async () => {
  const at = await page(form());
  assert.deepEqual((await at.fill({ username: null, password: "x" })).filled, ["password"]);
  assert.deepEqual(await at.values(), { user: "", pass: "x" });
});

test("a page that has become another one is not filled", { skip }, async () => {
  const at = await page(form());
  assert.deepEqual((await at.fill(VALUES, "https://example.com")).filled, []);
  assert.deepEqual(await at.values(), { user: "", pass: "" });
});

const hidden = {
  "display: none": '<div style="display:none">#</div>',
  "visibility: hidden": '<div style="visibility:hidden">#</div>',
  "no opacity": '<div style="opacity:0">#</div>',
  "hardly any opacity": '<div style="opacity:.3"><div style="opacity:.3">#</div></div>',
  "off the left": '<div style="position:absolute;left:-5000px">#</div>',
  "off the top": '<div style="position:absolute;top:-5000px">#</div>',
  "no size": '<style>input{width:1px!important;height:1px!important;padding:0;border:0}</style>#',
};
for (const [how, around] of Object.entries(hidden)) {
  test(`a hidden form is not seen (${how})`, { skip }, async () => {
    const at = await page(around.replace("#", form()));
    assert.deepEqual((await at.look()).has, []);
    assert.deepEqual((await at.fill()).filled, []);
    assert.deepEqual(await at.values(), { user: "", pass: "" });
  });
}

test("a hidden field beside the seen ones is left alone", { skip }, async () => {
  const trap = '<input name="trap" type="password" style="position:absolute;left:-9999px">';
  const at = await page(form(trap));
  assert.deepEqual((await at.fill()).filled, ["username", "password"]);
  assert.deepEqual(await at.values(), { user: "ana", pass: "MARKER-PASSWORD", trap: "" });
});

test("a field that something covers, or that is cut away, is not filled", { skip }, async () => {
  for (const over of [
    `${form()}<div style="position:fixed;inset:0;background:#fff">Welcome</div>`,
    `<div style="height:0;overflow:hidden">${form()}</div>`,
    `<div style="clip-path:inset(100%)">${form()}</div>`,
    `<div style="pointer-events:none">${form()}</div>`,
  ]) {
    const at = await page(over);
    assert.deepEqual(await at.fill(), { filled: [], covered: true }, over);
    assert.deepEqual(await at.values(), { user: "", pass: "" });
  }
});

test("a form further down the page is brought into view and filled", { skip }, async () => {
  const at = await page(`<div style="height:3000px"></div>${form()}`);
  assert.deepEqual((await at.fill()).filled, ["username", "password"]);
  assert.ok((await tab.run(() => scrollY)) > 1000);
});

test("a form that chooses a password is not filled", { skip }, async () => {
  for (const passwords of [
    '<input name="a" type="password"><input name="b" type="password">',
    '<input name="a" type="password" autocomplete="new-password">',
  ]) {
    const at = await page(`<form><input name="email" type="email">${passwords}</form>`);
    assert.deepEqual(await at.look(), { origin, has: [], choosing: true, typed: false });
    assert.deepEqual((await at.fill()).filled, []);
  }
});

test("a change of password takes only the present one", { skip }, async () => {
  const at = await page(`<form><input name="now" type="password" autocomplete="current-password">
    <input name="next" type="password" autocomplete="new-password">
    <input name="again" type="password" autocomplete="new-password"></form>`);
  assert.deepEqual((await at.fill()).filled, ["password"]);
  assert.deepEqual(await at.values(), { now: "MARKER-PASSWORD", next: "", again: "" });
});

test("beside a sign-up form the sign-in form is the one filled", { skip }, async () => {
  const at = await page(`<form><input name="mail" type="email"><input name="a" type="password">
    <input name="b" type="password"></form>${form()}`);
  assert.deepEqual((await at.fill()).filled, ["username", "password"]);
  assert.deepEqual(await at.values(), { mail: "", a: "", b: "", user: "ana", pass: "MARKER-PASSWORD" });
});

test("a page that asks for the user name first gets that alone", { skip }, async () => {
  const at = await page('<input type="search" name="q"><form><label>Email or phone <input name="id"></label></form>');
  assert.deepEqual((await at.look()).has, ["username"]);
  assert.deepEqual((await at.fill()).filled, ["username"]);
  assert.deepEqual(await at.values(), { q: "", id: "ana" });
});

test("a page with no place to sign in has nothing", { skip }, async () => {
  const at = await page('<form role="search"><input name="q" type="search"><input name="search"></form>');
  assert.deepEqual((await at.look()).has, []);
});

test("a one-time code goes into its own field", { skip }, async () => {
  for (const field of ['<input name="c" autocomplete="one-time-code">', '<input name="c" id="totp" type="password">']) {
    const at = await page(`<form>${field}</form>`);
    assert.deepEqual((await at.look()).has, ["code"]);
    assert.deepEqual((await at.fill()).filled, ["code"]);
    assert.deepEqual(await at.values(), { c: "123456" });
  }
});

test("a field that cannot be typed into is left alone", { skip }, async () => {
  const at = await page('<form><input name="u" readonly value="x"><input name="p" type="password" disabled></form>');
  assert.deepEqual((await at.look()).has, []);
});

test("a form in an open shadow root is filled", { skip }, async () => {
  const at = await page(`<div id="host"></div><script>
    host.attachShadow({ mode: "open" }).innerHTML = ${JSON.stringify(form())};</script>`);
  assert.deepEqual((await at.fill()).filled, ["username", "password"]);
  assert.equal(await tab.run(() => host.shadowRoot.querySelector("[name=pass]").value), "MARKER-PASSWORD");
});

test("a frame of the page's origin can be filled, unless it is hidden", { skip }, async () => {
  const seen = await page('<iframe src="/inner" width="500" height="300"></iframe>');
  assert.deepEqual((await seen.look()).has, []);
  const inner = await seen.frame();
  assert.deepEqual(await inner.look(), { origin, has: ["username", "password"], choosing: false, typed: false });
  assert.deepEqual((await inner.fill()).filled, ["username", "password"]);

  const hiding = await page('<iframe src="/inner" width="500" height="300" style="opacity:0"></iframe>');
  assert.deepEqual((await (await hiding.frame()).look()).has, []);
});

test("a frame of another origin says so, and a frame inside one is not filled", { skip }, async () => {
  // `sandbox` without `allow-same-origin` gives the frame an origin of its own.
  const at = await page('<iframe sandbox="allow-scripts" src="/inner" width="500" height="300"></iframe>');
  const inner = await at.frame();
  const looked = await inner.look();
  assert.notEqual(looked.origin, origin);
  assert.deepEqual(looked.has, []);
  assert.deepEqual((await inner.fill()).filled, []);

  // The page's own form, framed by somebody else's page inside it: that page decides what is drawn around it.
  const other = origin.replace("127.0.0.1", "localhost");
  const nested = await page(`<iframe src="${other}/around" width="500" height="300"></iframe>`);
  const form = await nested.innermost();
  assert.deepEqual(await form.look(), { origin, has: [], choosing: false, typed: false });
  assert.deepEqual((await form.fill()).filled, []);
});
