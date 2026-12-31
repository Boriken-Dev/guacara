// GUACARA_FIREFOX names Firefox and GUACARA_BUILT names the folder with guacara and examples/browser_link.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { join } from "node:path";
import { test } from "node:test";

import { build } from "../tools/build.mjs";
import { until } from "./browser.mjs";
import { firefox, homeIn, launchFirefox } from "./firefox.mjs";
import { built, exercise, siteHost, sitePermission, windows } from "./whole.mjs";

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
    homeIn(folder, env);
    execFileSync(join(built, "guacara"), ["native", "install", "--browser", "firefox"], { env });
    uninstallHost = () => execFileSync(join(built, "guacara"), ["native", "uninstall", "--browser", "firefox"], { env });
    return launchFirefox({ profile, extension, env, host: siteHost });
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

test("Firefox reports a missing native host in the settings", { skip }, async () => {
  uninstallHost();
  // One that runs already goes on until nothing has asked it for a minute: this build's is ended here.
  execFileSync("pkill", ["-f", `^${built}/guacara .*dev.boriken.guacara`]);
  const view = await popup();
  for (const { app } of await ask(view, { op: "apps" })) await ask(view, { op: "unpair", app });
  await view.close();
  const settings = await settingsPage();
  await until(
    () => settings.run("document.getElementById('said').textContent.includes('guacara native install')"),
    "the missing-host message",
  );
  await settings.close();
});
