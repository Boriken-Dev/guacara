// GUACARA_FIREFOX names Firefox and GUACARA_BUILT names the folder with guacara and examples/browser_link.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { randomUUID } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { build } from "../tools/build.mjs";
import { Connection, until } from "./browser.mjs";
import { connectMarionette } from "./marionette.mjs";
import { built, exercise, siteHost, sitePermission, windows } from "./whole.mjs";

const firefox = process.env.GUACARA_FIREFOX;
const skip = !firefox
  ? "GUACARA_FIREFOX does not name a Firefox program"
  : !built
    ? "GUACARA_BUILT is not set"
    : windows && "Firefox on Windows reads the user's registry";

let uninstallHost;
const { ask, popup, settingsPage } = exercise({
  skip,
  prepare: (extension) => build("firefox", extension),
  async start({ folder, profile, extension, env }) {
    const { gecko } = JSON.parse(readFileSync(join(extension, "manifest.json"), "utf8")).browser_specific_settings;
    const uuid = randomUUID();
    const prefs = {
      "extensions.webextensions.uuids": JSON.stringify({ [gecko.id]: uuid }),
      "marionette.port": 0,
      "network.dns.localDomains": siteHost,
    };
    mkdirSync(profile);
    writeFileSync(join(profile, "user.js"), Object.entries(prefs)
      .map(([key, value]) => `user_pref(${JSON.stringify(key)}, ${JSON.stringify(value)});\n`).join(""));

    const folders = {
      HOME: "home",
      XDG_CONFIG_HOME: "config",
      XDG_CACHE_HOME: "cache",
      XDG_DATA_HOME: "data",
      XDG_RUNTIME_DIR: "runtime",
      XDG_STATE_HOME: "state",
    };
    for (const [name, subdir] of Object.entries(folders)) {
      env[name] = join(folder, subdir);
      mkdirSync(env[name], { mode: 0o700 });
    }
    execFileSync(join(built, "guacara"), ["native", "install", "--browser", "firefox"], { env });
    uninstallHost = () => execFileSync(join(built, "guacara"), ["native", "uninstall", "--browser", "firefox"], { env });

    const child = spawn(firefox, [
      "--headless", "--no-remote", "--profile", profile, "--remote-debugging-port", "0", "--remote-allow-system-access",
      "--marionette", "about:blank",
    ], { env: { ...env, MOZ_REMOTE_ALLOW_SYSTEM_ACCESS: "1" }, stdio: ["ignore", "ignore", "pipe"] });
    const ended = new Promise((done) => child.once("close", done));
    let stderr = "", launchError, bidi, marionette;
    child.once("error", (error) => { launchError = error; });
    child.stderr.setEncoding("utf8").on("data", (chunk) => { stderr = (stderr + chunk).slice(-8192); });

    const stop = async () => {
      bidi?.close();
      marionette?.close();
      child.kill();
      await ended;
    };

    try {
      const address = await until(() => {
        if (launchError) throw launchError;
        if (child.exitCode !== null) throw new Error(`Firefox ended before starting BiDi: ${stderr}`);
        return stderr.match(/WebDriver BiDi listening on (ws:\/\/127\.0\.0\.1:\d+)/)?.[1];
      }, "Firefox's BiDi server");
      bidi = new Connection(address + "/session");
      await bidi.call("session.new", { capabilities: {} });
      const installed = await bidi.call("webExtension.install", { extensionData: { type: "path", path: extension } });
      assert.equal(installed.extension, gecko.id);
      await bidi.call("session.end");
      bidi.close();

      const portFile = join(profile, "MarionetteActivePort");
      const port = await until(
        () => existsSync(portFile) && Number(readFileSync(portFile, "utf8").trim()),
        "Firefox's Marionette server",
      );
      marionette = await connectMarionette(port);
      const extensionUrl = `moz-extension://${uuid}/`;
      const entryUrl = extensionUrl + "ui/settings.html";
      // BiDi cannot navigate to extension URLs. Open one with Marionette, then let it open the other extension tabs.
      await marionette.run(`
        gBrowser.addTab(arguments[0], {
          inBackground: true,
          triggeringPrincipal: Services.scriptSecurityManager.getSystemPrincipal(),
        });
      `, [entryUrl]);
      await marionette.end();
      marionette.close();
      bidi = new Connection(address + "/session");
      await bidi.call("session.new", { capabilities: {} });

      async function contexts() {
        return (await bidi.call("browsingContext.getTree", { maxDepth: 0 })).contexts;
      }
      const entry = await until(async () => (await contexts()).find((tab) => tab.url === entryUrl), "the extension tab");

      async function run(context, source, ...args) {
        const code = typeof source === "function" ? `(${source})(...${JSON.stringify(args)})` : source;
        const result = await bidi.call("script.evaluate", {
          expression: `(async () => JSON.stringify(await (${code})))()`,
          target: { context },
          awaitPromise: true,
        });
        if (result.type !== "success") throw new Error("a script in the Firefox tab failed");
        return result.result.type === "undefined" ? undefined : JSON.parse(result.result.value);
      }

      async function openContext(url) {
        if (url.startsWith(extensionUrl)) {
          const before = new Set((await contexts()).map((tab) => tab.context));
          await run(entry.context, async (url) => { await browser.tabs.create({ url, active: false }); }, url);
          return until(async () => (await contexts()).find((tab) => tab.url === url && !before.has(tab.context))?.context,
            "the extension tab");
        }
        const { context } = await bidi.call("browsingContext.create", { type: "tab", background: true });
        await bidi.call("browsingContext.navigate", { context, url, wait: "complete" });
        return context;
      }

      const front = ({ context }) => bidi.call("browsingContext.activate", { context });
      return {
        extensionUrl,
        browser: {
          stop,
          front,
          async open(url, behind) {
            if (behind) await front(behind);
            const context = await openContext(url);
            return {
              context,
              close: () => bidi.call("browsingContext.close", { context }),
              run: (source, ...args) => run(context, source, ...args),
            };
          },
        },
      };
    } catch (error) {
      await stop();
      throw error;
    }
  },
});

test("Firefox stops reading the site when access is withdrawn", { skip }, async () => {
  const view = await popup();
  assert.ok((await ask(view, { op: "show" })).site);
  assert.equal(await view.run((origin) => browser.permissions.remove({ origins: [origin] }), sitePermission), true);
  await until(async () => (await ask(view, { op: "show" })).site === null, "the loss of access");
  assert.equal((await ask(view, { op: "fill", item: "secret:home/plain" })).outcome, "refused");
  await view.close();
});

test("Firefox reports a missing native host when pairing", { skip }, async () => {
  uninstallHost();
  const view = await popup();
  await ask(view, { op: "unpair" });
  await view.close();
  const settings = await settingsPage();
  await until(() => settings.run("!document.getElementById('unpaired').hidden"), "the settings page");
  await settings.run("document.getElementById('pair').requestSubmit()");
  await until(
    () => settings.run("document.getElementById('said').textContent.includes('guacara native install')"),
    "the missing-host message",
  );
  await settings.close();
});
