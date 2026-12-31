// The worker of one vault: its engine, and the questions passed in and out. Ending the worker forgets the vault.

import * as glue from "../engine/guacara_web.js";
import { around, start } from "./engine.js";
import { carrying } from "./far.js";
import * as files from "./files.js";

let next = 0;
const waiting = new Map();

/** Asks what only the page around this worker knows. */
const outside = (message) =>
  new Promise((answer) => {
    waiting.set(++next, answer);
    postMessage({ ...message, wants: next });
  });

const engine = start(glue, new URL("../engine/guacara_web_bg.wasm", import.meta.url), {
  ...around((origin) => outside({ origin }), { far: carrying(), files }),
  person: (subject) => outside({ subject }),
});

globalThis.onmessage = async ({ data }) => {
  if (data.given) {
    waiting.get(data.given)?.(data.answer);
    waiting.delete(data.given);
    return;
  }
  let answer;
  try {
    answer = await (await engine)(data.question);
  } catch {
    answer = { error: "the vault's engine has stopped" };
  }
  postMessage({ id: data.id, answer });
};
