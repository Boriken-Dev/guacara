// The settings page: this browser's own vaults, and pairing it with each Guácara on this computer.

import * as files from "../src/files.js";
import { drawForm, fileSetting, settingFor } from "./form.js";
import { stateOf } from "./states.js";
import { unlocking } from "./unlocking.js";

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
  const kept = Boolean(fileSetting(kind()?.settings));
  at("kept-here").hidden = !kept;
  at("file-row").hidden = !kept || Boolean(editing);
  at("file").value = "";
};

/** Opens the form for `vault`, or for a new one. */
async function edit(vault) {
  if (!providers.length) {
    const answer = await ask({ op: "providers" });
    // Said beside the button: the form is not there yet.
    at("add-why").textContent = answer?.providers ? "" : (answer?.error ?? "That did not work. Try again.");
    at("add-why").hidden = Boolean(answer?.providers);
    if (!answer?.providers) return;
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
  at("first").hidden = true;
  at("vault").hidden = false;
  at("add").hidden = true;
}

/** Gives the person the encrypted file of a vault that is kept here. */
async function saveCopy({ id, name }) {
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([await files.read(id)]));
  link.download = `${name.replace(/[\\/:*?"<>|]/g, "_")}.vault`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000);
}

function close() {
  at("vault").hidden = true;
  at("add").hidden = false;
}

async function drawVaults() {
  const [kept, here] = await Promise.all([ask({ op: "vaults" }), files.names()]);
  at("own").replaceChildren(...kept.map((vault) => {
    const item = at("own-vault").content.cloneNode(true).firstElementChild;
    item.querySelector(".name").textContent = vault.name;
    item.querySelector(".change").addEventListener("click", () => edit(vault));
    const where = item.querySelector(".where");
    const copy = item.querySelector(".copy");
    const only = here.includes(vault.id);
    const calm = only ? "kept only in this browser" : "";
    where.textContent = calm;
    copy.hidden = !only;
    copy.addEventListener("click", () => saveCopy(vault));
    const drop = item.querySelector(".drop");
    drop.addEventListener("blur", () => {
      drop.textContent = "Remove";
      where.textContent = calm;
    });
    drop.addEventListener("click", async () => {
      if (drop.textContent === "Remove") {
        drop.textContent = "Remove it?";
        if (only) where.textContent = "This deletes everything in it, unless you saved a copy.";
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
  const id = editing?.id ?? crypto.randomUUID();
  const file = fileSetting(kind().settings);
  const [chosen] = editing ? [] : at("file").files;
  if (file) {
    settings[file] = id;
    const makes = settingFor(kind().settings, "makes_store");
    if (makes) settings[makes] = true;
    // Asked for so that the browser does not clear it away when the disk is short.
    await navigator.storage.persist();
    if (chosen) await files.write(id, new Uint8Array(await chosen.arrayBuffer()));
  }
  const vault = { id, name: at("vault-name").value.trim(), provider: kind().id, settings };
  const answer = await ask({ op: "put", vault });
  if (answer.error) {
    if (chosen) await files.remove(id);
    return why(answer.error);
  }
  close();
  drawVaults();
  if (editing || answer.lock?.takes_secret || !answer.lock?.actions?.length) return;
  // A new one that has to be made first: its password is chosen here and now.
  at("first").querySelector(".name").textContent = vault.name;
  at("first").hidden = false;
  unlocking(at("first"), id, () => {
    at("first").hidden = true;
    drawVaults();
  }, answer.lock);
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
