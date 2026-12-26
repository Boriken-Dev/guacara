#!/usr/bin/env python3
"""Writes every icon and image of Guácara from the drawings in `app/brand/`.

    pip install resvg-py==0.6.0 pillow==13.0.0
    python app/tool/brand.py                 # write them all
    python app/tool/brand.py --check         # fail, naming them, when a written file is not what the drawings give
    python app/tool/brand.py --take FOLDER   # another mark: its mark.svg and small.svg in place of these, then write all

Drawn by hand: `mark.svg` (the mark), `small.svg` (the same for 24 px and below), `wordmark.svg` and `background.svg`.
Everything else named in `outputs` is written here and never edited. resvg draws the pictures and Pillow packs them;
neither is part of the app.
"""

from __future__ import annotations

import argparse
import io
import shutil
import struct
import sys
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path

import resvg_py
from PIL import Image, ImageChops

APP = Path(__file__).resolve().parents[1]
ROOT = APP.parent
BRAND = APP / "brand"
APP_ID = "dev.boriken.guacara"

# The pair: the rock (lit at its head, the app's seed colour at its foot) and the light, over the dark of the cave.
ROCK_TOP, ROCK, NIGHT, LIGHT = "#4A83BA", "#2F5D8A", "#0C1C2E", "#FFC66B"
# The word and its accent on a dark ground, as wordmark.svg has them, and on a light one.
ON_DARK = ("#F2F5F9", LIGHT)
ON_LIGHT = ("#13263A", "#B36B00")

# At this many pixels and fewer the small drawing is used.
SMALL = 24
# How far two renderings of one drawing may differ, a channel: another processor rounds an edge otherwise.
TOLERANCE = 3
SVG = "{http://www.w3.org/2000/svg}"
WRITTEN = "<!-- Written by app/tool/brand.py: change the drawing it is made from. -->"


@dataclass(frozen=True)
class Drawing:
    """A mark: its paths in a square of 512, the rock first and each inside the one before it."""

    paths: tuple[tuple[str, str, str], ...]  # id, colour, path data

    @classmethod
    def read(cls, file: Path) -> Drawing:
        root = ET.parse(file).getroot()
        if root.get("viewBox") != "0 0 512 512":
            raise SystemExit(f"{file}: the drawing is a square of 512")
        paths = tuple((p.get("id"), p.get("fill"), p.get("d")) for p in root if p.tag == SVG + "path")
        if not paths or paths[0][0] != "rock" or not all(all(p) for p in paths):
            raise SystemExit(f"{file}: the paths are filled, named, and begin with 'rock'")
        return cls(paths)

    def body(self, rock: str | None = None) -> str:
        """The paths, the rock in `rock` when one is given."""
        return "".join(
            f'<path fill="{rock if rock and name == "rock" else fill}" d="{d}"/>' for name, fill, d in self.paths
        )

    def inside(self) -> str:
        """The paths without the rock."""
        return Drawing(self.paths[1:]).body()

    def one(self, ink: str) -> str:
        """All of it in one colour: what is cut is not painted."""
        return f'<path fill="{ink}" fill-rule="evenodd" d="{" ".join(d for _, _, d in self.paths)}"/>'


def svg(width: float, height: float, body: str, title: str = "Guácara") -> str:
    """A whole file, `body` one element a line."""
    lines = body.replace("><", ">\n<").replace("\n", "\n  ")
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width:g} {height:g}" width="{width:g}" '
        f'height="{height:g}">\n  <title>{title}</title>\n  {WRITTEN}\n  {lines}\n</svg>\n'
    )


def square(body: str) -> str:
    return svg(512, 512, body)


def ground(name: str = "rock", top: str = ROCK_TOP, foot: str = ROCK) -> str:
    return (
        f'<defs><linearGradient id="{name}" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="{top}"/>'
        f'<stop offset="1" stop-color="{foot}"/></linearGradient></defs>'
    )


def icon(mark: Drawing) -> str:
    """The app's icon: the tile is the rock."""
    return square(f'{ground()}<rect width="512" height="512" rx="115" fill="url(#rock)"/>{mark.inside()}')


def tile(small: Drawing) -> str:
    return square(small.body())


def mono(drawing: Drawing, ink: str) -> str:
    return square(drawing.one(ink))


def inset(drawing: str, size: float, tile: float) -> str:
    """`drawing` (a square file) with room around it: `tile` of `size` units wide, in the middle."""
    body = drawing.split(WRITTEN, 1)[1].rsplit("</svg>", 1)[0].strip()
    edge = (size - tile) / 2
    return svg(size, size, f'<g transform="translate({edge:g} {edge:g}) scale({tile / 512:.6g})">{body}</g>')


def word(colours: tuple[str, str]) -> str:
    """The wordmark, 415 by 84, its top at -4, in `colours`: the letters and the accent."""
    root = ET.parse(BRAND / "wordmark.svg").getroot()
    letters, accent = (p.get("d") for p in root.iter(SVG + "path"))
    return (
        '<g fill="none" stroke-width="11" stroke-linecap="round" stroke-linejoin="round">'
        f'<path stroke="{colours[0]}" d="{letters}"/><path stroke="{colours[1]}" d="{accent}"/></g>'
    )


def signature(mark: Drawing, light: bool) -> str:
    """The mark and the word beside it, 652 by 160."""
    return (
        f'<g transform="scale(.3125)">{mark.body(ROCK if light else None)}</g>'
        f'<g transform="translate(190 42) scale(1.1)">{word(ON_LIGHT if light else ON_DARK)}</g>'
    )


def banner(mark: Drawing, height: int, light: bool, scale: float, above: int = 0, corner: int = 0) -> str:
    """The signature in the middle of the cave, 1280 wide; `above` is how much of the drawing's head is left out."""
    width = 1280
    tones = ("#DCE8F4", "#E6EFF8", "#F0F5FB", "#FAFCFE") if light else ("#1B3A59", "#163049", "#11263B", NIGHT)
    cave = [p.get("d") for p in ET.parse(BRAND / "background.svg").getroot() if p.tag == SVG + "path"]
    return svg(
        width,
        height,
        f'<defs><clipPath id="edge"><rect width="{width}" height="{height}" rx="{corner}"/></clipPath></defs>'
        f'<g clip-path="url(#edge)"><rect width="{width}" height="{height}" fill="{tones[0]}"/>'
        f'<g transform="translate(0 {-above * 0.8:g}) scale(.8)">'
        + "".join(f'<path fill="{tone}" d="{d}"/>' for tone, d in zip(tones[1:], cave))
        + f'</g></g><g transform="translate({(width - 652 * scale) / 2:g} {(height - 160 * scale) / 2:g}) '
        f'scale({scale:g})">{signature(mark, light)}</g>',
    )


def raster(drawing: str, width: int, height: int | None = None) -> Image.Image:
    data = resvg_py.svg_to_bytes(svg_string=drawing, width=width, height=height or width, skip_system_fonts=True)
    return Image.open(io.BytesIO(bytes(data))).convert("RGBA")


def png(image: Image.Image) -> bytes:
    if image.getextrema()[3][0] == 255:
        image = image.convert("RGB")
    out = io.BytesIO()
    image.save(out, "PNG", optimize=True)
    return out.getvalue()


def ico(images: list[Image.Image]) -> bytes:
    """An icon of Windows: bitmaps, which every reader takes at every size, and a PNG for 256."""
    parts = []
    for image in images:
        side = image.width
        if side >= 256:
            parts.append(png(image))
            continue
        pixels = image.transpose(Image.Transpose.FLIP_TOP_BOTTOM).tobytes("raw", "BGRA")
        mask = bytes((side + 31) // 32 * 4 * side)
        head = struct.pack("<IiiHHIIiiII", 40, side, side * 2, 1, 32, 0, len(pixels) + len(mask), 0, 0, 0, 0)
        parts.append(head + pixels + mask)
    out, at = struct.pack("<HHH", 0, 1, len(parts)), 6 + 16 * len(parts)
    for image, part in zip(images, parts):
        side = image.width % 256
        out += struct.pack("<BBBBHHII", side, side, 0, 0, 1, 32, len(part), at)
        at += len(part)
    return out + b"".join(parts)


def outputs() -> dict[Path, bytes]:
    """Every written file and what is in it."""
    mark, small = Drawing.read(BRAND / "mark.svg"), Drawing.read(BRAND / "small.svg")
    big, little = icon(mark), tile(small)

    def at(px: int) -> str:
        return little if px <= SMALL else big

    texts = {
        BRAND / "icon.svg": big,
        BRAND / "mark-light.svg": square(mark.body(ROCK)),
        BRAND / "mono.svg": mono(mark, "#000000"),
        BRAND / "mono-small.svg": mono(small, "#000000"),
        BRAND / "lockup.svg": svg(652, 160, signature(mark, light=False)),
        BRAND / "lockup-light.svg": svg(652, 160, signature(mark, light=True)),
        BRAND / "banner.svg": banner(mark, 320, light=False, scale=1.05, above=150, corner=24),
        BRAND / "banner-light.svg": banner(mark, 320, light=True, scale=1.05, above=150, corner=24),
    }
    pictures = {
        BRAND / "social.png": raster(banner(mark, 640, light=False, scale=1.2, above=20), 1280, 640),
        # Windows shows it beside the app's name on a notice, 16 px at the usual scale.
        BRAND / "notice.png": raster(little, 64),
    }

    # The macOS menu bar takes black and its transparency, 18 points; Windows and Linux a light or a dark one.
    tray = BRAND / "tray"
    pictures[tray / "macosTemplate.png"] = raster(inset(mono(small, "#000000"), 18, 16), 18)
    pictures[tray / "macosTemplate@2x.png"] = raster(inset(mono(small, "#000000"), 18, 16), 36)
    icons = {}
    for ground_, ink in (("dark", "#FFFFFF"), ("light", "#101820")):
        drawn = mono(small, ink)
        texts[tray / f"on-{ground_}.svg"] = drawn
        for px in (22, 44):
            pictures[tray / f"on-{ground_}-{px}.png"] = raster(drawn, px)
        icons[tray / f"on-{ground_}.ico"] = [raster(drawn, px) for px in (16, 20, 24, 32, 48)]

    icons[APP / "windows/runner/resources/app_icon.ico"] = [
        raster(at(px), px) for px in (16, 20, 24, 32, 40, 48, 64, 256)
    ]

    # Apple's grid: a tile of 824 in a square of 1024. At 32 px that leaves 26 for the tile.
    for px in (16, 32, 64, 128, 256, 512, 1024):
        drawn = inset(little if px <= 32 else big, 1024, 824)
        pictures[APP / f"macos/Runner/Assets.xcassets/AppIcon.appiconset/app_icon_{px}.png"] = raster(drawn, px)

    hicolor = APP / "linux/share/icons/hicolor"
    for px in (16, 22, 24, 32, 48, 64, 128, 256, 512):
        pictures[hicolor / f"{px}x{px}/apps/{APP_ID}.png"] = raster(at(px), px)
    texts[hicolor / f"scalable/apps/{APP_ID}.svg"] = big
    texts[hicolor / f"symbolic/apps/{APP_ID}-symbolic.svg"] = mono(small, "#2E3436")

    # A toolbar draws 32 at 16 points on a dense screen. The store's 128 has 96 of drawing and room around it.
    extension = ROOT / "clients/browser/icons"
    pictures[extension / "16.png"] = raster(little, 16)
    pictures[extension / "32.png"] = raster(little, 32)
    pictures[extension / "48.png"] = raster(big, 48)
    pictures[extension / "128.png"] = raster(inset(big, 128, 96), 128)
    texts[extension / "small.svg"] = little
    texts[extension / "mark.svg"] = square(mark.body())
    texts[extension / "mark-light.svg"] = texts[BRAND / "mark-light.svg"]

    return (
        {file: text.encode() for file, text in texts.items()}
        | {file: png(image) for file, image in pictures.items()}
        | {file: ico(images) for file, images in icons.items()}
    )


def frames(data: bytes) -> list[Image.Image]:
    image = Image.open(io.BytesIO(data))
    if image.format != "ICO":
        return [image.convert("RGBA")]
    return [image.ico.getimage(size).convert("RGBA") for size in sorted(image.ico.sizes())]


def same(file: Path, wanted: bytes) -> bool:
    if not file.is_file():
        return False
    there = file.read_bytes()
    if there == wanted or file.suffix == ".svg":
        return there == wanted
    ours, theirs = frames(wanted), frames(there)
    return [each.size for each in ours] == [each.size for each in theirs] and all(
        high <= TOLERANCE for a, b in zip(ours, theirs) for _, high in ImageChops.difference(a, b).getextrema()
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="write nothing; fail when a written file is stale")
    parser.add_argument("--take", type=Path, metavar="FOLDER", help="take mark.svg and small.svg from there first")
    options = parser.parse_args()
    if options.take and options.check:
        parser.error("--check writes nothing, --take does")
    if options.take:
        for name in ("mark.svg", "small.svg"):
            Drawing.read(options.take / name)
        for name in ("mark.svg", "small.svg"):
            shutil.copyfile(options.take / name, BRAND / name)
    stale = [(file, data) for file, data in outputs().items() if not same(file, data)]
    for file, data in stale:
        print(f"{'stale' if options.check else 'wrote'}: {file.relative_to(ROOT).as_posix()}")
        if not options.check:
            file.parent.mkdir(parents=True, exist_ok=True)
            file.write_bytes(data)
    if not stale:
        print("every file is what the drawings give")
    return 1 if options.check and stale else 0


if __name__ == "__main__":
    sys.exit(main())
