// The unseen page that holds the open vaults: the background asks it by message, and it asks the background what only
// that can know.

import { Keeper } from "./keeper.js";
import { start } from "./keeping.js";

const { runtime } = globalThis.browser ?? globalThis.chrome;
const outside = (call) => (...args) => runtime.sendMessage({ to: "background", call, args });

const keeper = new Keeper({
  start,
  outside: { allowed: outside("allowed"), person: outside("person") },
  idle: outside("idle"),
});
const calls = ["ask", "providers", "lock", "forget"];

runtime.onMessage.addListener((message, sender, answer) => {
  const ours = sender.id === runtime.id && sender.url?.startsWith(runtime.getURL("src/"));
  if (message?.to !== "keeper" || !ours || !calls.includes(message.call)) return false;
  Promise.resolve(keeper[message.call](...message.args)).then(answer, () => answer({ error: "that did not work" }));
  return true;
});
