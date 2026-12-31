// Checks every script of the extension: that it parses, and that it does none of the things an extension that handles
// passwords must not do. `node tools/lint.mjs`.
import { spawnSync } from "node:child_process";
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const files = readdirSync(root, { recursive: true })
  .map((name) => name.replaceAll("\\", "/"))
  .filter((name) => !/^(build|engine|node_modules)\//.test(name));

const never = [
  [/\bconsole\.|\bdebugger\b/, "writes to the console"],
  [/\binnerHTML\b|\bouterHTML\b|insertAdjacentHTML|document\.write/, "makes markup out of text"],
  [/\beval\(|new Function\(/, "runs text as code"],
  [/\bfetch\b|XMLHttpRequest|WebSocket|sendBeacon|https?:\/\//, "reaches the network", ["src/engine.js", "src/far.js", "manifest.json"]],
  // The settings page gives its own file through a link of its own.
  [/\.submit\(|requestSubmit|\.click\(\)/, "submits or presses something of the page", ["ui/settings.js"]],
  [/onMessageExternal|onConnectExternal|externally_connectable/, "listens to other extensions or to pages"],
];

const problems = [];
for (const file of files.filter((name) => /\.m?js$/.test(name))) {
  const checked = spawnSync(process.execPath, ["--check", join(root, file)], { encoding: "utf8" });
  if (checked.status !== 0) problems.push(`${file}: ${checked.stderr.trim()}`);
}
for (const file of files.filter((name) => /^(src|ui)\/.*\.(js|html|css)$/.test(name) || name === "manifest.json")) {
  const lines = readFileSync(join(root, file), "utf8").split("\n");
  for (const [index, line] of lines.entries()) {
    if (line.length > 120 && !/"(key|extension_pages)":/.test(line)) problems.push(`${file}:${index + 1}: longer than 120`);
    for (const [pattern, what, but = []] of never) {
      if (!but.includes(file) && pattern.test(line)) problems.push(`${file}:${index + 1}: ${what}`);
    }
  }
}
for (const problem of problems) process.stderr.write(`${problem}\n`);
process.stdout.write(`${relative(process.cwd(), root) || "."}: ${problems.length} problems\n`);
process.exit(problems.length ? 1 : 0);
