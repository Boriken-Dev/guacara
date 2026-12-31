// Another machine's Guácara, over a WebSocket: this browser proves its own key and takes that machine's only, and what
// they say is sealed with both. The proof and the streams are the modules `tools/build.mjs` puts in `engine/`.

import { ask } from "../engine/link/ask.mjs";
import { createMux } from "../engine/link/mux.mjs";
import * as noise from "../engine/link/noise.mjs";

/** What a joiner sends first, where paired machines are listened for as well. */
const PAIRS = new TextEncoder().encode("cabuya/pairing/1");
/** How long a connection and its proof may take, in milliseconds. */
const PROOF_WITHIN = 15_000;
/** The longest message either side takes, and the parts it is sent in. */
const LONGEST = 1 << 20;
const PART = 32 << 10;
const STREAMS = 8;

/** Why nothing came back: `fault` as the engine reads it, and words for a person. */
export class Far extends Error {
  constructor(fault, why) {
    super(why);
    this.fault = fault;
  }
}

/** This browser's own key. It cannot be taken out of the browser by a script, and it is one for every machine. */
export const identity = () => noise.loadOrCreateIdentity("guacara");

/** One WebSocket, its messages in order until `onMessage` takes them over. */
class Wire {
  #socket;
  #read = [];
  #waiting = [];
  #ended = false;
  #take = null;
  #end = () => {};

  static async open(address) {
    let socket;
    try {
      socket = new WebSocket(address);
    } catch {
      throw new Far("wrong", "address: it is not one a browser can reach");
    }
    socket.binaryType = "arraybuffer";
    const wire = new Wire(socket);
    const late = setTimeout(() => wire.close(), PROOF_WITHIN);
    const opened = await new Promise((done) => {
      socket.onopen = () => done(true);
      wire.#end = () => done(false);
    });
    clearTimeout(late);
    if (!opened) {
      throw new Far("unreachable", "the other machine could not be reached, or it does not let this browser in");
    }
    wire.#end = () => {};
    return wire;
  }

  constructor(socket) {
    this.#socket = socket;
    socket.onmessage = ({ data }) => {
      const bytes = new Uint8Array(data);
      if (this.#take) this.#take(bytes);
      else if (this.#waiting.length) this.#waiting.shift()(bytes);
      else this.#read.push(bytes);
    };
    socket.onclose = () => {
      this.#ended = true;
      for (const waits of this.#waiting.splice(0)) waits(null);
      this.#end();
    };
  }

  send(bytes) {
    this.#socket.send(bytes);
  }

  /** The next message, or null when the connection ended. */
  recv() {
    if (this.#read.length) return Promise.resolve(this.#read.shift());
    if (this.#ended) return Promise.resolve(null);
    return new Promise((message) => this.#waiting.push(message));
  }

  async must() {
    const message = await this.recv();
    if (message === null) {
      throw new Far("refused", "the other machine ended the connection: is this browser paired with it?");
    }
    return message;
  }

  onMessage(take) {
    this.#take = take;
    for (const bytes of this.#read.splice(0)) take(bytes);
  }

  onClose(end) {
    this.#end = end;
    if (this.#ended) end();
  }

  close() {
    this.#socket.close();
  }
}

/** Runs `job` over a new connection to `address`, which ends if the job fails or takes too long. */
async function over(address, job) {
  const wire = await Wire.open(address);
  let late = false;
  const timer = setTimeout(() => {
    late = true;
    wire.close();
  }, PROOF_WITHIN);
  try {
    return await job(wire);
  } catch (error) {
    wire.close();
    if (late) throw new Far("timed_out", "the other machine did not answer in time");
    throw error;
  } finally {
    clearTimeout(timer);
  }
}

/** Pairs with the machine that shows `pin` at `address`, and gives its id. A wrong PIN is spent: it shows another. */
export function join(address, pin, mine = identity()) {
  return over(address, async (wire) => {
    const near = await noise.createPairingInitiator(await mine);
    wire.send(PAIRS);
    wire.send(await near.hello());
    const { reply, pairing } = await near.answer(await wire.must());
    wire.send(reply);
    const transport = { send: async (bytes) => wire.send(bytes), recv: () => wire.recv() };
    try {
      return (await pairing.join(pin, transport)).peerId;
    } catch (error) {
      const why = {
        "wrong-code": "That is not the PIN. The other machine shows a new one.",
        expired: "That PIN has run out. Ask the other machine for a new one.",
        exhausted: "That PIN is spent. Ask the other machine for a new one.",
      }[error.refusal];
      throw new Far("refused", why ?? "The other machine did not pair.");
    } finally {
      wire.close();
    }
  });
}

function connect(address, peer, mine) {
  return over(address, async (wire) => {
    const near = await noise.createInitiator(await mine, peer);
    wire.send(await near.hello());
    const challenge = await wire.must();
    let proved;
    try {
      proved = await near.answer(challenge);
    } catch {
      throw new Far("refused", "what answers there is not the machine this browser was paired with");
    }
    wire.send(proved.reply);
    const { session } = proved;
    // Records are opened in the order they came.
    let turn = Promise.resolve();
    const link = {
      send: async (bytes) => wire.send(await session.seal(bytes)),
      onMessage: (take) => wire.onMessage((record) => {
        turn = turn.then(async () => {
          const message = await session.open(record);
          if (message === null) wire.close();
          else take(message);
        }).catch(() => wire.close());
      }),
      onClose: (end) => wire.onClose(() => {
        session.destroy();
        end();
      }),
    };
    const limits = {
      maxStreams: STREAMS,
      maxPerProtocol: STREAMS,
      maxEnded: STREAMS,
      maxMessage: LONGEST,
      maxFrame: PART,
      maxMetadata: 0,
      heartbeat: { interval: 20_000, misses: 3 },
    };
    return createMux(link, { side: "dialed", limits });
  });
}

/**
 * What takes messages to other machines, over one link each, made again when it ended: it sends `message` once and
 * gives the answer, or throws a `Far`.
 */
export function carrying(mine) {
  const links = new Map();
  const linked = async ({ address, peer }) => {
    const name = `${peer} ${address}`;
    const stands = await links.get(name)?.catch(() => null);
    if (stands?.linkState().up) return stands;
    const link = connect(address, peer, (mine ??= identity()));
    links.set(name, link);
    return link;
  };
  return async (asked, message) => {
    if (asked.certificate) {
      throw new Far("wrong", "certificate: a browser checks one by the authorities it trusts, and by nothing else");
    }
    const mux = await linked(asked);
    try {
      const limits = { maxQuestion: LONGEST, maxPart: LONGEST, maxAnswer: LONGEST, timeout: asked.timeout_ms };
      const [answer] = await (await ask(mux, asked.protocol, message, { limits })).readAll();
      if (answer) return answer;
    } catch (error) {
      if (error.kind === "rejected") throw new Far("refused", "it lets this browser ask for nothing");
      if (error.kind === "limit" && error.limit === "timeout") {
        throw new Far("timed_out", "the other machine did not answer in time");
      }
    }
    // It ends a link of a browser it no longer knows right after the proof.
    throw mux.linkState().up
      ? new Far("refused", "the other machine did not answer")
      : new Far("unreachable", "the connection ended before an answer");
  };
}
