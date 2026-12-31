// The vault files this browser keeps, each under the id of its vault. What is in one is encrypted: its password
// opens it.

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
