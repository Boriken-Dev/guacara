// A stand-in for a vault's worker: one provider, whose vault opens with "open-1" and the code 246810, holds a login of
// mail.example.test and one of another site, and is asked as the engine is.
let open = false;
let server;
let next = 0;
const waiting = new Map();
const outside = (message) =>
  new Promise((answer) => (waiting.set(++next, answer), postMessage({ ...message, wants: next })));
const settings = {
  type: "object",
  required: ["account"],
  properties: {
    server: { type: ["string", "null"], title: "Server", "x-order": 2 },
    account: { type: "string", title: "Account", description: "What you sign in with.", "x-order": 1 },
    kept: { type: "string", title: "Kept password", writeOnly: true, "x-sensitive": true },
    device: { type: "string", title: "Device", "x-guacara-use": "installation_id" },
    slow: { type: "boolean", title: "Take it slowly", "x-advanced": true, default: false },
  },
};
const code = { type: "object", required: ["code"], properties: { code: { type: "string", title: "Code" } } };
const locked = { answer: { outcome: "locked" } };

const answers = {
  providers: () => ({ providers: [{ id: "standin", name: "A stand-in", settings }] }),
  open({ settings: given }) {
    if (given.account === "nobody") return { error: "there is no such account" };
    server = given.server;
    return { lock: { state: "locked", takes_secret: true } };
  },
  state: () => ({ lock: { state: open ? "unlocked" : "locked", takes_secret: !open } }),
  async unlock({ secret, input, token }) {
    if (!(await outside({ origin: server }))) return { unlocked: { outcome: "unreachable", why: "no way there" } };
    if (token) {
      open = input.code === "246810";
      return { unlocked: open ? { outcome: "done" } : { outcome: "refused", why: "That is not the code." } };
    }
    if (secret !== "open-1") return { unlocked: { outcome: "refused", why: "That is not the password." } };
    return { unlocked: { outcome: "needs_input", why: "Type the code it sent you.", form: code, token: "t" } };
  },
  async ask({ request }) {
    if (!open) return locked;
    if (request.op === "logins") {
      const logins = [
        { item: "mail", title: "Mail", username: "ana", vault: "mine", matched: "exact" },
        { item: "bank", title: "Bank", vault: "mine", matched: "related", asks: true, saved_for: "bank.example.org" },
      ];
      return { answer: { outcome: "done", logins } };
    }
    if (request.op === "fill" && request.item === "mail") {
      return { answer: { outcome: "done", filled: { username: "ana", password: "own-pass-31" } } };
    }
    const subject = request.op === "fill"
      ? { ask: "fill", title: "Bank", site: request.url, saved_for: ["bank.example.org"], more_hosts: 0 }
      : { ask: "save", site: request.url, username: request.username, vaults: ["mine"], updates: [{ title: "Mail" }] };
    const choice = await outside({ subject });
    if (choice < 0) return { answer: { outcome: "refused", why: "you said no" } };
    const filled = { password: "bank-pass-32" };
    return { answer: { outcome: "done", filled: request.op === "fill" ? filled : undefined, why: String(choice) } };
  },
};

globalThis.onmessage = async ({ data }) => {
  if (data.given) return waiting.get(data.given)(data.answer);
  postMessage({ id: data.id, answer: await answers[data.question.op](data.question) });
};
