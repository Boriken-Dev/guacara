// Everywhere this browser gets logins from: each Guácara it is paired with, and the vaults it keeps itself. A login
// carries `from`, the place it is in, so that it is asked for where it was found.

import { not } from "./link.js";

/** What the place of a paired app begins with; its id follows. */
export const APP = "app:";

export class Sources {
  #apps;
  #link;
  #vaults;
  #keeper;

  /**
   * `apps()` gives the paired apps, `{app, name}` each, and `link(app)` the link to one; `vaults()` gives this
   * browser's own, and `keeper.ask(vault, question)` asks one of them.
   */
  constructor({ apps, link, vaults, keeper }) {
    this.#apps = apps;
    this.#link = link;
    this.#vaults = vaults;
    this.#keeper = keeper;
  }

  /** One place, asked as the link to the app is. */
  of(from) {
    return { ask: (request) => this.#ask(from, request) };
  }

  /** The logins for `url` from every place at once, or with no `url` how the places stand. */
  async logins(url) {
    const [paired, vaults] = await Promise.all([this.#apps(), this.#vaults()]);
    const apps = paired.map(({ app, name }) => ({ id: APP + app, name }));
    const places = [...apps, ...vaults];
    if (!places.length) return not("nowhere", "this browser has no vault and no Guácara yet");
    const request = url ? { op: "logins", url } : { op: "status" };
    const answers = await Promise.all(places.map(({ id }) => this.#ask(id, request)));

    const done = answers.filter(({ outcome }) => outcome === "done");
    const locked = vaults.filter(({ id }) => answers[places.findIndex((each) => each.id === id)].outcome === "locked");
    const troubles = places.flatMap(({ id, name }, index) => {
      const { outcome, why } = answers[index];
      return ["done", "locked"].includes(outcome) ? [] : [{ from: id, name, outcome, why }];
    });
    const behind = answers.slice(0, apps.length);
    const appLocked = behind.some(({ outcome }) => outcome === "locked");
    const all = {
      logins: answers.flatMap(({ outcome, logins }, index) =>
        outcome === "done" ? (logins ?? []).map((login) => ({ ...login, from: places[index].id })) : []),
      // The app's locked vaults are opened there; this browser's own can be opened here.
      locked_vaults: behind.reduce((sum, { locked_vaults }) => sum + (locked_vaults ?? 0), 0),
      raises: apps.find((_, index) => behind[index].outcome === "locked" || behind[index].locked_vaults)?.id,
      locked: locked.map(({ id, name }) => ({ id, name })),
      troubles,
      // Where a login can be saved now.
      saves: places.flatMap(({ id, name }, index) =>
        answers[index].outcome === "done" ? [{ id, name }] : []),
    };
    if (done.length) return { outcome: "done", ...all };
    if (locked.length || appLocked) return { outcome: "locked", ...all };
    return { ...all, ...not(troubles[0].outcome, troubles[0].why) };
  }

  async #ask(from, request) {
    if (from?.startsWith(APP)) {
      const id = from.slice(APP.length);
      const known = (await this.#apps()).some(({ app }) => app === id);
      return known ? this.#link(id).ask(request) : not("unpaired", "this browser is not paired with Guácara");
    }
    const vault = (await this.#vaults()).find(({ id }) => id === from);
    if (!vault) return not("nothing", "this vault is no longer in this browser");
    const { answer, error } = await this.#keeper.ask(vault, { op: "ask", request });
    return answer ?? not("failed", error);
  }
}
