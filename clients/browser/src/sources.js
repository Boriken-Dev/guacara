// Everywhere this browser gets logins from: the Guácara it is paired with, and the vaults it keeps itself. A login
// carries `from`, the place it is in, so that it is asked for where it was found.

import { not } from "./link.js";

/** The place of what the paired app answers. */
export const APP = "app";

export class Sources {
  #app;
  #paired;
  #vaults;
  #keeper;

  /**
   * `app` is the link to the paired app and `paired()` whether there is one; `vaults()` gives this browser's own, and
   * `keeper.ask(vault, question)` asks one of them.
   */
  constructor({ app, paired, vaults, keeper }) {
    this.#app = app;
    this.#paired = paired;
    this.#vaults = vaults;
    this.#keeper = keeper;
  }

  /** One place, asked as the link to the app is. */
  of(from) {
    return { ask: (request) => this.#ask(from, request) };
  }

  /** The logins for `url` from every place at once, or with no `url` how the places stand. */
  async logins(url) {
    const [paired, vaults] = await Promise.all([this.#paired(), this.#vaults()]);
    const places = [...(paired ? [{ id: APP }] : []), ...vaults];
    if (!places.length) return not("nowhere", "this browser has no vault and no Guácara yet");
    const request = url ? { op: "logins", url } : { op: "status" };
    const answers = await Promise.all(places.map(({ id }) => this.#ask(id, request)));

    const done = answers.filter(({ outcome }) => outcome === "done");
    const locked = vaults.filter(({ id }) => answers[places.findIndex((each) => each.id === id)].outcome === "locked");
    const troubles = places.flatMap(({ id, name }, index) => {
      const { outcome, why } = answers[index];
      return ["done", "locked"].includes(outcome) ? [] : [{ from: id, name, outcome, why }];
    });
    const app = paired ? answers[0] : null;
    const all = {
      logins: answers.flatMap(({ outcome, logins }, index) =>
        outcome === "done" ? (logins ?? []).map((login) => ({ ...login, from: places[index].id })) : []),
      // The app's locked vaults are opened there; this browser's own can be opened here.
      locked_vaults: app?.locked_vaults ?? 0,
      app_locked: app?.outcome === "locked",
      locked: locked.map(({ id, name }) => ({ id, name })),
      troubles,
      // Where a login can be saved now.
      saves: places.flatMap(({ id, name }, index) =>
        answers[index].outcome === "done" ? [{ id, name: name ?? "Guácara on this computer" }] : []),
    };
    if (done.length) return { outcome: "done", ...all };
    if (locked.length || all.app_locked) return { outcome: "locked", ...all };
    return { ...all, ...not(troubles[0].outcome, troubles[0].why) };
  }

  async #ask(from, request) {
    if (from === APP) return this.#app.ask(request);
    const vault = (await this.#vaults()).find(({ id }) => id === from);
    if (!vault) return not("nothing", "this vault is no longer in this browser");
    const { answer, error } = await this.#keeper.ask(vault, { op: "ask", request });
    return answer ?? not("failed", error);
  }
}
