// A real vault in a real browser, with no app: the engine as it is built, set up by the extension's own pages, against
// the stand-in server of the provider's own tests, and against the `guacara` command as another machine.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";

import { until } from "./browser.mjs";
import { choose, press, says, skip as noBrowser, text, type, withExtension } from "./pages.mjs";
import { PASSWORD, built, machine, openedHere } from "./machine.mjs";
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
  await choose(settings, "#fields [name=email]");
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

test("another machine's vaults are paired with by a PIN, and fill a page", { skip: skip || (built ? false : "GUACARA_BUILT is not set") }, async () => {
  const settings = await kit.open("settings.html");
  await until(() => settings.run("document.getElementById('minutes')?.value === '15'"), "the page");
  // Chrome's is let in by itself.
  const origin = await settings.run("location.origin");
  const there = machine(origin.startsWith("moz-") ? [origin] : null, "forge.example");
  try {
    await choose(settings, "#pin-row:not([hidden])");
    const { address, pin, ended } = await there.pair("browser");
    await type(settings, { "#vault-name": "Desk", "#fields input": address, "#pin": pin });
    await kit.shoot(settings, "real-pairing", 700, 1000);
    await settings.run("document.getElementById('vault').requestSubmit()");
    await until(async () => {
      const why = await text(settings, "#vault-why");
      if (why) throw new Error(why);
      return (await text(settings, "#own")).includes("Desk");
    }, "the pairing");
    assert.equal(await ended, 0);
    there.asksNobody();
    const serving = await there.serve();
    await settings.run((name) => {
      const row = [...document.querySelectorAll("#own li")].find((each) => each.innerText.includes(name));
      row.querySelector(".change").click();
    }, "Desk");
    await until(() => settings.run("document.getElementById('vault-name').value === 'Desk'"), "the form");
    await type(settings, { "#fields input": serving });
    await settings.run("document.getElementById('vault').requestSubmit()");
    await until(() => settings.run("document.getElementById('vault').hidden"), "the change");
    await settings.close();

    const view = await kit.open("popup.html");
    const show = () => view.run("chrome.runtime.sendMessage({ op: 'show' })");
    const login = await until(async () => {
      const { answer } = await show();
      return answer.logins?.find(({ title }) => title === "Mail");
    }, "the other machine's login");
    await kit.shoot(view, "real-far", 340, 420);
    const filled = view.run((m) => chrome.runtime.sendMessage(m), { op: "fill", ...login });
    assert.equal((await filled).outcome, "done");
    assert.equal(await kit.page.run("document.forms[0].pass.value"), PASSWORD);
    await view.close();
  } finally {
    await there.end();
  }
});

test("a vault this browser keeps is made, saved to and copied, and the copy opens on a computer", { skip }, async () => {
  const master = "a long password 7d21";
  const rowOf = (view, name, act) => view.run((wanted, button) => {
    const row = [...document.querySelectorAll("#own li")].find((each) => each.innerText.includes(wanted));
    row.querySelector(button).click();
    return row.innerText;
  }, name, act);
  let settings = await kit.open("settings.html");
  await until(() => settings.run("document.getElementById('minutes')?.value === '15'"), "the page");
  await choose(settings, "#file-row:not([hidden])");
  assert.equal(await settings.run("document.querySelectorAll('#fields [name=path], #fields [name=create]').length"), 0);
  await type(settings, { "#vault-name": "Here" });
  await kit.shoot(settings, "kept-add", 700, 1100);
  await settings.run("document.getElementById('vault').requestSubmit()");
  await until(() => settings.run("!!document.querySelector('#first:not([hidden]) [name=password]')"), "the password's form");
  await kit.shoot(settings, "kept-first", 700, 1100);

  const twice = (first, second) => settings.run((...values) => {
    [...document.querySelectorAll("#first input")].forEach((input, index) => {
      input.value = values[index];
      input.dispatchEvent(new Event("input"));
    });
    document.getElementById("first").requestSubmit();
  }, first, second);
  await twice(master, "a slip");
  assert.equal(await settings.run("document.querySelectorAll('#first input')[1].validity.customError"), true);
  await twice(master, master);
  await until(async () => {
    const why = await text(settings, "#first .why");
    if (why) throw new Error(why);
    return settings.run("document.getElementById('first').hidden");
  }, "the new vault");
  await says(settings, "#own", "kept only in this browser");
  await kit.shoot(settings, "kept", 700, 1100);

  await kit.page.run(() => {
    document.forms[0].user.value = "eva";
    document.forms[0].pass.value = "kept-pass-44";
  });
  const popup = await kit.open("popup.html");
  const ask = (message) => popup.run((m) => chrome.runtime.sendMessage(m), message);
  const { id } = (await ask({ op: "vaults" })).find(({ name }) => name === "Here");
  const { answer, save } = await ask({ op: "show" });
  assert.ok(answer.saves.some((each) => each.id === id), "it takes logins");
  const saved = ask({ op: "save", tab: save, from: id });
  await says(popup, "#question", "Save as new");
  await press(popup, "#choices button");
  assert.equal((await saved).outcome, "done");
  const own = async () => (await ask({ op: "show" })).answer.logins?.find(({ from }) => from === id);
  assert.equal((await own()).username, "eva");

  // Locked, it is only its file, and only its password opens that.
  await ask({ op: "lock", id });
  assert.equal(await own(), undefined);
  assert.notEqual((await ask({ op: "unlock", id, secret: "not it" })).unlocked?.outcome, "done");
  assert.equal((await ask({ op: "unlock", id, secret: master })).unlocked.outcome, "done");
  assert.equal((await own()).username, "eva");
  await popup.close();

  // What the button gives is taken here where the browser would put it among the downloads.
  await settings.run(() => {
    const make = URL.createObjectURL;
    const press = HTMLAnchorElement.prototype.click;
    URL.createObjectURL = (blob) => ((globalThis.given = blob), make.call(URL, blob));
    HTMLAnchorElement.prototype.click = function () {
      if (this.download) globalThis.called = this.download;
      else press.call(this);
    };
  });
  await rowOf(settings, "Here", ".copy");
  await until(() => settings.run("globalThis.called === 'Here.vault'"), "the copy");
  const copy = Buffer.from(await settings.run("given.arrayBuffer().then((all) => [...new Uint8Array(all)])"));
  assert.ok(!copy.includes("kept-pass-44") && !copy.includes("eva"), "it is encrypted");
  if (built) assert.match(openedHere(copy, master), /forge\.example/);

  assert.match(await rowOf(settings, "Here", ".drop"), /deletes everything in it/);
  await rowOf(settings, "Here", ".drop");
  await until(async () => !(await text(settings, "#own")).includes("Here"), "its end");
  const left = () => settings.run("import('../src/files.js').then((files) => files.names())");
  assert.deepEqual(await left(), []);
  await settings.close();

  // The copy is a vault again.
  settings = await kit.open("settings.html");
  await until(() => settings.run("document.getElementById('minutes')?.value === '15'"), "the page");
  await choose(settings, "#file-row:not([hidden])");
  await type(settings, { "#vault-name": "Back" });
  await settings.run((bytes) => {
    const files = new DataTransfer();
    files.items.add(new File([new Uint8Array(bytes)], "Here.vault"));
    document.getElementById("file").files = files.files;
    document.getElementById("vault").requestSubmit();
  }, [...copy]);
  await says(settings, "#own", "Back");
  assert.equal(await settings.run("document.getElementById('first').hidden"), true, "it has its password already");
  const back = (message) => settings.run((m) => chrome.runtime.sendMessage(m), message);
  const again = (await back({ op: "vaults" })).find(({ name }) => name === "Back").id;
  assert.equal((await back({ op: "unlock", id: again, secret: master })).unlocked.outcome, "done");
  await settings.close();
});
