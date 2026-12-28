// The settings page: pairing this browser with the app, and forgetting it.

import { stateOf } from "./states.js";

const browser = globalThis.browser ?? globalThis.chrome;
const at = (id) => document.getElementById(id);

/** "Chrome on Windows", or as much of it as the browser tells. */
function called() {
  const data = navigator.userAgentData;
  const firefox = navigator.userAgent.includes("Firefox/");
  const brand = data?.brands
    .map((each) => each.brand)
    .filter((each) => !/not.?a.?brand/i.test(each))
    .sort((a, b) => (a === "Chromium" ? 1 : 0) - (b === "Chromium" ? 1 : 0))[0];
  const name = firefox ? "Firefox" : (brand ?? "Browser").replace(/^(Google|Microsoft) /, "");
  return data?.platform ? `${name} on ${data.platform}` : name;
}

function say(text) {
  at("said").textContent = text ?? "";
  at("said").hidden = !text;
}

function waiting(on) {
  at("pair").hidden = on;
  at("waiting").hidden = !on;
}

async function draw() {
  const pairing = await browser.runtime.sendMessage({ op: "paired" });
  at("paired").hidden = !pairing;
  at("unpaired").hidden = Boolean(pairing);
  at("paired-name").textContent = pairing?.name ?? "";
  waiting(false);
  at("code").textContent = "";
}

at("pair").addEventListener("submit", (event) => {
  event.preventDefault();
  say("");
  const port = browser.runtime.connect({ name: "pair" });
  at("stop").onclick = () => {
    port.disconnect();
    draw();
  };
  port.onDisconnect.addListener(() => {
    void browser.runtime.lastError;
    draw();
  });
  port.onMessage.addListener(async ({ code, answer }) => {
    if (code) {
      at("code").textContent = code;
      waiting(true);
    }
    if (!answer) return;
    port.disconnect();
    await draw();
    if (answer.outcome === "done") return;
    const state = ["no_host", "not_running"].includes(answer.outcome) ? stateOf(null, answer) : null;
    say(state ? `${state.title}. ${state.text} ${state.code ?? ""}` : (answer.why ?? "It was not paired."));
  });
  port.postMessage({ name: at("name").value.trim() || called() });
});

at("forget").addEventListener("click", async () => {
  await browser.runtime.sendMessage({ op: "unpair" });
  draw();
});

at("name").value = called();
const commands = (await browser.commands?.getAll()) ?? [];
const keys = commands.find((each) => each.name === "fill")?.shortcut;
at("keys").textContent = keys ?? "";
at("keyed").hidden = !keys;
at("unkeyed").hidden = Boolean(keys);
draw();
