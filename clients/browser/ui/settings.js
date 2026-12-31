// The settings page: this browser's own vaults, and pairing it with the app.

import { drawForm, settingFor } from "./form.js";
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

const ask = (message) => browser.runtime.sendMessage(message);
let providers = [];
let editing;
let read;

const kind = () => providers.find(({ id }) => id === at("kind").value);

function why(text) {
  at("vault-why").textContent = text ?? "";
  at("vault-why").hidden = !text;
}

const drawFields = (values) => {
  read = drawForm(at("fields"), kind()?.settings, { values, secrets: false });
  at("pin").value = "";
  at("pin-row").hidden = !settingFor(kind()?.settings, "machine_id");
};

/** Opens the form for `vault`, or for a new one. */
async function edit(vault) {
  if (!providers.length) {
    const answer = await ask({ op: "providers" });
    if (!answer.providers) return why(answer.error);
    providers = answer.providers;
    at("kind").replaceChildren(...providers.map(({ id, name }) =>
      Object.assign(document.createElement("option"), { value: id, textContent: name })));
  }
  editing = vault;
  if (vault) at("kind").value = vault.provider;
  at("kind").disabled = Boolean(vault);
  at("kind-row").hidden = providers.length < 2;
  at("vault-name").value = vault?.name ?? kind()?.name ?? "";
  drawFields(vault?.settings);
  why("");
  at("vault").hidden = false;
  at("add").hidden = true;
}

function close() {
  at("vault").hidden = true;
  at("add").hidden = false;
}

async function drawVaults() {
  const kept = await ask({ op: "vaults" });
  at("own").replaceChildren(...kept.map((vault) => {
    const item = at("own-vault").content.cloneNode(true).firstElementChild;
    item.querySelector(".name").textContent = vault.name;
    item.querySelector(".change").addEventListener("click", () => edit(vault));
    const drop = item.querySelector(".drop");
    drop.addEventListener("blur", () => { drop.textContent = "Remove"; });
    drop.addEventListener("click", async () => {
      if (drop.textContent === "Remove") {
        drop.textContent = "Remove it?";
        return;
      }
      await ask({ op: "drop", id: vault.id });
      close();
      drawVaults();
    });
    return item;
  }));
}

at("add").addEventListener("click", () => edit());
at("cancel").addEventListener("click", close);
at("kind").addEventListener("change", () => drawFields());
at("vault").addEventListener("submit", async (event) => {
  event.preventDefault();
  why("");
  const settings = read();
  const pin = at("pin").value.trim();
  if (pin && !at("pin-row").hidden) {
    const [address, id] = ["machine_address", "machine_id"].map((use) => settingFor(kind().settings, use));
    try {
      const { join } = await import("../src/far.js");
      settings[id] = await join(settings[address] ?? "", pin);
    } catch (error) {
      return why(error.message);
    }
    // Shown and kept in the form: the PIN is spent, whatever comes next.
    at("fields").querySelector(`[name="${id}"]`).value = settings[id];
    at("pin").value = "";
  }
  const vault = { id: editing?.id, name: at("vault-name").value.trim(), provider: kind().id, settings };
  const answer = await ask({ op: "put", vault });
  if (answer.error) return why(answer.error);
  close();
  drawVaults();
});
at("minutes").value = await ask({ op: "minutes" });
at("minutes").addEventListener("change", () => {
  if (at("minutes").validity.valid) ask({ op: "setMinutes", minutes: Number(at("minutes").value) });
});
drawVaults();
// Another machine lets Chrome's extension in by itself; Firefox gives each profile an address of its own.
const { origin } = globalThis.location;
at("origin").hidden = !origin.startsWith("moz-");
at("origin").querySelector(".from").textContent = origin;

at("name").value = called();
const commands = (await browser.commands?.getAll()) ?? [];
const keys = commands.find((each) => each.name === "fill")?.shortcut;
at("keys").textContent = keys ?? "";
at("keyed").hidden = !keys;
at("unkeyed").hidden = Boolean(keys);
draw();
