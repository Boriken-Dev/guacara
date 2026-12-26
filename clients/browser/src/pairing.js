// What this browser keeps: the key it proves itself by and the id of the app it was paired with. No login, no value.

const browser = globalThis.browser ?? globalThis.chrome;
const store = browser.storage.local;

// Not for content scripts, where the browser can tell them apart.
store.setAccessLevel?.({ accessLevel: "TRUSTED_CONTEXTS" });

/** `{key, app, name}` once this browser is paired, else null. */
export async function identity() {
  const { pairing } = await store.get("pairing");
  return pairing?.key && pairing?.app ? pairing : null;
}

export const keep = (pairing) => store.set({ pairing });

export const forget = () => store.remove("pairing");

/** 32 bytes from the browser's own randomness, in base64. */
export const newKey = () => btoa(String.fromCharCode(...crypto.getRandomValues(new Uint8Array(32))));
