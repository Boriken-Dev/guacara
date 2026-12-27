// The popup: what the worker answers, drawn. It asks for nothing secret but a one-time code the person asked to see.

import { stateOf } from "./states.js";

const browser = globalThis.browser ?? globalThis.chrome;
const at = (id) => document.getElementById(id);
const ask = (message) => browser.runtime.sendMessage(message);

const acts = {
  settings: () => browser.runtime.openOptionsPage(),
  again: () => draw(),
  async raise() {
    const answer = await ask({ op: "raise" });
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
    say(login.asks ? "Answer in Guácara." : "");
    const answer = await ask({ op: "fill", item: login.item });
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
    say(login.asks ? "Answer in Guácara." : "");
    const answer = await ask({ op: "code", item: login.item });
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
  const button = at("save");
  button.hidden = !save;
  button.onclick = save ? async () => {
    lock(true);
    say("Answer in Guácara.");
    try {
      const answer = await ask({ op: "save", tab: save });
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

  const locked = answer.outcome === "done" ? (answer.locked_vaults ?? 0) : 0;
  at("locked").hidden = !locked;
  at("locked-text").textContent = locked === 1 ? "1 vault is locked" : `${locked} vaults are locked`;
  at("logins").querySelector(".fill")?.focus();
}

at("settings").addEventListener("click", acts.settings);
at("open-app").addEventListener("click", acts.raise);
draw();
