// Filling the tab in front: which frame has the fields, what the app is asked for, and the values handed to that frame.

import { not } from "./link.js";

/** The origin of an address the app can be asked about, else null: only a web page has logins. */
export function siteOf(address) {
  try {
    const url = new URL(address);
    return url.protocol === "https:" || url.protocol === "http:" ? url.origin : null;
  } catch {
    return null;
  }
}

/** The tab in front, as the browser reports it. Its address is there only after the person's click (`activeTab`). */
export async function frontTab(browser) {
  const [tab] = await browser.tabs.query({ active: true, lastFocusedWindow: true });
  return tab ? { id: tab.id, site: siteOf(tab.url ?? "") } : { id: null, site: null };
}

/**
 * The frame to fill: the page itself, else a frame of the page's own origin. A frame of any other origin is never
 * chosen, whatever it holds.
 */
export function chooseFrame(results, site, saving = false) {
  const own = results
    .filter(({ result }) => result && result.origin === site)
    .sort((a, b) => (a.frameId === 0 ? -1 : 0) - (b.frameId === 0 ? -1 : 0));
  const best = (name) => own.find(({ result }) => result.has.includes(name));
  const frame = saving ? own.find(({ result }) => result.typed) : best("password") ?? best("code") ?? best("username");
  return { frame, choosing: own.some(({ result }) => result.choosing) };
}

const target = (tabId, frame) =>
  // The document itself where the browser can name it, so that a page loaded meanwhile is another one.
  frame.documentId ? { tabId, documentIds: [frame.documentId] } : { tabId, frameIds: [frame.frameId] };

/** Which fields of the tab can be filled. */
export async function lookAt(browser, tab, saving = false) {
  if (!tab.site) return { frame: undefined, choosing: false };
  const everywhere = { tabId: tab.id, allFrames: true };
  await browser.scripting.executeScript({ target: everywhere, files: ["src/page.js"] });
  const results = await browser.scripting.executeScript({
    target: everywhere,
    func: () => globalThis.guacaraPage?.look(),
  });
  return chooseFrame(results, tab.site, saving);
}

const changed = () => not("refused", "The page has changed since you asked.");

// The app takes 1,024 characters, at most two code units each. A much longer value would end the native host.
const MOST_UNITS = 2048;

async function stillThere(browser, tab) {
  const now = await browser.tabs.get(tab.id).catch(() => null);
  return now && siteOf(now.url ?? "") === tab.site;
}

/** Takes a login to the app after a Save click. Only the outcome comes back to the popup. */
export async function saveTab(browser, link, expected) {
  const tab = await frontTab(browser);
  if (!tab.site || tab.id !== expected?.id || tab.site !== expected.site) return changed();
  let values;
  try {
    const { frame } = await lookAt(browser, tab, true);
    if (!(await stillThere(browser, tab))) return changed();
    if (!frame) return not("nothing", "There is no password typed on this page.");
    const [{ result }] = await browser.scripting.executeScript({
      target: target(tab.id, frame),
      func: (origin) => globalThis.guacaraPage?.save(origin),
      args: [tab.site],
    });
    if (!result?.password || !(await stillThere(browser, tab))) return changed();
    values = result;
  } catch {
    return changed();
  }
  const { username, password } = values;
  if (password.length > MOST_UNITS || (username?.length ?? 0) > MOST_UNITS) {
    return not("refused", "The user name or the password is too long to be saved.");
  }
  const { outcome, why } = await link.ask({ op: "save", url: tab.site, username, password });
  return { outcome, why };
}

/** Fills `item` into the tab in front. The answer names what was filled and holds no value. */
export async function fillTab(browser, link, item) {
  const tab = await frontTab(browser);
  if (!tab.site) return not("refused", "Only web pages can be filled.");
  let page;
  try {
    page = await lookAt(browser, tab);
  } catch {
    return not("refused", "The browser does not let this page be filled.");
  }
  if (!page.frame) {
    return page.choosing
      ? not("nothing", "This page asks for a new password, which is not filled from a saved login.")
      : not("nothing", "This page has no field to sign in with that can be seen.");
  }
  const answer = await link.ask({ op: "fill", url: tab.site, item, want: page.frame.result.has });
  if (answer.outcome !== "done" || !answer.filled) return not(answer.outcome, answer.why);
  // The person may have taken a while in the app, and the tab may show something else by now.
  if (!(await stillThere(browser, tab))) return changed();
  const { username, password, code } = answer.filled;
  try {
    const [{ result }] = await browser.scripting.executeScript({
      target: target(tab.id, page.frame),
      func: (origin, values) => globalThis.guacaraPage.fill(origin, values),
      args: [tab.site, { username: username ?? null, password: password ?? null, code: code ?? null }],
    });
    if (result?.filled.length) return { outcome: "done", filled: result.filled };
    return result?.covered
      ? not("nothing", "Something on the page covers its fields, so they were not filled.")
      : not("nothing", "The page has changed since you asked.");
  } catch {
    return not("refused", "The page has changed since you asked.");
  }
}
