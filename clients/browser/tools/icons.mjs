// Draws icons/icon.svg as the PNG files the manifest names, in an installed browser: run it after changing the drawing.
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

import { launch } from "../test/browser.mjs";

const folder = join(dirname(fileURLToPath(import.meta.url)), "..", "icons");
const drawing = `data:image/svg+xml;base64,${readFileSync(join(folder, "icon.svg")).toString("base64")}`;

const browser = await launch();
try {
  const page = await browser.open("about:blank");
  for (const size of [16, 32, 48, 128]) {
    const png = await page.run(
      async (source, side) => {
        const image = new Image(side, side);
        image.src = source;
        await image.decode();
        const canvas = Object.assign(document.createElement("canvas"), { width: side, height: side });
        canvas.getContext("2d").drawImage(image, 0, 0, side, side);
        return canvas.toDataURL("image/png").split(",")[1];
      },
      drawing,
      size,
    );
    writeFileSync(join(folder, `${size}.png`), Buffer.from(png, "base64"));
  }
  page.close();
} finally {
  await browser.stop();
}
