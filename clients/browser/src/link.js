// The link to one app: one native host at a time, opened when something is asked and let go of when nothing is.

export const HOST = "dev.boriken.guacara";

/** An answer the extension gives itself, in the app's own form. */
export const not = (outcome, why) => ({ outcome, why });

const usable = (answer) => answer.outcome === "done" || answer.outcome === "locked";

export class Link {
  #runtime;
  #identity;
  #idle;
  #port = null;
  #opening = null;
  #timer = null;
  #next = 1;
  #waiting = new Map();

  /**
   * `identity()` gives `{key, app}` once this browser is paired with the app, else null: it is asked for at each
   * opening and never kept here. `idle` is how long an unused native host is kept.
   */
  constructor(runtime, identity, { idle = 60_000 } = {}) {
    this.#runtime = runtime;
    this.#identity = identity;
    this.#idle = idle;
  }

  /** Asks the app, opening the link first where it is not open. Always an answer, never a rejection. */
  async ask(request) {
    const kept = this.#opening !== null;
    const answer = await this.#ask(request);
    // The native host outlives an app that was closed and started again: a link kept from before is tried anew once.
    return kept && answer.outcome === "not_running" ? this.#ask(request) : answer;
  }

  async #ask(request) {
    const opened = await this.#open();
    if (!usable(opened)) return opened;
    const answer = await this.#send({ ask: request });
    if (answer.outcome === "not_running") this.close();
    return answer;
  }

  /** Which apps run now, paired or not: an answer with `found`, each `{app, name}`. */
  find() {
    return this.#send({ find: {} });
  }

  /** Asks the person to pair this browser with `app`. `code` is given the code to compare, then the answer comes. */
  async pair({ key, name, app }, code) {
    this.close();
    const answer = await this.#send({ pair: { key, name, app } }, code);
    // Paired or not, the next request opens the link as what this browser then is.
    this.close();
    return answer;
  }

  /** Lets go of the native host. What waits is answered as not running. */
  close() {
    const port = this.#port;
    if (!port) return;
    this.#ended(port, "Guácara was let go of");
    port.disconnect();
  }

  #open() {
    this.#opening ??= this.#begin().then((answer) => {
      if (!usable(answer)) {
        this.close();
        this.#opening = null;
      }
      return answer;
    });
    return this.#opening;
  }

  async #begin() {
    const identity = await this.#identity();
    if (!identity) return not("unpaired", "this browser is not paired with Guácara");
    return this.#send({ open: { key: identity.key, app: identity.app } });
  }

  #connect() {
    if (this.#port) return this.#port;
    const port = this.#runtime.connectNative(HOST);
    this.#port = port;
    port.onMessage.addListener((message) => this.#told(message));
    port.onDisconnect.addListener(() => {
      // Read here or the browser reports it as an error nobody looked at. Firefox keeps it on the port.
      const why = port.error?.message ?? this.#runtime.lastError?.message ?? "";
      if (this.#port === port) this.#ended(port, why);
    });
    return port;
  }

  #send(message, code) {
    const id = this.#next++;
    return new Promise((answer) => {
      this.#waiting.set(id, { answer, code, saves: message.ask?.op === "save" });
      clearTimeout(this.#timer);
      try {
        this.#connect().postMessage({ id, ...message });
      } catch (error) {
        this.#waiting.delete(id);
        answer(not("not_running", String(error?.message ?? error)));
      }
    });
  }

  #told(message) {
    // A relay that cannot read a message answers it under id 0; of what is sent here, only a save can be new to one.
    if (message?.id === 0) {
      const tooOld = not("failed", "This Guácara is too old to save a login. Update it.");
      for (const [id, each] of this.#waiting) if (each.saves) this.#answer(id, tooOld);
      return;
    }
    const waiting = this.#waiting.get(message?.id);
    if (!waiting) return;
    if (message.code) waiting.code?.(message.code);
    const { answer, found } = message;
    if (answer) this.#answer(message.id, found ? { ...answer, found } : answer);
  }

  #answer(id, answer) {
    const waiting = this.#waiting.get(id);
    this.#waiting.delete(id);
    waiting.answer(answer);
    if (this.#waiting.size === 0) {
      clearTimeout(this.#timer);
      this.#timer = setTimeout(() => this.close(), this.#idle);
    }
  }

  #ended(port, why) {
    if (this.#port !== port) return;
    clearTimeout(this.#timer);
    this.#port = null;
    this.#opening = null;
    // The browsers have no code for this, only these words.
    const missing = /not found|forbidden|no such native application/i.test(why);
    const answer = missing
      ? not("no_host", "the browser knows no Guácara on this computer")
      : not("not_running", "Guácara ended the link");
    const waiting = [...this.#waiting.values()];
    this.#waiting.clear();
    for (const each of waiting) each.answer(answer);
  }
}
