// The extension in a headless browser of its own (Firefox if `GUACARA_FIREFOX` names one), with a sign-in page beside it, driven by its own pages.
// `GUACARA_SHOTS` names a folder for pictures of them.
import { cpSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { manifestFor } from "../tools/build.mjs";
import { launch, skip as noBrowser, until } from "./browser.mjs";
import { firefox, homeIn, launchFirefox } from "./firefox.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const PAGE = `<!doctype html><title>Sign in</title><form>
  <input name="user" autocomplete="username"><input name="pass" type="password"><button>Sign in</button></form>`;

/** Why these are not run here, or false. */
export const skip = firefox ? false : noBrowser;

/**
 * Starts it, with a page of `host` in front. `worker` names a stand-in for the vaults' worker in this folder, and
 * `hosts` more hosts the browser lets it reach: no test can answer the browser's own question.
 */
export async function withExtension({ host, worker, hosts = [] }) {
  const folder = mkdtempSync(join(tmpdir(), "guacara-own-"));
  const extension = join(folder, "extension");
  for (const part of ["manifest.json", "src", "ui", "icons", ...(worker ? [] : ["engine"])]) {
    cpSync(join(root, part), join(extension, part), { recursive: true });
  }
  if (worker) cpSync(join(root, "test", worker), join(extension, "src/vault-worker.js"));
  // A page of the extension opened as a tab has no click that gives it the tab in front.
  const manifest = manifestFor(firefox ? "firefox" : "chrome");
  manifest.host_permissions = [host, ...hosts].map((each) => `http://${each}/*`);
  writeFileSync(join(extension, "manifest.json"), JSON.stringify(manifest));

  const server = createServer((_, answer) => answer.setHeader("content-type", "text/html").end(PAGE));
  await new Promise((done) => server.listen(0, "127.0.0.1", done));
  const { browser, base } = await started(folder, extension, host);
  const stop = async () => {
    await browser.stop();
    server.close();
    rmSync(folder, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  };
  try {
    const page = await browser.open(`http://${host}:${server.address().port}/`);
    await browser.front(page);
    await until(() => page.run("document.forms.length === 1"), "the page");
    return {
      page,
      stop,
      open: (path) => browser.open(base + path, page),
      async shoot(view, name, width, height) {
        if (!process.env.GUACARA_SHOTS || firefox) return;
        const size = { width, height, deviceScaleFactor: 2, mobile: false };
        await view.call("Emulation.setDeviceMetricsOverride", size);
        // A tab behind another may never be drawn.
        await browser.front(view);
        const { data } = await view.call("Page.captureScreenshot", { format: "png" });
        await browser.front(page);
        writeFileSync(join(process.env.GUACARA_SHOTS, `${name}.png`), Buffer.from(data, "base64"));
      },
    };
  } catch (error) {
    await stop();
    throw error;
  }
}

async function started(folder, extension, host) {
  const profile = join(folder, "profile");
  if (firefox) {
    const env = { ...process.env };
    homeIn(folder, env);
    // A background page rests after half a minute: here soon, for a test that waits for it.
    const more = { "extensions.background.idle.timeout": 7000 };
    const { browser, extensionUrl } = await launchFirefox({ profile, extension, env, host, more });
    return { browser, base: `${extensionUrl}ui/` };
  }
  const browser = await launch([`--host-resolver-rules=MAP ${host} 127.0.0.1`], profile);
  try {
    await browser.load(extension);
    const worker = await until(
      async () => (await browser.targets()).find((each) => each.url.endsWith("/src/background.js")),
      "the extension's start",
    );
    return { browser, base: `chrome-extension://${new URL(worker.url).host}/ui/` };
  } catch (error) {
    await browser.stop();
    throw error;
  }
}

export const type = (view, fields) => view.run((all) => {
  for (const [name, value] of Object.entries(all)) document.querySelector(name).value = value;
}, fields);
export const press = (view, selector) => view.run((at) => document.querySelector(at).click(), selector);
/** Chooses the first kind of vault whose form shows `selector`. */
export async function choose(view, selector) {
  await press(view, "#add");
  await until(() => view.run("document.getElementById('kind').options.length > 1"), "the kinds");
  await view.run((wanted) => {
    const kind = document.getElementById("kind");
    for (const { value } of [...kind.options]) {
      kind.value = value;
      kind.dispatchEvent(new Event("change"));
      if (document.querySelector(wanted)) return;
    }
    throw new Error(`no kind with ${wanted}`);
  }, selector);
}
export const text = (view, selector) => view.run((at) => {
  const seen = document.querySelector(at);
  return seen?.checkVisibility() ? seen.innerText : "";
}, selector);
export const says = (view, selector, what) =>
  until(async () => (await text(view, selector)).includes(what), `"${what}" in ${selector}`);
