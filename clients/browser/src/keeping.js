// Where the open vaults live. Chrome ends the extension's worker when it is idle, so there they are in a page nobody
// sees; where the background is a page itself, they are in it.

import { Keeper } from "./keeper.js";

const PAGE = "src/keeper.html";

/** A vault's worker, from a page of the extension's own. */
export const start = () => new Worker(new URL("./vault-worker.js", import.meta.url), { type: "module" });

/** The keeper, near or behind the unseen page. `outside` is what `Keeper` takes, and `idle()` the minutes. */
export function keeping(browser, outside) {
  if (!browser.offscreen) {
    const keeper = new Keeper({ start, outside, idle: outside.idle });
    // Firefox ends a background page that did nothing for half a minute, and every open vault with it. A call to the
    // browser counts as doing something.
    setInterval(() => keeper.inUse && browser.runtime.getPlatformInfo(), 5000);
    return keeper;
  }

  let making = null;
  const there = async () => {
    if (await browser.offscreen.hasDocument()) return;
    making ??= browser.offscreen
      .createDocument({ url: PAGE, reasons: ["WORKERS"], justification: "Open vaults, each in a worker of its own." })
      .finally(() => (making = null));
    await making;
  };
  const call = (name) => async (...args) => {
    await there();
    return browser.runtime.sendMessage({ to: "keeper", call: name, args });
  };
  return { ask: call("ask"), providers: call("providers"), lock: call("lock"), forget: call("forget") };
}

/** Whether a message is the unseen page's. */
export const fromKeeper = (browser, message, sender) =>
  message?.to === "background" && sender.id === browser.runtime.id && sender.url === browser.runtime.getURL(PAGE);
