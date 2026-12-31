// Unlocking one of this browser's own vaults, in the popup and in the settings page: the password, a permission for a
// server the vault needs, whatever else the vault asks for, and what a new one is made with. Nothing typed here is
// kept.

import { drawForm } from "./form.js";

const browser = globalThis.browser ?? globalThis.chrome;

/** The host a permission's pattern is for. */
export const hostOf = (pattern) => pattern.replace(/^\w+:\/\//, "").replace(/\/\*$/, "");

/**
 * Makes `form` unlock the vault `id`; `done` is called once it is open. The form holds `.fields`, `.why` and a button
 * that sends it. `known` is how the vault said it stands; it is asked when that is not given.
 */
export function unlocking(form, id, done, known) {
  const at = (name) => form.querySelector(name);
  const button = at("button.main");
  let read;
  let token;
  let needs = [];
  /** What the vault offers in place of taking a password: how a new one is made. */
  let first;

  const say = (text) => {
    at(".why").textContent = text ?? "";
    at(".why").hidden = !text;
  };
  const start = () => {
    token = undefined;
    const password = { type: "string", title: "Password", writeOnly: true };
    read = drawForm(at(".fields"), { properties: { password } });
    button.textContent = "Unlock";
  };

  const make = async () => {
    button.disabled = true;
    say("");
    const { acted, error } = await browser.runtime.sendMessage({ op: "act", id, action: first.name, input: read() });
    button.disabled = false;
    if (acted?.outcome !== "done") return say(acted?.why ?? error ?? "That did not work.");
    at(".fields").replaceChildren();
    done();
  };

  form.onsubmit = async (event) => {
    event.preventDefault();
    if (first) return make();
    // Asked first, while the browser still counts this as the person's click.
    if (needs.length && !(await browser.permissions.request({ origins: needs }))) {
      return say("Without that permission this vault cannot be reached.");
    }
    needs = [];
    button.disabled = true;
    say("");
    const typed = read();
    const answer = await browser.runtime.sendMessage(
      token ? { op: "unlock", id, input: typed, token } : { op: "unlock", id, secret: typed.password },
    );
    button.disabled = false;
    const { unlocked } = answer;
    if (unlocked?.outcome === "done") {
      at(".fields").replaceChildren();
      return done();
    }
    if (answer.needs?.length) {
      // What was typed stays, so that the same click goes on once the browser has asked.
      needs = answer.needs;
      button.textContent = "Allow and unlock";
      const hosts = needs.map(hostOf).join(", ");
      return say(`This vault is at ${hosts}. Your browser will ask whether Guácara may reach it.`);
    }
    if (unlocked?.outcome === "needs_input" && unlocked.form) {
      token = unlocked.token;
      read = drawForm(at(".fields"), unlocked.form);
      button.textContent = "Go on";
      at("input")?.focus();
      return say(unlocked.why);
    }
    start();
    at("input")?.focus();
    say(unlocked?.why ?? answer.error ?? "It was not unlocked.");
  };
  const stands = (lock) => {
    // Nothing a person has begun to type is taken away.
    if (button.disabled || token || read().password) return;
    first = lock && !lock.takes_secret && lock.actions?.find((action) => action.form);
    if (!first) return;
    read = drawForm(at(".fields"), first.form);
    button.textContent = first.title ?? "Go on";
  };
  start();
  if (known) stands(known);
  else browser.runtime.sendMessage({ op: "state", id }).then(({ lock }) => stands(lock));
}
