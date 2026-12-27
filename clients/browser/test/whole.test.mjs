// The whole way: the extension in a browser with a profile of its own, the relay the browser starts, and the app's side
// without its window over a vault in memory. `GUACARA_BUILT` names the folder with `guacara` and `examples/browser_link`:
//   cargo build -p guacara-cli && cargo build -p guacara-app --example browser_link
//   GUACARA_BUILT=../../target/debug node --test test/whole.test.mjs
// On Windows a browser takes the relay's registration from the user's own registry only, which no test writes: it runs
// there with `GUACARA_REGISTERED=1`, once the person has run `guacara native install`.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { launch, program, until } from "./browser.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const built = process.env.GUACARA_BUILT && resolve(process.env.GUACARA_BUILT);
const windows = process.platform === "win32";
const skip = !program
  ? "no browser"
  : windows && !process.env.GUACARA_REGISTERED
    ? "a browser on Windows reads the user's own registry: GUACARA_REGISTERED says Guácara is in it"
    : !built && "GUACARA_BUILT is not set";

const PASSWORD = "mail-pass-5e0d";
const CONFIG = `
[instances.home]
provider = "guacara_secrets_memory"
[instances.home.settings]
password = "open-7c1"
[[instances.home.settings.items]]
id = "plain"
title = "Mail"
hosts = ["http://mail.example.test"]
fields = [{ name = "username", value = "ana", public = true }, { name = "password", value = "${PASSWORD}", kind = "password" }]
[[instances.home.settings.items]]
id = "sealed"
title = "Mail over https"
hosts = ["mail.example.test"]
fields = [{ name = "password", value = "sealed-pass-9a", kind = "password" }]
[[instances.home.settings.items]]
id = "other"
title = "Bank"
hosts = ["bank.example.org"]
fields = [{ name = "password", value = "bank-pass-11" }]
`;
const PAGE = `<!doctype html><title>Sign in</title><form>
  <input name="user" autocomplete="username"><input name="pass" type="password">
  <input name="trap" type="password" style="position:absolute;left:-9999px"><button>Sign in</button></form>
  <script>document.forms[0].addEventListener("submit", (e) => { e.preventDefault(); globalThis.sent = true; });</script>`;

let folder, browser, server, app, page, worker, id;
const questions = [];
const tell = (line) => app.stdin.write(`${line}\n`);
const question = () => until(() => questions.shift(), "a question in the app");

/** Runs `message` through the popup's own page, as its buttons do, with the test page's tab in front. */
async function popup() {
  const session = await browser.open(`chrome-extension://${id}/ui/popup.html`);
  const ready = "location.protocol === 'chrome-extension:' && document.readyState === 'complete'";
  await until(() => session.run(ready), "the popup's page");
  await browser.front(page);
  return session;
}

const ask = (from, message) => from.run((m) => chrome.runtime.sendMessage(m), message);
const values = () => page.run(() => Object.fromEntries([...document.forms[0]].map((f) => [f.name, f.value])));

before(async () => {
  if (skip) return;
  folder = mkdtempSync(join(tmpdir(), "guacara-whole-"));
  const profile = join(folder, "profile");
  const extension = join(folder, "extension");
  const config = join(folder, "guacara.toml");
  writeFileSync(config, CONFIG);
  cpSync(root, extension, { recursive: true, filter: (path) => !/(node_modules|build|test)$/.test(path) });
  // A click on the browser's own button cannot be made from here, and is what lets the extension see a tab. The copy
  // under test is given the test's site instead; nothing else in it differs.
  const manifest = JSON.parse(readFileSync(join(extension, "manifest.json"), "utf8"));
  manifest.host_permissions = ["http://*.example.test/*"];
  writeFileSync(join(extension, "manifest.json"), JSON.stringify(manifest));

  server = createServer((_, answer) => answer.setHeader("content-type", "text/html").end(PAGE));
  await new Promise((done) => server.listen(0, "127.0.0.1", done));

  const env = { ...process.env, GUACARA_LINK: windows ? `pipe:guacara-whole-${process.pid}` : `unix:${join(folder, "door")}` };
  app = spawn(join(built, "examples", "browser_link"), [config], { env, stdio: ["pipe", "pipe", "inherit"] });
  const lines = createInterface({ input: app.stdout });
  await new Promise((done, fail) => {
    app.once("exit", (code) => fail(new Error(`the app's side ended with ${code}`)));
    lines.on("line", (line) => (line === "ready" ? done() : questions.push(JSON.parse(line))));
  });

  if (!windows) execFileSync(join(built, "guacara"), ["native", "install", "--profile", profile]);
  Object.assign(process.env, { GUACARA_LINK: env.GUACARA_LINK });
  browser = await launch(["--host-resolver-rules=MAP *.example.test 127.0.0.1"], profile);
  await browser.load(extension);
  worker = await until(
    async () => (await browser.targets()).find((each) => each.url.endsWith("/src/background.js")),
    "the extension's start",
  );
  id = new URL(worker.url).host;
  page = await browser.open(`http://mail.example.test:${server.address().port}/`);
  await until(() => page.run("document.forms.length === 1"), "the page");
});

after(async () => {
  await browser?.stop();
  app?.kill();
  server?.close();
  if (folder) rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
});

test("the extension's id is the one the relay's registration allows", () => {
  const { key } = JSON.parse(readFileSync(join(root, "manifest.json"), "utf8"));
  const digest = createHash("sha256").update(Buffer.from(key, "base64")).digest("hex").slice(0, 32);
  const named = [...digest].map((digit) => String.fromCharCode(97 + parseInt(digit, 16))).join("");
  const source = readFileSync(join(root, "../../crates/guacara-browser/src/lib.rs"), "utf8");
  assert.match(source, new RegExp(`EXTENSION: &str = "${named}"`));
  assert.equal(id ?? named, named);
});

test("unpaired it gets nothing; paired in the app it lists and fills, and nothing is sent", { skip }, async () => {
  const view = await popup();
  assert.equal((await ask(view, { op: "show" })).answer.outcome, "unpaired");

  const settings = await browser.open(`chrome-extension://${id}/ui/settings.html`);
  await until(() => settings.run("!document.getElementById('unpaired').hidden"), "the settings page");
  await settings.run("document.getElementById('pair').requestSubmit()");
  const pairing = await question();
  assert.equal(pairing.kind, "pair");
  assert.equal(
    await until(() => settings.run("document.getElementById('code').textContent"), "the code"),
    pairing.code,
  );
  tell("yes");
  await until(() => settings.run("!document.getElementById('paired').hidden"), "the pairing");
  settings.close();
  await browser.front(page);

  const locked = await ask(view, { op: "show" });
  assert.equal(locked.site, `http://mail.example.test:${server.address().port}`);
  assert.equal(locked.answer.outcome, "locked");

  tell("unlock home open-7c1");
  const open = await until(async () => {
    const { answer } = await ask(view, { op: "show" });
    return answer.outcome === "done" && answer;
  }, "the unlocking");
  assert.deepEqual(open.logins.map((each) => [each.title, Boolean(each.asks)]).sort(), [
    ["Mail over https", true],
    ["Mail", false],
  ]);
  assert.ok(!JSON.stringify(open).includes("pass-"), "a list holds no secret");

  const plain = open.logins.find((each) => each.title === "Mail");
  const filled = await ask(view, { op: "fill", item: plain.item });
  assert.equal(filled.outcome, "done", JSON.stringify(filled));
  assert.ok(!JSON.stringify(filled).includes(PASSWORD), "the popup is not given the password");
  assert.deepEqual(await values(), { user: "ana", pass: PASSWORD, trap: "", "": "" });
  assert.equal(await page.run("Boolean(globalThis.sent)"), false);
  view.close();
});

test("a login saved for https is filled in an http page only after a yes in the app", { skip }, async () => {
  const view = await popup();
  await page.run("document.forms[0].reset()");
  const item = "secret:home/sealed";

  let answer = ask(view, { op: "fill", item });
  assert.equal((await question()).exposed, true);
  tell("no");
  assert.equal((await answer).outcome, "refused");
  assert.equal((await values()).pass, "");

  answer = ask(view, { op: "fill", item });
  await question();
  tell("yes");
  assert.equal((await answer).outcome, "done");
  assert.equal((await values()).pass, "sealed-pass-9a");
  view.close();
});

test("a login typed in the page is saved where the app says, and no part of the extension shows its password", { skip }, async () => {
  const view = await popup();
  const type = (user, pass) =>
    page.run((user, pass) => {
      document.forms[0].user.value = user;
      document.forms[0].pass.value = pass;
    }, user, pass);
  await type("", "");
  assert.equal((await ask(view, { op: "show" })).save, null, "nothing is typed");

  await type("ben", "typed-pass-77");
  let shown = await ask(view, { op: "show" });
  assert.ok(shown.save && !JSON.stringify(shown).includes("typed-pass"), JSON.stringify(shown));
  let answer = ask(view, { op: "save", tab: shown.save });
  let asked = await question();
  assert.deepEqual([asked.kind, asked.site, asked.username], ["save", shown.site, "ben"]);
  assert.deepEqual([asked.vaults, asked.updates ?? [], asked.default_choice], [["home"], [], 0]);
  assert.ok(!JSON.stringify(asked).includes("typed-pass"), "the question holds no password");
  tell("no");
  assert.equal((await answer).outcome, "refused");
  answer = ask(view, { op: "save", tab: shown.save });
  await question();
  tell("save 0");
  assert.deepEqual(await answer, { outcome: "done" });
  const made = (await ask(view, { op: "show" })).answer.logins.find((each) => each.username === "ben");
  assert.equal(made.title, "mail.example.test");

  await type("ana", "typed-pass-88");
  shown = await ask(view, { op: "show" });
  answer = ask(view, { op: "save", tab: shown.save });
  asked = await question();
  assert.deepEqual([asked.updates.map((each) => each.title), asked.default_choice ?? null], [["Mail"], null]);
  tell("save 1");
  assert.equal((await answer).outcome, "done");
  await type("", "");
  assert.equal((await ask(view, { op: "fill", item: "secret:home/plain" })).outcome, "done");
  assert.deepEqual(await values(), { user: "ana", pass: "typed-pass-88", trap: "", "": "" });

  const kept = JSON.stringify(await view.run(() => chrome.storage.local.get(null)));
  assert.ok(!kept.includes("typed-pass"), "the extension keeps no password");
  view.close();
});

test("a login of another site is not given without a yes, and nothing after the browser is forgotten", { skip }, async () => {
  const view = await popup();
  const answer = ask(view, { op: "fill", item: "secret:home/other" });
  const asked = await question();
  assert.deepEqual([asked.related ?? false, asked.saved_for], [false, ["bank.example.org"]]);
  tell("no");
  assert.equal((await answer).outcome, "refused");

  tell("lock home");
  await until(async () => (await ask(view, { op: "show" })).answer.outcome === "locked", "the locking");
  tell("forget");
  await until(async () => (await ask(view, { op: "show" })).answer.outcome === "unpaired", "the forgetting");
  view.close();
});

test("what the extension keeps is its own key and the app's id", { skip }, async () => {
  const view = await popup();
  const kept = await view.run(() => chrome.storage.local.get(null));
  assert.deepEqual(Object.keys(kept), ["pairing"]);
  assert.deepEqual(Object.keys(kept.pairing).sort(), ["app", "key", "name"]);
  view.close();
});

test("the app ended, the extension says it is not running", { skip }, async () => {
  const view = await popup();
  app.removeAllListeners("exit");
  app.stdin.end();
  await until(async () => (await ask(view, { op: "show" })).answer.outcome === "not_running", "the end");
  view.close();
});
