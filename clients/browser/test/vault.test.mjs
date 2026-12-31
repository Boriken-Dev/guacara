// A real vault in a real browser, with no app: the engine as it is built, set up by the extension's own pages, against
// the stand-in server of the provider's own tests.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { skip as noBrowser, until } from "./browser.mjs";
import { press, says, text, type, withExtension } from "./pages.mjs";
import { standIn, unbuilt } from "./stand-in.mjs";

const skip = noBrowser || unbuilt;
let kit;
let server;

before(async () => {
  if (skip) return;
  server = await standIn();
  kit = await withExtension({ host: "forge.example", hosts: ["127.0.0.1"] });
});
after(async () => {
  await kit?.stop();
  server?.stop();
});

test("a vault on a server is set up, unlocked, and fills a page with no app on the computer", { skip }, async () => {
  const settings = await kit.open("settings.html");
  await until(() => settings.run("document.getElementById('minutes')?.value === '15'"), "the page");
  await press(settings, "#add");
  await until(() => settings.run("!!document.querySelector('#fields [name=email]')"), "the form");
  await type(settings, { "#vault-name": "Work", "[name=server]": server.server, "[name=email]": server.email });
  await settings.run("document.querySelector('[name=allow_http]').checked = true");
  await kit.shoot(settings, "real-settings", 700, 1000);
  await settings.run("document.getElementById('vault').requestSubmit()");
  await until(async () => {
    const why = await text(settings, "#vault-why");
    if (why) throw new Error(why);
    return (await text(settings, "#own")).includes("Work");
  }, "the vault");
  await settings.close();

  const view = await kit.open("popup.html");
  await says(view, "#own", "Work is locked");
  await type(view, { "#own input": "not it" });
  await view.run("document.querySelector('#own form').requestSubmit()");
  await until(() => text(view, "#own .why"), "the refusal");
  await type(view, { "#own input": server.master });
  await view.run("document.querySelector('#own form').requestSubmit()");
  await until(() => view.run("document.querySelectorAll('#logins li').length > 0"), "the logins");
  await kit.shoot(view, "real-popup", 340, 360);

  const { answer } = await view.run("chrome.runtime.sendMessage({ op: 'show' })");
  assert.ok(!JSON.stringify(answer).includes(server.password), "a list holds no secret");
  const filled = view.run((m) => chrome.runtime.sendMessage(m), { op: "fill", ...answer.logins[0] });
  // The login is saved for https and this page is http: the popup asks.
  await says(view, "#question", "not encrypted");
  await kit.shoot(view, "real-question", 340, 420);
  await press(view, "#choices button");
  assert.equal((await filled).outcome, "done");
  assert.equal(await kit.page.run("document.forms[0].pass.value"), server.password);
  const kept = JSON.stringify(await view.run("chrome.storage.local.get(null)"));
  assert.ok(!kept.includes(server.master) && !kept.includes(server.password), "no password is kept");
  await view.close();
});
