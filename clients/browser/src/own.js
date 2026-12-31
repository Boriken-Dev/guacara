// The vaults this browser keeps of its own, as they are set up. No password, no login and no key of theirs is here.

const browser = globalThis.browser ?? globalThis.chrome;
const store = browser.storage.local;

/** How many minutes an open vault is kept unused, where the person chose nothing. */
const MINUTES = 15;

/** Each as `{id, name, provider, settings}`. */
export const vaults = async () => (await store.get("vaults")).vaults ?? [];

/** Keeps a vault, in the place of the one with its id. Gives the id. */
export async function put({ id = crypto.randomUUID(), name, provider, settings }) {
  const kept = await vaults();
  const vault = { id, name, provider, settings };
  const at = kept.findIndex((each) => each.id === id);
  await store.set({ vaults: at < 0 ? [...kept, vault] : kept.with(at, vault) });
  return id;
}

export const drop = async (id) => store.set({ vaults: (await vaults()).filter((each) => each.id !== id) });

/** What this browser is to a server that tells its devices apart: made once. */
export async function installation() {
  const { installation: kept } = await store.get("installation");
  if (kept) return kept;
  const made = crypto.randomUUID();
  await store.set({ installation: made });
  return made;
}

export const minutes = async () => (await store.get("minutes")).minutes ?? MINUTES;

export const setMinutes = (value) => store.set({ minutes: value });
