// What a click on the extension's button gives it, with the manifest as it ships: nothing of a tab before, that tab after.
// The button is pressed through the browser's pipe, the only way it takes that from.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

import { program, skip, until } from "./browser.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/** The browser over its pipe: `call` one method, `run` an expression in a target, `stop` it. */
function piped(profile) {
  const flags = [
    "--headless=new",
    `--user-data-dir=${profile}`,
    "--remote-debugging-pipe",
    "--enable-unsafe-extension-debugging",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-sync",
    "--disable-background-networking",
    "--host-resolver-rules=MAP *.example.test 127.0.0.1",
    "about:blank",
  ];
  const child = spawn(program, flags, { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] });
  const ended = new Promise((resolve) => child.once("exit", resolve));
  const waiting = new Map();
  let last = 0;
  let read = "";
  child.stdio[3].on("error", () => {});
  child.stdio[4].setEncoding("utf8").on("data", (text) => {
    const messages = (read + text).split("\0");
    read = messages.pop();
    for (const { id, result, error } of messages.map((each) => JSON.parse(each))) {
      const [resolve, reject] = waiting.get(id) ?? [];
      waiting.delete(id);
      if (error) reject?.(new Error(error.message));
      else resolve?.(result);
    }
  });
  const call = (method, params = {}, sessionId = undefined) =>
    new Promise((resolve, reject) => {
      waiting.set(++last, [resolve, reject]);
      child.stdio[3].write(`${JSON.stringify({ id: last, method, params, sessionId })}\0`);
    });
  return {
    call,
    targets: async () => (await call("Target.getTargets", { filter: [{}] })).targetInfos,
    async run(targetId, expression) {
      const { sessionId } = await call("Target.attachToTarget", { targetId, flatten: true });
      const reply = await call("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true }, sessionId);
      await call("Target.detachFromTarget", { sessionId });
      if (reply.exceptionDetails) throw new Error(reply.exceptionDetails.exception?.description);
      return reply.result.value;
    },
    async stop() {
      child.kill();
      await ended;
    },
  };
}

test("a tab and its page are the extension's only after a click", { skip, timeout: 60_000 }, async (t) => {
  const folder = mkdtempSync(join(tmpdir(), "guacara-click-"));
  const server = createServer((_, answer) => answer.setHeader("content-type", "text/html").end(
    '<title>In</title><input type="password" value="PAGE-MARKER">',
  ));
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const browser = piped(join(folder, "profile"));
  try {
    const { id } = await browser.call("Extensions.loadUnpacked", { path: root });
    const find = async (what) => (await browser.targets()).find(what);
    const worker = await until(() => find((each) => each.url === `chrome-extension://${id}/src/background.js`), "it");
    await until(() => browser.run(worker.targetId, "Boolean(globalThis.chrome?.scripting)"), "the worker's start");
    const address = `http://mail.example.test:${server.address().port}/`;
    const { targetId } = await browser.call("Target.createTarget", { url: address });
    const tab = await until(() => find((each) => each.type === "tab" && each.url === address), "the tab");
    await browser.call("Target.activateTarget", { targetId });
    // The tab says its address before its page is there, and a page that comes after the click ends what it gave.
    const there = `document.readyState === "complete" && location.href === "${address}"`;
    await until(() => browser.run(targetId, there), "the page");

    const query = "chrome.tabs.query({ active: true, lastFocusedWindow: true })";
    const seen = () => browser.run(worker.targetId, `${query}.then(([tab]) => tab?.url ?? null)`);
    const reached = () =>
      browser.run(
        worker.targetId,
        `${query}.then(([tab]) => chrome.scripting.executeScript({ target: { tabId: tab.id }, func: () => 1 }))
          .then(() => true, () => false)`,
      );
    assert.equal(await seen(), null);
    assert.equal(await reached(), false);

    try {
      await browser.call("Extensions.triggerAction", { id, targetId: tab.targetId });
    } catch (error) {
      if (/wasn't found/.test(error.message)) return t.skip("this browser's protocol cannot press the button");
      throw error;
    }
    const popup = await until(() => find((each) => each.url.endsWith("/ui/popup.html")), "the popup");
    assert.equal(await until(seen, "the tab's address"), address);
    assert.equal(await reached(), true);
    const shown = () => browser.run(popup.targetId, "document.getElementById('site')?.textContent");
    assert.equal(await until(shown, "the site"), new URL(address).host);
    const save = await until(() => browser.run(popup.targetId,
      'document.querySelector("#save:not([hidden])")?.textContent'), "the save button");
    assert.equal(save, "Save this login");
    assert.ok(!(await browser.run(popup.targetId, "document.body.innerText")).includes("PAGE-MARKER"));
    // Pressed by a browser that is not paired: the page is read and the worker's answer comes back.
    await browser.run(popup.targetId, "document.getElementById('save').click()");
    const said = () => browser.run(popup.targetId,
      "[document.getElementById('said').textContent].find((text) => text && text !== 'Answer in Guácara.')");
    assert.equal(await until(said, "the answer to a save"), "this browser is not paired with Guácara");
    assert.ok(!(await browser.run(popup.targetId, "document.body.innerText")).includes("PAGE-MARKER"));
  } finally {
    await browser.stop();
    server.close();
    rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  }
});
