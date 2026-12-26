// The extension's worker: the only part that talks to the app and reads the tab's address. The popup and the settings
// page ask it by message; a web page and its scripts cannot.

import { fillTab, frontTab } from "./filling.js";
import { Link, not } from "./link.js";
import { forget, identity, keep, newKey } from "./pairing.js";

const browser = globalThis.browser ?? globalThis.chrome;
const link = new Link(browser.runtime, identity);

/** What the popup draws first: the site, and the logins for it or why there are none. */
async function show() {
  const tab = await frontTab(browser);
  const answer = tab.site ? await link.ask({ op: "logins", url: tab.site }) : await link.ask({ op: "status" });
  return { site: tab.site, answer };
}

/** The one-time code of a login of this site, for the popup to show and copy. */
async function code(item) {
  const tab = await frontTab(browser);
  if (!tab.site) return not("refused", "Only a web page has logins.");
  const answer = await link.ask({ op: "fill", url: tab.site, item, want: ["code"] });
  if (answer.outcome !== "done") return not(answer.outcome, answer.why);
  return { outcome: "done", code: answer.filled?.code, endsIn: answer.filled?.code_ends_in };
}

/** Says on the button how a filling ended that no popup is there to show. */
function mark(answer) {
  const good = answer.outcome === "done";
  browser.action.setBadgeBackgroundColor({ color: good ? "#2f5d8a" : "#a33" });
  browser.action.setBadgeText({ text: good ? "\u2713" : "!" });
  browser.action.setTitle({ title: good ? "Guácara" : `Guácara: ${answer.why ?? "not filled"}` });
  setTimeout(() => {
    browser.action.setBadgeText({ text: "" });
    browser.action.setTitle({ title: "Guácara" });
  }, 6000);
}

const asked = {
  show,
  code: ({ item }) => code(item),
  raise: () => link.ask({ op: "show" }),
  async fill({ item }) {
    const answer = await fillTab(browser, link, item);
    mark(answer);
    return answer;
  },
  async paired() {
    const kept = await identity();
    return kept ? { name: kept.name } : null;
  },
  async unpair() {
    link.close();
    await forget();
    return null;
  },
};

// The extension's own pages only: a content script's messages carry the page's address.
const isOurs = (sender) =>
  sender.id === browser.runtime.id && (sender.url ?? "").startsWith(browser.runtime.getURL("ui/"));

browser.runtime.onMessage.addListener((message, sender, answer) => {
  if (!isOurs(sender) || !Object.hasOwn(asked, message?.op)) return false;
  asked[message.op](message).then(answer, () => answer(not("failed", "That did not work.")));
  return true;
});

// A pairing lasts as long as the settings page holds this open: closing the page withdraws the question in the app.
browser.runtime.onConnect.addListener((port) => {
  if (port.name !== "pair" || !isOurs(port.sender)) return port.disconnect();
  let gone = false;
  port.onDisconnect.addListener(() => {
    gone = true;
    link.close();
  });
  port.onMessage.addListener(async ({ name }) => {
    const key = newKey();
    const answer = await link.pair({ key, name }, (shown) => !gone && port.postMessage({ code: shown }));
    if (answer.outcome === "done" && answer.app) await keep({ key, app: answer.app, name });
    if (!gone) port.postMessage({ answer: { outcome: answer.outcome, why: answer.why } });
  });
});

// The shortcut fills only where there is nothing to choose; otherwise it opens the popup to choose in.
browser.commands.onCommand.addListener(async (command) => {
  if (command !== "fill") return;
  const { answer } = await show();
  const plain = (answer.logins ?? []).filter((login) => login.matched === "exact" && !login.asks);
  if (answer.outcome === "done" && plain.length === 1) mark(await fillTab(browser, link, plain[0].item));
  else await browser.action.openPopup?.().catch(() => mark(not("nothing", "open it to choose a login")));
});
