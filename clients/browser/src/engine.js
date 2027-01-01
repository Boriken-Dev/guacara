// One vault of this browser's own: the library in WebAssembly, asked in JSON. What waits in the library waits for a
// promise here, so one question runs at a time.

/** What the library may need of the page: a server, another machine, a file, and an answer of the person. */
const suspends = ["exchange", "carry", "file", "person"];

const text = new TextEncoder();
const words = new TextDecoder();

/**
 * What the page does for the library. `allowed(origin)` says whether this browser may reach a server, `far` takes a
 * message to another machine, and `files` reads and writes what the browser keeps.
 */
export function around(allowed, { far, files, ask = fetch } = {}) {
  let kept = new Uint8Array();
  const keep = (back, body = new Uint8Array()) => {
    const head = text.encode(JSON.stringify(back));
    kept = new Uint8Array(4 + head.length + body.length);
    new DataView(kept.buffer).setUint32(0, head.length, true);
    kept.set(head, 4);
    kept.set(body, 4 + head.length);
    return kept.length;
  };
  return {
    async exchange(head, body) {
      const { method, url, headers, timeout_ms: wait, max_response_bytes: most } = JSON.parse(words.decode(head));
      if (!(await allowed(new URL(url).origin))) return keep({ fault: "not_allowed" });
      try {
        const answer = await ask(url, {
          method,
          headers: headers.map(({ name, value }) => [name, value]),
          body,
          cache: "no-store",
          credentials: "omit",
          referrerPolicy: "no-referrer",
          // A page cannot see where a redirect goes, and the request's secrets are for this server alone.
          redirect: "error",
          signal: AbortSignal.timeout(wait),
        });
        const parts = [];
        let length = 0;
        for await (const part of answer.body ?? []) {
          length += part.length;
          if (length > most) return keep({ fault: "too_large" });
          parts.push(part);
        }
        const all = new Uint8Array(length);
        parts.reduce((at, part) => (all.set(part, at), at + part.length), 0);
        const said = [...answer.headers].map(([name, value]) => ({ name, value }));
        return keep({ status: answer.status, headers: said }, all);
      } catch (error) {
        return keep({ fault: error?.name === "TimeoutError" ? "timed_out" : "unreachable" });
      }
    },
    async carry(head, message) {
      try {
        return keep({}, await far(JSON.parse(words.decode(head)), message));
      } catch (error) {
        return keep({ fault: error?.fault ?? "unreachable", why: error?.fault ? error.message : undefined });
      }
    },
    async file(name, content) {
      try {
        if (!content) {
          const bytes = await files.read(name);
          return bytes ? keep({ status: 200 }, bytes) : keep({ status: 404 });
        }
        await (content.length ? files.write(name, content) : files.remove(name));
        return keep({ status: 204 });
      } catch {
        return keep({ fault: "not_kept" });
      }
    },
    taken(into) {
      into.set(kept);
      kept.fill(0);
      kept = new Uint8Array();
    },
  };
}

/**
 * Starts the engine from its loader `glue` and its file `source` (what `init` takes), over `page`: the four of
 * `around`, and `person(subject)`, which gives a choice, -1 for a no or -2 when nobody answers. Gives a
 * function that takes a question and gives its answer. Each needs a worker of its own: the loader and `guacaraPage`
 * are one for all of it.
 */
export async function start(glue, source, page) {
  globalThis.guacaraPage = {
    exchange: page.exchange,
    carry: page.carry,
    file: page.file,
    taken: page.taken,
    person: async (subject) => page.person(JSON.parse(words.decode(subject))),
  };
  // The loader knows nothing of calls that wait: its imports are wrapped on their way in, and `run` below.
  const { instantiate, instantiateStreaming } = WebAssembly;
  const waiting = (imports) => {
    for (const part of Object.values(imports)) {
      for (const [name, call] of Object.entries(part)) {
        if (suspends.some((each) => name.startsWith(`__wbg_${each}_`))) part[name] = new WebAssembly.Suspending(call);
      }
    }
    return imports;
  };
  WebAssembly.instantiate = (from, imports) => instantiate.call(WebAssembly, from, waiting(imports));
  WebAssembly.instantiateStreaming = (from, imports) => instantiateStreaming.call(WebAssembly, from, waiting(imports));
  let run;
  try {
    run = WebAssembly.promising((await glue.default({ module_or_path: source })).run);
  } finally {
    Object.assign(WebAssembly, { instantiate, instantiateStreaming });
  }
  let last = Promise.resolve();
  return (question) => {
    const answer = last.then(async () => {
      glue.question(text.encode(JSON.stringify(question)));
      await run();
      const bytes = glue.answer();
      const answered = JSON.parse(words.decode(bytes));
      bytes.fill(0);
      return answered;
    });
    last = answer.catch(() => {});
    return answer;
  };
}
