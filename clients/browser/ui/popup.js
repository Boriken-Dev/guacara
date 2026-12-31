// The popup: what the worker answers, drawn; the way to unlock this browser's own vaults; and the questions they have.

import { APP } from "../src/sources.js";
import { questionOf, stateOf } from "./states.js";
import { unlocking } from "./unlocking.js";

const browser = globalThis.browser ?? globalThis.chrome;
const at = (id) => document.getElementById(id);
const ask = (message) => browser.runtime.sendMessage(message);

/** The app whose vaults are locked, for the button that shows it. */
let raises;
const acts = {
  settings: () => browser.runtime.openOptionsPage(),
  again: () => draw(),
  async raise() {
    const answer = await ask({ op: "raise", from: raises });
    say(answer.outcome === "done" ? "Guácara has shown a notice: choose it to open the window." : answer.why);
  },
};

function say(text) {
  at("said").textContent = text ?? "";
  at("said").hidden = !text;
}

async function copy(text, button) {
  await navigator.clipboard.writeText(text);
  const label = button.textContent;
  button.textContent = "Copied";
  setTimeout(() => (button.textContent = label), 1500);
}

const people = browser.runtime.connect({ name: "person" });
let asking = null;
people.onMessage.addListener(({ id, subject }) => {
  const question = questionOf(subject);
  // One at a time: a question that comes while another is there is not one the person can tell apart from it.
  if (!question || asking) return people.postMessage({ id, choice: -1 });
  asking = id;
  at("question-title").textContent = question.title;
  at("question-text").textContent = question.text;
  at("choices").replaceChildren(...question.choices.map(({ label, choice }) => {
    const button = Object.assign(document.createElement("button"), { textContent: label });
    button.addEventListener("click", () => {
      at("question").hidden = true;
      asking = null;
      people.postMessage({ id, choice });
    });
    return button;
  }));
  say("");
  at("question").hidden = false;
  // The last one is always the no.
  at("choices").lastElementChild.focus();
});

/** Where a login is asked for: in the app's own window, or in this popup. */
const answerThere = (from) => (from.startsWith(APP) ? "Answer in Guácara." : "");

function ownVault({ id, name }) {
  const item = at("vault").content.cloneNode(true).firstElementChild;
  item.querySelector(".name").textContent = name;
  unlocking(item.querySelector("form"), id, draw);
  item.addEventListener("toggle", () => item.open && item.querySelector("input")?.focus());
  return item;
}

function row(login) {
  const item = at("login").content.cloneNode(true).firstElementChild;
  const part = (name) => item.querySelector(`.${name}`);
  part("title").textContent = login.title;
  part("user").textContent = login.username ?? "";
  part("vault").textContent = login.vault;
  part("fill").setAttribute("aria-label", `Fill ${login.title}`);
  if (login.saved_for) part("other").textContent = `Saved for ${login.saved_for}. Guácara will ask you first.`;
  else if (login.asks) part("other").textContent = "This page is not encrypted. Guácara will ask you first.";

  part("fill").addEventListener("click", async () => {
    lock(true);
    say(login.asks ? answerThere(login.from) : "");
    const answer = await ask({ op: "fill", item: login.item, from: login.from });
    lock(false);
    if (answer.outcome === "done") window.close();
    else say(answer.why ?? "It was not filled.");
  });

  part("more").hidden = !login.username && !login.has_code;
  part("copy").hidden = !login.username;
  part("copy").addEventListener("click", () => copy(login.username, part("copy")));

  part("code").hidden = !login.has_code;
  part("code").addEventListener("click", async () => {
    lock(true);
    say(login.asks ? answerThere(login.from) : "");
    const answer = await ask({ op: "code", item: login.item, from: login.from });
    lock(false);
    if (answer.outcome !== "done" || !answer.code) return say(answer.why ?? "There is no code.");
    const digits = part("digits");
    digits.textContent = answer.code;
    digits.hidden = false;
    setTimeout(() => {
      digits.textContent = "";
      digits.hidden = true;
    }, (answer.endsIn ?? 30) * 1000);
    await copy(answer.code, part("code"));
  });
  return item;
}

function lock(busy) {
  at("save").disabled = busy;
  for (const button of at("logins").querySelectorAll("button")) button.disabled = busy;
}

async function draw() {
  say("");
  const { site, answer, save } = await ask({ op: "show" });
  at("site").textContent = site ? new URL(site).host : "";
  raises = answer.raises;
  const button = at("save");
  const to = at("save-to");
  const places = answer.saves ?? [];
  at("save-row").hidden = !save || !places.length;
  to.hidden = places.length < 2;
  to.replaceChildren(...places.map(({ id, name }) =>
    Object.assign(document.createElement("option"), { value: id, textContent: name })));
  button.onclick = save ? async () => {
    lock(true);
    say(answerThere(to.value));
    try {
      const answer = await ask({ op: "save", tab: save, from: to.value });
      say(answer.outcome === "done" ? "Login saved." : answer.why ?? "The login was not saved.");
    } finally {
      lock(false);
    }
  } : null;
  const logins = answer.logins ?? [];
  at("logins").replaceChildren(...(answer.outcome === "done" ? logins : []).map(row));

  const state = stateOf(site, answer);
  at("state").hidden = !state;
  if (state) {
    at("state-title").textContent = state.title;
    at("state-text").textContent = state.text;
    at("state-code").textContent = state.code ?? "";
    at("state-code").hidden = !state.code;
    at("state-act").hidden = !state.act;
    at("state-act").textContent = state.label ?? "";
    at("state-act").onclick = acts[state.act];
  }

  const own = answer.locked ?? [];
  at("own").replaceChildren(...own.map(ownVault));
  // With nothing else to do here, the one vault is ready to be unlocked.
  if (own.length === 1 && !logins.length) at("own").firstElementChild.open = true;

  const opened = (answer.saves ?? []).filter(({ id }) => !id.startsWith(APP));
  at("lock").hidden = !opened.length;
  at("lock").onclick = async () => {
    await Promise.all(opened.map(({ id }) => ask({ op: "lock", id })));
    draw();
  };

  // An app that is closed is worth a word only beside vaults that answer.
  const [trouble] = answer.outcome === "done" ? (answer.troubles ?? []) : [];
  if (trouble) say(`${trouble.name}: ${trouble.why ?? "it did not answer"}`);

  const locked = answer.outcome === "done" ? (answer.locked_vaults ?? 0) : 0;
  at("locked").hidden = !locked;
  at("locked-text").textContent = locked === 1 ? "1 vault is locked" : `${locked} vaults are locked`;
  at("logins").querySelector(".fill")?.focus();
}

/** Says that a Guácara this browser is not paired with runs here, until the person passes on it. */
async function lookAround() {
  const { found } = await ask({ op: "found" });
  const next = found.find((each) => !each.passed);
  at("found").hidden = !next;
  if (!next) return;
  at("found-name").textContent = next.name;
  at("found-pass").onclick = async () => {
    await ask({ op: "pass", app: next.app });
    lookAround();
  };
}

at("found-pair").addEventListener("click", acts.settings);
at("settings").addEventListener("click", acts.settings);
at("open-app").addEventListener("click", acts.raise);
draw();
lookAround();
