// A vault of the browser's own, by its pages, with no app: set up, unlocked in two steps, filled from, saved to, locked.
// The vault is a stand-in (`own-worker.js`); `engine.test.mjs` has the real one. `GUACARA_SHOTS` names a folder for
// pictures of the pages.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";

import { until } from "./browser.mjs";
import { firefox } from "./firefox.mjs";
import { press, says, skip, text, type, withExtension } from "./pages.mjs";

const HOST = "mail.example.test";

let kit;
let page;

before(async () => {
  if (skip) return;
  kit = await withExtension({ host: HOST, worker: "own-worker.js" });
  page = kit.page;
});
after(() => kit?.stop());

const open = (path) => kit.open(path);

async function add(view, settings) {
  await press(view, "#add");
  await until(() => view.run("!!document.querySelector('#fields [name=account]')"), "the form");
  await type(view, { "#vault-name": "Mine", ...settings });
}

test("a vault is set up from what its provider says, and kept only when it can be used", { skip }, async () => {
  const popup = await open("popup.html");
  await says(popup, "#state", "No vault yet");
  await kit.shoot(popup, "popup-nowhere", 340, 260);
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
  await kit.shoot(view, "settings-add", 700, 1000);
  await view.run("document.getElementById('vault').requestSubmit()");
  await says(view, "#own", "Mine");
  const { vaults, installation } = await view.run("chrome.storage.local.get(null)");
  assert.deepEqual(vaults[0].settings, { account: "ana", server: "https://elsewhere.example.test" });
  assert.match(installation, /^[0-9a-f-]{36}$/);
  await kit.shoot(view, "settings", 700, 1000);
  await view.close();
});

test("a server the browser may not reach yet is named, with a way to allow it", { skip }, async () => {
  const view = await open("popup.html");
  await says(view, "#own", "Mine is locked");
  await type(view, { "#own input": "open-1" });
  await view.run("document.querySelector('#own form').requestSubmit()");
  await says(view, "#own .why", "elsewhere.example.test");
  assert.equal(await text(view, "#own button.main"), "Allow and unlock");
  await kit.shoot(view, "popup-allow", 340, 330);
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
  await kit.shoot(view, "popup-step", 340, 330);
  await type(view, { "#own input": "246810" });
  await view.run(send);
  await says(view, "#logins", "Mail");
  await kit.shoot(view, "popup-logins", 340, 360);
  const kept = JSON.stringify(await view.run("chrome.storage.local.get(null)"));
  assert.ok(!kept.includes("open-1") && !kept.includes("246810"), "no password is kept");
  await view.close();
});

test("an open vault stays open while the extension has nothing to do", { skip }, async () => {
  // Chrome ends an idle worker after 30 seconds, where the vault is not; Firefox, as set here, ends its page after 7.
  await sleep(firefox ? 16_000 : 0);
  const view = await open("popup.html");
  await says(view, "#logins", "Mail");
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
    if (choice === "No") await kit.shoot(view, "popup-question", 340, 420);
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
  const popup = await open("popup.html");
  await until(() => popup.run("document.getElementById('lock')?.hidden === false"), "the lock");
  await press(popup, "#lock");
  await says(popup, "#own", "Mine is locked");
  await popup.close();
  const view = await open("settings.html");
  const ask = (message) => view.run((m) => chrome.runtime.sendMessage(m), message);
  assert.equal((await ask({ op: "show" })).answer.outcome, "locked");
  await until(() => view.run("!!document.querySelector('#own .drop')"), "the vault");
  await press(view, "#own .drop");
  assert.equal(await text(view, "#own .drop"), "Remove it?");
  assert.equal((await ask({ op: "vaults" })).length, 1);
  await press(view, "#own .drop");
  await until(async () => (await ask({ op: "show" })).answer.outcome === "nowhere", "its end");
  await view.close();
});
