# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=10"]
# ///
"""Generate Tampi's test fixtures.

  uv run scripts/make_fixtures.py edge <out_dir>
      Writes the synthetic edge-case files the Rust decode/feature tests use.

  uv run scripts/make_fixtures.py source <photos_dir> <out_dir> [--start N]
      Prepares the owner's photos as src01.jpg, src02.jpg, ... (or from srcNN
      with --start N, to append a set): orientation applied, at most 640 px,
      JPEG q90, all metadata (EXIF/GPS/ICC) removed.

Existing files are never overwritten.
"""

from __future__ import annotations

import argparse
import io
import sys
from pathlib import Path

from PIL import Image, ImageOps

SOURCE_EXTENSIONS = {".jpg", ".jpeg", ".png"}
SOURCE_MAX_SIDE = 640
SOURCE_MAX_BYTES = 200 * 1024
SOURCE_MIN_COUNT = 10
README_SOURCE_LINE = "`source/` — photos by the project owner, license: CC0 unless the owner says otherwise."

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


def _cmyk_large() -> bytes:
    return _encode(Image.new("RGB", (1600, 1200), (255, 0, 0)).convert("CMYK"), "JPEG", quality=90)


def _progressive_large() -> bytes:
    img = Image.new("RGB", (1600, 1200), (255, 255, 255))
    img.paste((255, 0, 0), (0, 0, 200, 200))
    return _encode(img, "JPEG", quality=90, progressive=True)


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
    "cmyk_large.jpg": _cmyk_large,
    "progressive_large.jpg": _progressive_large,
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


def _prepare_source(path: Path) -> bytes:
    with Image.open(path) as im:
        img = ImageOps.exif_transpose(im).convert("RGB")
    img.thumbnail((SOURCE_MAX_SIDE, SOURCE_MAX_SIDE), Image.LANCZOS)
    # Rebuild from raw pixels so no metadata (EXIF, GPS, ICC, comments) survives.
    clean = Image.frombytes("RGB", img.size, img.tobytes())
    return _encode(clean, "JPEG", quality=90)


def cmd_source(photos_dir: Path, out_dir: Path, start: int) -> None:
    photos = sorted(p for p in photos_dir.iterdir() if p.is_file() and p.suffix.lower() in SOURCE_EXTENSIONS)
    if len(photos) < SOURCE_MIN_COUNT:
        sys.exit(f"need at least {SOURCE_MIN_COUNT} photos in {photos_dir}, found {len(photos)}")
    if start < 1 or start + len(photos) - 1 > 99:
        sys.exit(f"numbers src{start:02d}..src{start + len(photos) - 1:02d} do not fit in 01..99")
    out_dir.mkdir(parents=True, exist_ok=True)
    targets = [out_dir / f"src{i:02d}.jpg" for i in range(start, start + len(photos))]
    _refuse_existing(targets)
    for src, dst in zip(photos, targets):
        data = _prepare_source(src)
        assert len(data) < SOURCE_MAX_BYTES, f"{dst.name} is {len(data)} bytes (limit {SOURCE_MAX_BYTES})"
        with open(dst, "xb") as f:
            f.write(data)
        with Image.open(dst) as im:
            assert not im.getexif(), f"{dst.name} still has EXIF"
            assert max(im.size) <= SOURCE_MAX_SIDE

    readme = out_dir.parent / "README.md"
    text = readme.read_text(encoding="utf-8") if readme.exists() else "# Fixtures\n"
    if README_SOURCE_LINE not in text:
        section = (
            "\n## `source/`\n\n"
            f"{README_SOURCE_LINE}\n\n"
            "Prepared with `uv run scripts/make_fixtures.py source <photos_dir> fixtures/source`: "
            "orientation applied, at most 640 px, JPEG q90, all metadata (EXIF, GPS, ICC) removed, "
            "and the original file names are not kept.\n"
        )
        readme.write_text(text.rstrip("\n") + "\n" + section, encoding="utf-8", newline="\n")
    print(f"wrote {len(targets)} source fixtures")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    edge = sub.add_parser("edge", help="write synthetic edge-case fixtures")
    edge.add_argument("out_dir", type=Path)
    source = sub.add_parser("source", help="prepare the owner's photos as source fixtures")
    source.add_argument("photos_dir", type=Path)
    source.add_argument("out_dir", type=Path)
    source.add_argument("--start", type=int, default=1, help="number of the first srcNN.jpg (to append a set)")
    args = parser.parse_args()
    if args.command == "edge":
        cmd_edge(args.out_dir)
    elif args.command == "source":
        cmd_source(args.photos_dir, args.out_dir, args.start)


if __name__ == "__main__":
    main()
