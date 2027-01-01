// The vault files this browser keeps, each under the id of its vault. What is in one is encrypted: its password
// opens it. What a provider asks to have again, such as what spares a second step at the next login, is under
// `<the vault's id>/<piece>` as it is: it opens no vault by itself.

const STORE = "files";

const settled = (request) =>
  new Promise((done, failed) => {
    request.onsuccess = () => done(request.result);
    request.onerror = () => failed(request.error);
  });

async function within(mode, job) {
  const opening = indexedDB.open("guacara-files", 1);
  opening.onupgradeneeded = () => opening.result.createObjectStore(STORE);
  const base = await settled(opening);
  try {
    // Said to be kept only once it is on the disk.
    const change = base.transaction(STORE, mode, { durability: "strict" });
    const ended = new Promise((done, failed) => {
      change.oncomplete = done;
      change.onabort = () => failed(change.error);
    });
    const [answer] = await Promise.all([settled(job(change.objectStore(STORE))), ended]);
    return answer;
  } finally {
    base.close();
  }
}

/** The bytes of the file `name`, or undefined. */
export const read = (name) => within("readonly", (files) => files.get(name));
/** Puts `bytes` in the place of the file `name`, whole or not at all. */
export const write = (name, bytes) => within("readwrite", (files) => files.put(bytes, name));
export const remove = (name) => within("readwrite", (files) => files.delete(name));
/** The names of all of them. */
export const names = () => within("readonly", (files) => files.getAllKeys());
/** Removes the file of the vault `id` and all its provider kept. */
export async function drop(id) {
  for (const name of await names()) if (name === id || name.startsWith(`${id}/`)) await remove(name);
}
