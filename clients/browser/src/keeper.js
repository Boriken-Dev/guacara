// The vaults of this browser's own while they are open: a worker for each. Ending a worker is what locks its vault,
// since nothing of it is kept anywhere else.

const locked = { state: "locked" };

export class Keeper {
  #start;
  #outside;
  #idle;
  #open = new Map();
  /** How many times the providers are being asked for now. */
  #asking = 0;
  /** The locked ones, each with how it said it stands, or null when it was not asked. */
  #locked = new Map();

  /**
   * `start()` gives a new worker. `outside` answers what a worker asks of the page: `allowed(origin, id)` for the vault
   * `id`, and `person(subject)`. `idle()` is how many minutes an open vault is kept unused, 0 for as long as the
   * browser runs.
   */
  constructor({ start, outside, idle }) {
    this.#start = start;
    this.#outside = outside;
    this.#idle = idle;
  }

  /** Whether a vault is unlocked, or anything is being asked. */
  get inUse() {
    return this.#asking > 0 || [...this.#open].some(([id, kept]) => kept.busy || !this.#locked.has(id));
  }

  /** Asks `vault`, `{id, name, provider, settings, installation}`, setting it up first. Always an answer. */
  async ask(vault, question) {
    if (question.op === "lock") return this.lock(vault.id);
    if (this.#locked.has(vault.id)) {
      const lock = this.#locked.get(vault.id);
      if (question.op === "state" && lock) return { lock };
      if (question.op === "ask") return { answer: { outcome: "locked" } };
    }
    let kept = this.#open.get(vault.id);
    if (!kept) {
      kept = this.#begin(vault.id);
      const { id: _, ...given } = vault;
      kept.opened = this.#send(kept, { op: "open", ...given });
    }
    const opened = await kept.opened;
    if (opened.error) {
      this.#end(vault.id, kept, opened.error);
      return opened;
    }
    clearTimeout(kept.timer);
    kept.busy += 1;
    const answer = await this.#send(kept, question);
    kept.busy -= 1;
    if ((answer.unlocked ?? answer.acted)?.outcome === "done") this.#locked.delete(vault.id);
    if (answer.lock?.state === "locked") this.#locked.set(vault.id, answer.lock);
    if (answer.answer?.outcome === "locked") this.#lockedNow(vault.id, null);
    await this.#rest(vault.id, kept);
    return answer;
  }

  /** The providers there are, asked of a worker that ends with the answer. */
  async providers() {
    const kept = this.#begin(null);
    this.#asking += 1;
    const answer = await this.#send(kept, { op: "providers" });
    this.#asking -= 1;
    kept.worker.terminate();
    return answer;
  }

  /** Locks a vault, whatever it is doing. */
  lock(id) {
    const kept = this.#open.get(id);
    if (kept) this.#end(id, kept, "the vault was locked");
    this.#lockedNow(id, locked);
    return { lock: locked };
  }

  /** What a locked vault said of itself stays. */
  #lockedNow(id, lock) {
    if (!this.#locked.has(id)) this.#locked.set(id, lock);
  }

  /** Locks a vault and knows no more of it: it was changed or taken out. */
  forget(id) {
    this.lock(id);
    this.#locked.delete(id);
  }

  async #rest(id, kept) {
    const minutes = await this.#idle();
    if (kept.busy || !minutes || this.#open.get(id) !== kept) return;
    clearTimeout(kept.timer);
    kept.timer = setTimeout(() => this.lock(id), minutes * 60_000);
  }

  #begin(id) {
    const kept = { id, worker: this.#start(), waiting: new Map(), next: 0, busy: 0, timer: undefined };
    if (id !== null) this.#open.set(id, kept);
    kept.worker.onmessage = ({ data }) => this.#told(kept, data);
    kept.worker.onerror = () => {
      if (id !== null) this.#end(id, kept, "the vault's engine has stopped");
      else this.#answerAll(kept, "the vault's engine has stopped");
    };
    return kept;
  }

  #send(kept, question) {
    return new Promise((answer) => {
      kept.waiting.set(++kept.next, answer);
      kept.worker.postMessage({ id: kept.next, question });
    });
  }

  async #told(kept, data) {
    if (data.wants) {
      const answer = "origin" in data
        ? await this.#outside.allowed(data.origin, kept.id).catch(() => false)
        : await this.#outside.person(data.subject).catch(() => -2);
      kept.worker.postMessage({ given: data.wants, answer });
      return;
    }
    kept.waiting.get(data.id)?.(data.answer);
    kept.waiting.delete(data.id);
  }

  #end(id, kept, why) {
    clearTimeout(kept.timer);
    if (this.#open.get(id) === kept) this.#open.delete(id);
    kept.worker.terminate();
    this.#answerAll(kept, why);
  }

  #answerAll(kept, error) {
    for (const answer of kept.waiting.values()) answer({ error });
    kept.waiting.clear();
  }
}
