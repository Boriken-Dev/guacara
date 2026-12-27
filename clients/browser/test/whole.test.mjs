// The whole way: the extension in a browser with a profile of its own, the relay the browser starts, and the app's side
// without its window over a vault in memory. `GUACARA_BUILT` names the folder with `guacara` and `examples/browser_link`:
//   cargo build -p guacara-cli && cargo build -p guacara-app --example browser_link
//   GUACARA_BUILT=../../target/debug node --test test/whole.test.mjs
// On Windows a browser takes the relay's registration from the user's own registry only, which no test writes: it runs
// there with `GUACARA_REGISTERED=1`, once the person has run `guacara native install`.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";

import { launch, program, until } from "./browser.mjs";
import { built, exercise, root, siteHost, windows } from "./whole.mjs";

const skip = !program
  ? "no browser"
  : windows && !process.env.GUACARA_REGISTERED
    ? "a browser on Windows reads the user's own registry: GUACARA_REGISTERED says Guácara is in it"
    : !built && "GUACARA_BUILT is not set";

let extensionId;
exercise({
  skip,
  prepare(extension) {
    cpSync(root, extension, { recursive: true, filter: (path) => !/(node_modules|build|test)$/.test(path) });
  },
  async start({ profile, extension, env }) {
    if (!windows) execFileSync(join(built, "guacara"), ["native", "install", "--profile", profile], { env });
    const browser = await launch([`--host-resolver-rules=MAP ${siteHost} 127.0.0.1`], profile, env);
    try {
      await browser.load(extension);
      const worker = await until(
        async () => (await browser.targets()).find((each) => each.url.endsWith("/src/background.js")),
        "the extension's start",
      );
      extensionId = new URL(worker.url).host;
      return { browser, extensionUrl: `chrome-extension://${extensionId}/` };
    } catch (error) {
      await browser.stop();
      throw error;
    }
  },
});

test("the extension's id is the one the relay's registration allows", () => {
  const { key } = JSON.parse(readFileSync(join(root, "manifest.json"), "utf8"));
  const digest = createHash("sha256").update(Buffer.from(key, "base64")).digest("hex").slice(0, 32);
  const named = [...digest].map((digit) => String.fromCharCode(97 + parseInt(digit, 16))).join("");
  const source = readFileSync(join(root, "../../crates/guacara-browser/src/lib.rs"), "utf8");
  assert.match(source, new RegExp(`EXTENSION: &str = "${named}"`));
  assert.equal(extensionId ?? named, named);
});
