// The extension's worker: the only part that talks to the app and to this browser's own vaults, and that reads the
// tab's address. The popup and the settings page ask it by message; a web page and its scripts cannot.

import { fillTab, frontTab, lookAt, saveTab } from "./filling.js";
import { fromKeeper, keeping } from "./keeping.js";
import { Link, not } from "./link.js";
import * as own from "./own.js";
import { forget, identity, keep, newKey } from "./pairing.js";
import { Sources } from "./sources.js";

const browser = globalThis.browser ?? globalThis.chrome;
const link = new Link(browser.runtime, identity);

/** The servers each vault asked for that this browser may not reach yet. */
const wanted = new Map();
/** The popups that are open, the newest last: whoever is there is asked. */
const people = [];
let questions = 0;

const outside = {
  async allowed(origin, id) {
    const { protocol, hostname } = new URL(origin);
    // A browser's permission is for a host, whatever its port.
    const pattern = `${protocol}//${hostname}/*`;
    if (await browser.permissions.contains({ origins: [pattern] })) return true;
    if (!wanted.has(id)) wanted.set(id, new Set());
    wanted.get(id).add(pattern);
    return false;
  },
  /** The choice of the person at the popup: -1 is a no, -2 that nobody was there or answered. */
  person(subject) {
    const port = people.at(-1);
    if (!port) return Promise.resolve(-2);
    const id = ++questions;
    return new Promise((choice) => {
      port.onDisconnect.addListener(() => choice(-2));
      port.onMessage.addListener((answer) => answer.id === id && choice(answer.choice));
      port.postMessage({ id, subject });
    });
  },
  idle: () => own.minutes(),
};
const keeper = keeping(browser, outside);
const sources = new Sources({
  app: link,
  paired: async () => Boolean(await identity()),
  async vaults() {
    const vaults = await own.vaults();
    const installation = vaults.length ? await own.installation() : null;
    return vaults.map((vault) => ({ ...vault, installation }));
  },
  keeper,
});

/** Asks a vault of this browser's own, and says which servers it could not reach for want of a permission. */
async function askOwn(id, question) {
  const vault = (await own.vaults()).find((each) => each.id === id);
  if (!vault) return { error: "This vault is no longer in this browser." };
  wanted.delete(id);
  const answer = await keeper.ask({ ...vault, installation: await own.installation() }, question);
  return { ...answer, needs: [...(wanted.get(id) ?? [])] };
}

/** What the popup draws first: the site, and the logins for it or why there are none. */
async function show(inspect = false) {
  const tab = await frontTab(browser);
  const [answer, page] = await Promise.all([
    sources.logins(tab.site),
    inspect ? lookAt(browser, tab, true).catch(() => null) : null,
  ]);
  return { site: tab.site, answer, save: page?.frame ? tab : null };
}

/** The one-time code of a login of this site, for the popup to show and copy. */
async function code(item, from) {
  const tab = await frontTab(browser);
  if (!tab.site) return not("refused", "Only a web page has logins.");
  const answer = await sources.of(from).ask({ op: "fill", url: tab.site, item, want: ["code"] });
  if (answer.outcome !== "done") return not(answer.outcome, answer.why);
  return { outcome: "done", code: answer.filled?.code, endsIn: answer.filled?.code_ends_in };
}

/** Says on the button how a filling or a saving ended that no popup is there to show. */
function mark(answer, undone = "not filled") {
  const good = answer.outcome === "done";
  browser.action.setBadgeBackgroundColor({ color: good ? "#2f5d8a" : "#a33" });
  browser.action.setBadgeText({ text: good ? "\u2713" : "!" });
  browser.action.setTitle({ title: good ? "Guácara" : `Guácara: ${answer.why ?? undone}` });
  setTimeout(() => {
    browser.action.setBadgeText({ text: "" });
    browser.action.setTitle({ title: "Guácara" });
  }, 6000);
}

const asked = {
  show: () => show(true),
  async save({ tab, from }) {
    const answer = await saveTab(browser, sources.of(from), tab);
    mark(answer, "not saved");
    return answer;
  },
  code: ({ item, from }) => code(item, from),
  raise: () => link.ask({ op: "show" }),
  async fill({ item, from }) {
    const answer = await fillTab(browser, sources.of(from), item);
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
  providers: () => keeper.providers(),
  vaults: () => own.vaults(),
  /** Sets a vault up and keeps it only when its provider takes the settings. */
  async put({ vault }) {
    const id = vault.id ?? crypto.randomUUID();
    const before = (await own.vaults()).find((each) => each.id === id);
    await keeper.forget(id);
    await own.put({ ...vault, id });
    const answer = await askOwn(id, { op: "state" });
    if (answer.error) await (before ? own.put(before) : own.drop(id));
    return { ...answer, id };
  },
  async drop({ id }) {
    await keeper.forget(id);
    await own.drop(id);
    return null;
  },
  unlock: ({ id, secret, input, token }) => askOwn(id, { op: "unlock", secret, input, token }),
  lock: ({ id }) => askOwn(id, { op: "lock" }),
  minutes: () => own.minutes(),
  async setMinutes({ minutes }) {
    await own.setMinutes(minutes);
    return null;
  },
};

// The extension's own pages only: a content script's messages carry the page's address.
const isOurs = (sender) =>
  sender.id === browser.runtime.id && (sender.url ?? "").startsWith(browser.runtime.getURL("ui/"));

browser.runtime.onMessage.addListener((message, sender, answer) => {
  if (fromKeeper(browser, message, sender) && Object.hasOwn(outside, message.call)) {
    outside[message.call](...message.args).then(answer);
    return true;
  }
  if (!isOurs(sender) || !Object.hasOwn(asked, message?.op)) return false;
  asked[message.op](message).then(answer, () => answer(not("failed", "That did not work.")));
  return true;
});

// A pairing lasts as long as the settings page holds this open: closing the page withdraws the question in the app.
browser.runtime.onConnect.addListener((port) => {
  if (port.name === "person" && isOurs(port.sender)) {
    people.push(port);
    port.onDisconnect.addListener(() => people.splice(people.indexOf(port), 1));
    return;
  }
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
  const [only, ...others] = plain;
  if (answer.outcome === "done" && only && !others.length) {
    mark(await fillTab(browser, sources.of(only.from), only.item));
  }
  else await browser.action.openPopup?.().catch(() => mark(not("nothing", "open it to choose a login")));
});
