# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10"]
# ///
"""Generate Tampi's test fixtures.

  uv run scripts/make_fixtures.py edge <out_dir>
      Writes the synthetic edge-case files the Rust decode/feature tests use.

Existing files are never overwritten.
"""

from __future__ import annotations

import argparse
import io
import sys
from pathlib import Path

from PIL import Image

EXIF_IFD = 0x8769
ORIENTATION = 0x0112
DATETIME_ORIGINAL = 0x9003
EDGE_DATETIME = "2024:03:15 08:30:00"


def _encode(img: Image.Image, fmt: str, **kwargs) -> bytes:
    buf = io.BytesIO()
    img.save(buf, fmt, **kwargs)
    return buf.getvalue()


def _orient6() -> bytes:
    img = Image.new("RGB", (60, 40), (255, 255, 255))
    for y in range(10):
        for x in range(10):
            img.putpixel((x, y), (255, 0, 0))
    exif = Image.Exif()
    exif[ORIENTATION] = 6
    return _encode(img, "JPEG", quality=95, exif=exif.tobytes())


def _cmyk() -> bytes:
    return _encode(Image.new("RGB", (32, 32), (255, 0, 0)).convert("CMYK"), "JPEG", quality=95)


def _rgba() -> bytes:
    img = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    for y in range(32):
        for x in range(16, 32):
            img.putpixel((x, y), (0, 0, 255, 255))
    return _encode(img, "PNG")


def _gray16() -> bytes:
    return _encode(Image.new("I;16", (32, 32), 32768), "PNG")


def _palette() -> bytes:
    return _encode(Image.new("RGB", (32, 32), (0, 255, 0)).convert("P"), "PNG")


def _gray() -> bytes:
    return _encode(Image.new("L", (32, 32), 100), "JPEG", quality=95)


def _truncated() -> bytes:
    img = Image.new("RGB", (64, 64))
    for y in range(64):
        for x in range(64):
            img.putpixel((x, y), (x * 4, y * 4, 128))
    data = _encode(img, "JPEG", quality=90)
    return data[: len(data) * 4 // 10]


def _exif_datetime() -> bytes:
    exif = Image.Exif()
    exif.get_ifd(EXIF_IFD)[DATETIME_ORIGINAL] = EDGE_DATETIME
    return _encode(Image.new("L", (16, 16), 128), "JPEG", quality=95, exif=exif.tobytes())


EDGE_FILES = {
    "orient6.jpg": _orient6,
    "cmyk.jpg": _cmyk,
    "rgba.png": _rgba,
    "gray16.png": _gray16,
    "palette.png": _palette,
    "gray.jpg": _gray,
    "truncated.jpg": _truncated,
    "not_an_image.jpg": lambda: b"this is not an image",
    "empty.jpg": lambda: b"",
    "exif_datetime.jpg": _exif_datetime,
}


def _refuse_existing(paths: list[Path]) -> None:
    existing = [str(p) for p in paths if p.exists()]
    if existing:
        sys.exit("refusing to overwrite existing files: " + ", ".join(existing))


def cmd_edge(out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    targets = {name: out_dir / name for name in EDGE_FILES}
    _refuse_existing(list(targets.values()))
    for name, make in EDGE_FILES.items():
        with open(targets[name], "xb") as f:
            f.write(make())

    with Image.open(targets["orient6.jpg"]) as im:
        assert im.getexif().get(ORIENTATION) == 6, "orientation tag did not round-trip"
    with Image.open(targets["exif_datetime.jpg"]) as im:
        got = im.getexif().get_ifd(EXIF_IFD).get(DATETIME_ORIGINAL)
        assert got == EDGE_DATETIME, f"DateTimeOriginal did not round-trip: {got!r}"
    print(f"wrote {len(EDGE_FILES)} edge fixtures")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    edge = sub.add_parser("edge", help="write synthetic edge-case fixtures")
    edge.add_argument("out_dir", type=Path)
    args = parser.parse_args()
    if args.command == "edge":
        cmd_edge(args.out_dir)


if __name__ == "__main__":
    main()
