// The settings page: this browser's own vaults, and pairing it with each Guácara on this computer.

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

/** The pairing that waits for the person, if one does. */
let pairing = null;

function wait(port) {
  pairing = port;
  at("code").textContent = "";
  at("waiting").hidden = true;
}

function line({ name, says, label, act }) {
  const item = at("app").content.cloneNode(true).firstElementChild;
  item.querySelector(".name").textContent = name;
  item.querySelector(".muted").textContent = says;
  const button = item.querySelector("button");
  button.textContent = label;
  button.setAttribute("aria-label", `${label} ${name}`);
  button.addEventListener("click", act);
  return item;
}

async function drawApps() {
  const paired = await ask({ op: "apps" });
  at("apps").replaceChildren(...paired.map(({ app, name }) => line({
    name,
    says: "paired",
    label: "Forget",
    async act() {
      await ask({ op: "unpair", app });
      say("To end its access as well, take this browser out of the list in that app's settings.");
      drawApps();
      lookAround();
    },
  })));
}

/** What runs beside what is paired, drawn again only when it changed: a button under a pointer stays. */
let drawn = "";
async function lookAround() {
  const { outcome, why: reason, found } = await ask({ op: "found" });
  const now = JSON.stringify([outcome, found]);
  if (now === drawn) return;
  drawn = now;
  at("running").replaceChildren(...found.map(({ app, name }) =>
    line({ name, says: "running", label: "Pair", act: () => pair(app) })));
  if (outcome === "no_host") {
    const { title, text, code } = stateOf(null, { outcome, why: reason });
    say(`${title}. ${text} ${code}`);
  }
}

function pair(app) {
  if (pairing) return;
  say("");
  const port = browser.runtime.connect({ name: "pair" });
  wait(port);
  const end = () => {
    if (pairing !== port) return;
    wait(null);
    drawApps();
    lookAround();
  };
  at("stop").onclick = () => {
    port.disconnect();
    end();
  };
  port.onDisconnect.addListener(() => {
    void browser.runtime.lastError;
    end();
  });
  port.onMessage.addListener(({ code, answer }) => {
    if (code) {
      at("code").textContent = code;
      at("waiting").hidden = false;
    }
    if (!answer) return;
    port.disconnect();
    end();
    if (answer.outcome !== "done") say(answer.why ?? "It was not paired.");
  });
  port.postMessage({ app, name: at("name").value.trim() || called() });
}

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
drawApps();
lookAround();
// One that is started while the page is in front appears in it.
setInterval(() => document.visibilityState === "visible" && lookAround(), 3000);
