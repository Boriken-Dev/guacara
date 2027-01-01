// The stand-in server of a provider's own tests, over HTTP on this computer, and the engine as it is built.
import { spawn, spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

export const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const loader = join(root, "engine/guacara_web.js");

/** Why a test of the engine is not run here, or false. */
export const unbuilt = existsSync(loader) ? false : "the engine is not built: node tools/build.mjs engine";

/** Starts it, as `GUACARA_STAND_IN` names it built or else building it: its address, what opens its account, `stop`.
 * With `two-step` among `args` its account asks for a code too. */
export async function standIn(...args) {
  const child = spawn(process.env.GUACARA_STAND_IN || build(), args, { stdio: ["pipe", "pipe", "inherit"] });
  const said = await new Promise((resolve) => child.stdout.once("data", resolve));
  return { ...JSON.parse(said), stop: () => child.stdin.end() };
}

function build() {
  const args = ["build", "-p", "guacara-secrets-bitwarden", "--example", "stand_in", "--locked"];
  const cwd = join(root, "../..");
  const built = spawnSync("cargo", [...args, "--message-format", "json"], { cwd, encoding: "utf8" });
  const made = built.stdout.split("\n").filter((line) => line.includes('"executable":"'));
  if (!made.length) throw new Error(built.stderr);
  return JSON.parse(made.at(-1)).executable;
}
