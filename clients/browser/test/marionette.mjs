// Firefox's loopback Marionette protocol frames JSON messages by their byte length.
import { createConnection } from "node:net";

export async function connectMarionette(port) {
  const socket = createConnection({ host: "127.0.0.1", port });
  socket.setTimeout(20_000, () => socket.destroy(new Error("Marionette timed out")));
  const chunks = socket[Symbol.asyncIterator]();
  let received = Buffer.alloc(0);
  let next = 0;

  async function read() {
    for (;;) {
      const colon = received.indexOf(58);
      if (colon > 0) {
        const end = colon + 1 + Number(received.subarray(0, colon));
        if (received.length >= end) {
          const frame = received.subarray(colon + 1, end);
          received = received.subarray(end);
          return JSON.parse(frame);
        }
      }
      const { value, done } = await chunks.next();
      if (done) throw new Error("Marionette closed");
      received = Buffer.concat([received, value]);
    }
  }

  async function call(command, args) {
    const id = ++next;
    const body = JSON.stringify([0, id, command, args]);
    socket.write(`${Buffer.byteLength(body)}:${body}`);
    const [type, reply, error, result] = await read();
    if (type !== 1 || reply !== id) throw new Error("Unexpected Marionette reply");
    if (error) throw new Error(error.message);
    return result;
  }

  try {
    const hello = await read();
    if (hello.marionetteProtocol !== 3) throw new Error("Unsupported Marionette protocol");
    await call("WebDriver:NewSession", {});
    await call("Marionette:SetContext", { value: "chrome" });
    socket.setTimeout(0);
    return {
      close: () => socket.destroy(),
      end: () => call("WebDriver:DeleteSession", {}),
      run: (script, args) => call("WebDriver:ExecuteScript", { script, args }),
    };
  } catch (error) {
    socket.destroy();
    throw error;
  }
}
