// Unlocking one of this browser's own vaults, in the popup and in the settings page: the password, a permission for a
// server the vault needs, and whatever else the vault asks for. Nothing typed here is kept.

import { drawForm } from "./form.js";

const browser = globalThis.browser ?? globalThis.chrome;

/** The host a permission's pattern is for. */
export const hostOf = (pattern) => pattern.replace(/^\w+:\/\//, "").replace(/\/\*$/, "");

/**
 * Makes `form` unlock the vault `id`; `done` is called once it is open. The form holds `.fields`, `.why` and a button
 * that sends it.
 */
export function unlocking(form, id, done) {
  const at = (name) => form.querySelector(name);
  const button = at("button.main");
  let read;
  let token;
  let needs = [];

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

  form.onsubmit = async (event) => {
    event.preventDefault();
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
  start();
}
