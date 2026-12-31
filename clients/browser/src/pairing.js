// What this browser keeps of each Guácara on this computer it is paired with: the key it proves itself by there, that
// app's id and its name. No login, no value.

const browser = globalThis.browser ?? globalThis.chrome;
const store = browser.storage.local;

// Not for content scripts, where the browser can tell them apart.
store.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" });

/** `{app, key, name}` for each app this browser is paired with. */
export const pairings = async () => (await store.get("pairings")).pairings ?? [];

/** The pairing with `app`, or null. */
export const pairing = async (app) => (await pairings()).find((each) => each.app === app) ?? null;

export async function keep(pairing) {
  const others = (await pairings()).filter(({ app }) => app !== pairing.app);
  await store.set({ pairings: [...others, pairing] });
}

export const forget = async (app) =>
  store.set({ pairings: (await pairings()).filter((each) => each.app !== app) });

/** The apps the person does not want to be paired with. */
export const passed = async () => (await store.get("passed")).passed ?? [];

export const pass = async (app) => store.set({ passed: [...(await passed()), app] });

/** 32 bytes from the browser's own randomness, in base64. */
export const newKey = () => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(32))));
