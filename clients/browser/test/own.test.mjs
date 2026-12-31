// A vault of the browser's own, by its pages, with no app: set up, unlocked in two steps, filled from, saved to, locked.
// The vault is a stand-in (`own-worker.js`); `engine.test.mjs` has the real one. `GUACARA_SHOTS` names a folder for
// pictures of the pages.
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import { launch, skip, until } from "./browser.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const HOST = "mail.example.test";
const PAGE = `<!doctype html><title>Sign in</title><form>
  <input name="user" autocomplete="username"><input name="pass" type="password"><button>Sign in</button></form>`;

let folder;
let browser;
let server;
let page;
let base;

before(async () => {
  if (skip) return;
  folder = mkdtempSync(join(tmpdir(), "guacara-own-"));
  const extension = join(folder, "extension");
  const kept = (path) => !/(node_modules|build|engine|test)$/.test(path);
  cpSync(root, extension, { recursive: true, filter: kept });
  cpSync(join(root, "test/own-worker.js"), join(extension, "src/vault-worker.js"));
  // A page opened as a tab has no click that gives the tab in front, and no test can answer the browser's own question.
  const manifest = JSON.parse(readFileSync(join(extension, "manifest.json"), "utf8"));
  manifest.host_permissions = [`http://${HOST}/*`];
  writeFileSync(join(extension, "manifest.json"), JSON.stringify(manifest));

  server = createServer((_, answer) => answer.setHeader("content-type", "text/html").end(PAGE));
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  browser = await launch([`--host-resolver-rules=MAP ${HOST} 127.0.0.1`], join(folder, "profile"));
  await browser.load(extension);
  const worker = await until(
    async () => (await browser.targets()).find((each) => each.url.endsWith("/src/background.js")),
    "the extension's start",
  );
  base = `chrome-extension://${new URL(worker.url).host}/`;
  page = await browser.open(`http://${HOST}:${server.address().port}/`);
  await browser.front(page);
  await until(() => page.run("document.forms.length === 1"), "the page");
});

after(async () => {
  await browser?.stop();
  server?.close();
  if (folder) rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
});

const open = (path) => browser.open(`${base}ui/${path}`, page);
const type = (view, fields) => view.run((all) => {
  for (const [name, value] of Object.entries(all)) document.querySelector(name).value = value;
}, fields);
const press = (view, selector) => view.run((at) => document.querySelector(at).click(), selector);
const text = (view, selector) => view.run((at) => {
  const seen = document.querySelector(at);
  return seen?.checkVisibility() ? seen.innerText : "";
}, selector);
const says = (view, selector, what) =>
  until(async () => (await text(view, selector)).includes(what), `"${what}" in ${selector}`);

async function shoot(view, name, width, height) {
  if (!process.env.GUACARA_SHOTS) return;
  await view.call("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 2, mobile: false });
  // A tab behind another may never be drawn.
  await browser.front(view);
  const { data } = await view.call("Page.captureScreenshot", { format: "png" });
  await browser.front(page);
  writeFileSync(join(process.env.GUACARA_SHOTS, `${name}.png`), Buffer.from(data, "base64"));
}

async function add(view, settings) {
  await press(view, "#add");
  await until(() => view.run("!!document.querySelector('#fields [name=account]')"), "the form");
  await type(view, { "#vault-name": "Mine", ...settings });
}

test("a vault is set up from what its provider says, and kept only when it can be used", { skip }, async () => {
  const popup = await open("popup.html");
  await says(popup, "#state", "No vault yet");
  await shoot(popup, "popup-nowhere", 340, 260);
  await popup.close();

  const view = await open("settings.html");
  await until(() => view.run("document.getElementById('minutes')?.value === '15'"), "the page");
  await add(view, { "[name=account]": "nobody" });
  const names = await view.run(() => [...document.querySelectorAll("#fields [name]")].map(({ name }) => name));
  assert.deepEqual(names, ["account", "server", "slow"], "in order, and no field for a secret or the device");
  await view.run("document.getElementById('vault').requestSubmit()");
  await says(view, "#vault-why", "there is no such account");
  assert.equal(await view.run("chrome.storage.local.get('vaults').then((kept) => kept.vaults?.length ?? 0)"), 0);

  await type(view, { "[name=account]": "ana", "[name=server]": "https://elsewhere.example.test" });
  await shoot(view, "settings-add", 700, 1000);
  await view.run("document.getElementById('vault').requestSubmit()");
  await says(view, "#own", "Mine");
  const { vaults, installation } = await view.run("chrome.storage.local.get(null)");
  assert.deepEqual(vaults[0].settings, { account: "ana", server: "https://elsewhere.example.test" });
  assert.match(installation, /^[0-9a-f-]{36}$/);
  await shoot(view, "settings", 700, 1000);
  await view.close();
});

test("a server the browser may not reach yet is named, with a way to allow it", { skip }, async () => {
  const view = await open("popup.html");
  await says(view, "#own", "Mine is locked");
  await type(view, { "#own input": "open-1" });
  await view.run("document.querySelector('#own form').requestSubmit()");
  await says(view, "#own .why", "elsewhere.example.test");
  assert.equal(await text(view, "#own button.main"), "Allow and unlock");
  await shoot(view, "popup-allow", 340, 330);
  await view.close();

  const settings = await open("settings.html");
  await until(() => settings.run("!!document.querySelector('#own .change')"), "the vault");
  await press(settings, "#own .change");
  await until(() => settings.run("document.querySelector('#fields [name=account]')?.value === 'ana'"), "the form");
  await type(settings, { "[name=server]": `http://${HOST}` });
  await settings.run("document.getElementById('vault').requestSubmit()");
  await until(() => settings.run("document.getElementById('vault').hidden"), "the change");
  await settings.close();
});

test("it is unlocked in the popup, step by step", { skip }, async () => {
  const view = await open("popup.html");
  await says(view, "#own", "Mine is locked");
  const send = "document.querySelector('#own form').requestSubmit()";
  await type(view, { "#own input": "wrong" });
  await view.run(send);
  await says(view, "#own .why", "That is not the password.");
  assert.equal(await view.run("document.querySelector('#own input').value"), "", "what was typed is not kept");
  await type(view, { "#own input": "open-1" });
  await view.run(send);
  await says(view, "#own .why", "Type the code");
  await shoot(view, "popup-step", 340, 330);
  await type(view, { "#own input": "246810" });
  await view.run(send);
  await says(view, "#logins", "Mail");
  await shoot(view, "popup-logins", 340, 360);
  const kept = JSON.stringify(await view.run("chrome.storage.local.get(null)"));
  assert.ok(!kept.includes("open-1") && !kept.includes("246810"), "no password is kept");
  await view.close();
});

test("a login is filled, and one of another site only after a yes in the popup", { skip }, async () => {
  const view = await open("popup.html");
  await says(view, "#logins", "Bank");
  const ask = (message) => view.run((m) => chrome.runtime.sendMessage(m), message);
  const { answer } = await ask({ op: "show" });
  const [mail, bank] = answer.logins;
  assert.equal((await ask({ op: "fill", ...mail })).outcome, "done");
  assert.equal(await page.run("document.forms[0].pass.value"), "own-pass-31");

  for (const [choice, outcome] of [["No", "refused"], ["Fill", "done"]]) {
    const filled = ask({ op: "fill", ...bank });
    await says(view, "#question", "bank.example.org");
    if (choice === "No") await shoot(view, "popup-question", 340, 420);
    await view.run((label) => {
      [...document.querySelectorAll("#choices button")].find((each) => each.textContent === label).click();
    }, choice);
    assert.equal((await filled).outcome, outcome);
    assert.equal(await text(view, "#question"), "");
  }
  assert.equal(await page.run("document.forms[0].pass.value"), "bank-pass-32");
  await view.close();
});

test("a typed login is saved where the person says", { skip }, async () => {
  await page.run(() => {
    document.forms[0].user.value = "ben";
    document.forms[0].pass.value = "typed-pass-33";
  });
  const view = await open("popup.html");
  await until(() => view.run("document.getElementById('save-row')?.hidden === false"), "the button");
  await press(view, "#save");
  await says(view, "#question", "Save as new in mine");
  assert.match(await text(view, "#question"), /Change the password of Mail/);
  await press(view, "#choices button");
  await says(view, "#said", "Login saved.");
  await view.close();
});

test("a vault that is locked gives nothing more, and one that is taken out is gone", { skip }, async () => {
  const view = await open("settings.html");
  const ask = (message) => view.run((m) => chrome.runtime.sendMessage(m), message);
  const [{ id }] = await ask({ op: "vaults" });
  await ask({ op: "lock", id });
  assert.equal((await ask({ op: "show" })).answer.outcome, "locked");
  await until(() => view.run("!!document.querySelector('#own .drop')"), "the vault");
  await press(view, "#own .drop");
  await until(async () => (await ask({ op: "show" })).answer.outcome === "nowhere", "its end");
  await view.close();
});
