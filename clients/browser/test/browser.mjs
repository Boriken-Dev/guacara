// An installed Chrome, Chromium or Edge for the tests, headless and with a profile of its own that is removed after.
// Its DevTools protocol is reached over Node's own WebSocket. `GUACARA_BROWSER` names the program.
import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const places = {
  win32: [
    "C:/Program Files/Google/Chrome/Application/chrome.exe",
    "C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe",
  ],
  darwin: [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    "/Applications/Chromium.app/Contents/MacOS/Chromium",
    "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
  ],
  linux: ["/usr/bin/chromium-browser", "/usr/bin/chromium", "/usr/bin/google-chrome", "/usr/bin/microsoft-edge"],
};

/** The browser to run, or undefined where none is installed. */
export const program = process.env.GUACARA_BROWSER || (places[process.platform] ?? []).find((path) => existsSync(path));

/** Why a test that needs a browser is not run here, or false. */
export const skip = program ? false : "no Chrome, Chromium or Edge is installed: name one in GUACARA_BROWSER";

/** Waits until `look` gives something, and gives that. */
export async function until(look, what = "it", ms = 20_000) {
  const end = Date.now() + ms;
  for (;;) {
    const found = await look();
    if (found) return found;
    if (Date.now() > end) throw new Error(`${what} did not happen in ${ms} ms`);
    await sleep(50);
  }
}

/** A browser protocol connection over a WebSocket. */
export class Connection {
  #socket;
  #waiting = new Map();
  #next = 1;
  #open;
  events = [];

  constructor(url) {
    this.#socket = new WebSocket(url);
    this.#open = new Promise((resolve, reject) => {
      this.#socket.onopen = resolve;
      this.#socket.onerror = () => reject(new Error(`${url} did not open`));
    });
    this.#socket.onclose = () => {
      for (const { reject } of this.#waiting.values()) reject(new Error("the target closed"));
      this.#waiting.clear();
    };
    this.#socket.onmessage = ({ data }) => {
      const message = JSON.parse(data);
      if (!message.id) return this.events.push(message);
      const waiting = this.#waiting.get(message.id);
      this.#waiting.delete(message.id);
      if (message.error) waiting?.reject(new Error(message.error.message ?? message.message ?? message.error));
      else waiting?.resolve(message.result);
    };
  }

  async call(method, params = {}) {
    await this.#open;
    const id = this.#next++;
    return new Promise((resolve, reject) => {
      this.#waiting.set(id, { resolve, reject });
      this.#socket.send(JSON.stringify({ id, method, params }));
    });
  }

  close() {
    this.#socket.close();
  }
}

/** One Chromium target. */
export class Session extends Connection {
  /** Runs `source` (text, or a function with its arguments) in the page and gives what it answers. */
  async run(source, ...args) {
    const expression = typeof source === "function" ? `(${source})(...${JSON.stringify(args)})` : source;
    const reply = await this.call("Runtime.evaluate", {
      expression,
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    const failed = reply.exceptionDetails;
    if (failed) throw new Error(failed.exception?.description ?? failed.text);
    return reply.result.value;
  }
}

/**
 * Starts the browser with more `flags`; `profile` is its folder, `stop` ends it and removes that. `load` installs the
 * extension in a folder: Chrome takes one from its pipe only, no longer from its command line.
 */
/** Where no app is: a person's own is not looked for, though their browser knows the way to it. */
const nobody = () => ({ GUACARA_LINK: process.platform === "win32" ? `pipe:guacara-nobody-${process.pid}` : "unix:/nobody/door" });

export async function launch(
  flags = [],
  profile = mkdtempSync(join(tmpdir(), "guacara-browser-")),
  env = { ...process.env, ...nobody() },
) {
  const child = spawn(
    program,
    [
      "--headless=new",
      `--user-data-dir=${profile}`,
      "--remote-debugging-port=0",
      "--remote-debugging-pipe",
      "--enable-unsafe-extension-debugging",
      "--no-first-run",
      "--no-default-browser-check",
      // The tests work in tabs behind another, whose process a busy computer would hardly run.
      "--disable-renderer-backgrounding",
      "--mute-audio",
      "--disable-sync",
      "--disable-background-networking",
      "--disable-component-update",
      "--password-store=basic",
      "--use-mock-keychain",
      ...flags,
      "about:blank",
    ],
    { env, stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"] },
  );
  const ended = new Promise((resolve) => child.once("exit", resolve));
  const [, , , to, from] = child.stdio;
  to.on("error", () => {});
  const load = (path) =>
    new Promise((done, fail) => {
      let read = "";
      from.setEncoding("utf8").on("data", (text) => {
        read += text;
        if (!read.includes("\0")) return;
        const { error } = JSON.parse(read.split("\0")[0]);
        if (error) fail(new Error(error.message));
        else done();
      });
      child.once("exit", () => fail(new Error("the browser ended")));
      to.write(`${JSON.stringify({ id: 1, method: "Extensions.loadUnpacked", params: { path } })}\0`);
    });
  const file = join(profile, "DevToolsActivePort");
  const stop = async () => {
    child.kill();
    await ended;
    // Its helper processes let go of the profile a moment after it.
    rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 250 });
  };
  try {
    const [port] = await until(
      () => existsSync(file) && readFileSync(file, "utf8").includes("\n") && readFileSync(file, "utf8").split("\n"),
      "the browser's start",
    );
    const http = async (path, method = "GET") => (await fetch(`http://127.0.0.1:${port}/json/${path}`, { method })).json();
    const front = (session) => fetch(`http://127.0.0.1:${port}/json/activate/${session.id}`).then((each) => each.text());
    return {
      profile,
      stop,
      load,
      targets: () => http("list"),
      /** Puts the tab of `session` in front. */
      front,
      /** A new tab on `url`, with `behind` brought back to the front before loading if given. */
      async open(url, behind) {
        const target = await http(`new?${encodeURIComponent(behind ? "about:blank" : url)}`, "PUT");
        const session = new Session(target.webSocketDebuggerUrl);
        await session.call("Page.enable");
        await session.call("Runtime.enable");
        session.id = target.id;
        if (behind) {
          await front(behind);
          await session.call("Page.navigate", { url });
        }
        return session;
      },
    };
  } catch (error) {
    await stop();
    throw error;
  }
}
