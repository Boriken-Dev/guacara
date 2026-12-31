import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { until } from "./browser.mjs";

export const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const built = process.env.GUACARA_BUILT && resolve(process.env.GUACARA_BUILT);
export const windows = process.platform === "win32";
export const siteHost = "mail.example.test";
export const sitePermission = `http://${siteHost}/*`;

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
/** What the app of the test's configuration is called. */
const NAME = "Guácara (vaults)";
const PAGE = `<!doctype html><title>Sign in</title><form>
  <input name="user" autocomplete="username"><input name="pass" type="password">
  <input name="trap" type="password" style="position:absolute;left:-9999px"><button>Sign in</button></form>
  <script>document.forms[0].addEventListener("submit", (e) => { e.preventDefault(); globalThis.sent = true; });</script>`;

/** Exercises the extension pages, relay and app for each browser. */
export function exercise({ skip, start, prepare }) {
  let folder, browser, server, app, env, page, extensionUrl;
  /** The place of the app's logins, once it is paired. */
  let from;
  const tell = (line) => app.tell(line);
  const question = () => app.question();

  /** An app with the vaults of `config`. */
  async function startApp(config) {
    const child = spawn(join(built, "examples", "browser_link"), [config], { env, stdio: ["pipe", "pipe", "inherit"] });
    const ended = new Promise((done) => child.once("close", done));
    const questions = [];
    const lines = createInterface({ input: child.stdout });
    await Promise.race([
      new Promise((done, fail) => {
        child.once("error", fail);
        lines.on("line", (line) => (line === "ready" ? done() : questions.push(JSON.parse(line))));
      }),
      ended.then((code) => { throw new Error(`the app's side ended with ${code}`); }),
    ]);
    return {
      tell: (line) => child.stdin.write(`${line}\n`),
      question: () => until(() => questions.shift(), "a question in the app"),
      end: () => child.stdin.end(),
      stop: async () => (child.kill(), await ended),
    };
  }

  /** Pairs with the one app the settings page offers, which is `other`, and gives its place. */
  async function pairWith(other, offered) {
    const settings = await settingsPage();
    const names = () => settings.run(() => [...document.querySelectorAll("#running .name")].map((e) => e.textContent));
    await until(async () => (await names()).join() === offered, `the offer of ${offered}`);
    const before = await settings.run("document.querySelectorAll('#apps li').length");
    await settings.run("document.querySelector('#running button').click()");
    const pairing = await other.question();
    assert.equal(pairing.kind, "pair");
    assert.equal(
      await until(() => settings.run("document.getElementById('code').textContent"), "the code"),
      pairing.code,
    );
    other.tell("yes");
    await until(() => settings.run(`document.querySelectorAll('#apps li').length === ${before + 1}`), "the pairing");
    const apps = await ask(settings, { op: "apps" });
    await settings.close();
    await browser.front(page);
    return `app:${apps.find(({ name }) => name === offered).app}`;
  }
  const settingsPage = () => browser.open(extensionUrl + "ui/settings.html", page);

  async function popup() {
    const session = await browser.open(extensionUrl + "ui/popup.html", page);
    await until(
      () => session.run(() => document.readyState === "complete" && !!document.getElementById("logins")),
      "the popup's page",
    );
    return session;
  }

  const ask = (from, message) =>
    from.run((m) => (globalThis.browser ?? globalThis.chrome).runtime.sendMessage(m), message);
  const values = () => page.run(() => Object.fromEntries([...document.forms[0]].map((f) => [f.name, f.value])));
  async function clickSave(view) {
    await until(() => view.run(() => {
      const button = document.getElementById("save");
      if (document.getElementById("save-row").hidden || button.disabled) return false;
      button.click();
      return true;
    }), "the Save this login button");
  }
  const saved = (view) => until(
    () => view.run(() => document.getElementById("said").textContent === "Login saved."),
    "the save confirmation",
  );
  async function filledValues(password) {
    const found = await values();
    assert.ok(found.pass === password && found.trap === "", "only the visible password field was filled");
    assert.equal(found.user, "ana");
  }

  before(async () => {
    if (skip) return;
    folder = mkdtempSync(join(tmpdir(), "guacara-whole-"));
    const profile = join(folder, "profile");
    const extension = join(folder, "extension");
    const config = join(folder, "vaults.cfg");
    writeFileSync(config, CONFIG, { mode: 0o600 });
    prepare(extension);
    // Opening the popup as a tab does not grant activeTab. Give only the test copy access to the loopback site.
    const manifest = JSON.parse(readFileSync(join(extension, "manifest.json"), "utf8"));
    manifest.host_permissions = [sitePermission];
    writeFileSync(join(extension, "manifest.json"), JSON.stringify(manifest));

    server = createServer((_, answer) => answer.setHeader("content-type", "text/html").end(PAGE));
    await new Promise((done, fail) => server.once("error", fail).listen(0, "127.0.0.1", done));

    env = {
      ...process.env,
      GUACARA_NO_REAL_STORE: "1",
      GUACARA_LINK: windows ? `pipe:guacara-whole-${process.pid}` : `unix:${join(folder, "door")}`,
    };
    app = await startApp(config);

    ({ browser, extensionUrl } = await start({ folder, profile, extension, env }));
    page = await browser.open(`http://${siteHost}:${server.address().port}/`);
    await browser.front(page);
    await until(() => page.run("document.forms.length === 1"), "the page");
  });

  after(async () => {
    try {
      await browser?.stop();
    } finally {
      await app?.stop();
      server?.close();
      if (folder) rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
    }
  });

  test("unpaired it gets nothing; paired in the app it lists and fills, and nothing is sent", { skip }, async () => {
    const view = await popup();
    assert.equal((await ask(view, { op: "show" })).answer.outcome, "nowhere");

    from = await pairWith(app, NAME);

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
    const filled = await ask(view, { op: "fill", item: plain.item, from: plain.from });
    assert.equal(filled.outcome, "done");
    assert.ok(!JSON.stringify(filled).includes(PASSWORD), "the popup is not given the password");
    await filledValues(PASSWORD);
    assert.equal(await page.run("Boolean(globalThis.sent)"), false);
    await view.close();
  });

  test("a login saved for https is filled in an http page only after a yes in the app", { skip }, async () => {
    const view = await popup();
    await page.run("document.forms[0].reset()");
    const item = "secret:home/sealed";

    let answer = ask(view, { op: "fill", item, from });
    assert.equal((await question()).exposed, true);
    tell("no");
    assert.equal((await answer).outcome, "refused");
    assert.ok((await values()).pass === "", "a refused fill leaves the password empty");

    answer = ask(view, { op: "fill", item, from });
    await question();
    tell("yes");
    assert.equal((await answer).outcome, "done");
    assert.ok((await values()).pass === "sealed-pass-9a", "the approved login was filled");
    await view.close();
  });

  test("a login typed in the page is saved where the app says, and no part of the extension shows its password", { skip }, async () => {
    const type = (user, pass) =>
      page.run((user, pass) => {
        const form = document.forms[0];
        form.user.value = user;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(form.pass, pass);
      }, user, pass);
    await type("", "");
    let view = await popup();
    assert.equal((await ask(view, { op: "show" })).save, null, "nothing is typed");

    await type("ben", "typed-pass-77");
    await page.run(() => {
      Object.defineProperty(document.forms[0].pass, "value", { configurable: true, get: () => "" });
    });
    const shown = await ask(view, { op: "show" });
    assert.ok(shown.save && !JSON.stringify(shown).includes("typed-pass"));
    const answer = ask(view, { op: "save", tab: shown.save, from });
    let asked = await question();
    assert.deepEqual([asked.kind, asked.site, asked.username], ["save", shown.site, "ben"]);
    assert.deepEqual([asked.vaults, asked.updates ?? [], asked.default_choice], [["home"], [], 0]);
    assert.ok(!JSON.stringify(asked).includes("typed-pass"), "the question holds no password");
    await page.run(() => { delete document.forms[0].pass.value; });
    tell("no");
    assert.equal((await answer).outcome, "refused");
    await view.close();
    view = await popup();
    await clickSave(view);
    await question();
    tell("save 0");
    await saved(view);
    const made = (await ask(view, { op: "show" })).answer.logins.find((each) => each.username === "ben");
    assert.equal(made.title, "mail.example.test");

    await type("ana", "typed-pass-88");
    await view.close();
    view = await popup();
    await clickSave(view);
    asked = await question();
    assert.deepEqual([asked.updates.map((each) => each.title), asked.default_choice ?? null], [["Mail"], null]);
    tell("save 1");
    await saved(view);
    await type("", "");
    assert.equal((await ask(view, { op: "fill", item: "secret:home/plain", from })).outcome, "done");
    await filledValues("typed-pass-88");

    const kept = JSON.stringify(await view.run(() => chrome.storage.local.get(null)));
    assert.ok(!kept.includes("typed-pass"), "the extension keeps no password");
    await view.close();
  });

  test("a second app beside it is offered, paired and listed as well", { skip }, async () => {
    const config = join(folder, "work.cfg");
    writeFileSync(config, CONFIG.replaceAll("home", "work"), { mode: 0o600 });
    const work = await startApp(config);
    try {
      const there = await pairWith(work, "Guácara (work)");
      work.tell("unlock work open-7c1");
      const view = await popup();
      const both = await until(async () => {
        const { answer } = await ask(view, { op: "show" });
        return new Set(answer.logins?.map((each) => each.from)).size === 2 && answer;
      }, "the logins of both");
      const [mail] = both.logins.filter((each) => each.from === there && each.title === "Mail");
      assert.equal(mail.vault, "work");
      assert.equal((await ask(view, { op: "fill", item: mail.item, from: there })).outcome, "done");
      await filledValues(PASSWORD);

      work.end();
      await until(async () => (await ask(view, { op: "show" })).answer.troubles?.length === 1, "the end of one");
      assert.ok((await ask(view, { op: "show" })).answer.logins.every((each) => each.from === from));
      await ask(view, { op: "unpair", app: there.slice("app:".length) });
      await view.close();
    } finally {
      await work.stop();
    }
  });

  test("a login of another site is not given without a yes, and nothing after the browser is forgotten", { skip }, async () => {
    const view = await popup();
    const answer = ask(view, { op: "fill", item: "secret:home/other", from });
    const asked = await question();
    assert.deepEqual([asked.related ?? false, asked.saved_for], [false, ["bank.example.org"]]);
    tell("no");
    assert.equal((await answer).outcome, "refused");

    tell("lock home");
    await until(async () => (await ask(view, { op: "show" })).answer.outcome === "locked", "the locking");
    tell("forget");
    await until(async () => (await ask(view, { op: "show" })).answer.outcome === "unpaired", "the forgetting");
    await view.close();
  });

  test("what the extension keeps is its own key and the app's id", { skip }, async () => {
    const view = await popup();
    const kept = await view.run(() => chrome.storage.local.get(null));
    assert.deepEqual(Object.keys(kept), ["pairings"]);
    assert.deepEqual(Object.keys(kept.pairings[0]).sort(), ["app", "key", "name"]);
    await view.close();
  });

  test("the app ended, the extension says it is not running", { skip }, async () => {
    const view = await popup();
    app.end();
    await until(async () => (await ask(view, { op: "show" })).answer.outcome === "not_running", "the end");
    await view.close();
  });

  return { ask, popup, settingsPage };
}
