"""Rebuild every Tampi app icon file from the three SVG drawings.

  python scripts/make_icons.py        (or: uv run scripts/make_icons.py)

Runs `tauri icon` on source.svg (Windows/Linux), source-mac.svg (icon.icns) and
source-small.svg (the 16/24/32 px frames and 32x32.png), builds everything in a
temp folder, checks it, and only then copies it into src-tauri/icons/.
Stdlib only; needs the repo's npm dependencies installed (npx --no-install).
"""

from __future__ import annotations

import hashlib
import shutil
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ICONS = ROOT / "src-tauri" / "icons"
SOURCES = {"main": "source.svg", "mac": "source-mac.svg", "small": "source-small.svg"}
# `git ls-files src-tauri/icons` minus the .svg files.
TRACKED = {
    "128x128.png", "128x128@2x.png", "32x32.png", "64x64.png",
    "Square107x107Logo.png", "Square142x142Logo.png", "Square150x150Logo.png",
    "Square284x284Logo.png", "Square30x30Logo.png", "Square310x310Logo.png",
    "Square44x44Logo.png", "Square71x71Logo.png", "Square89x89Logo.png",
    "StoreLogo.png", "icon.icns", "icon.ico", "icon.png",
}
SMALL_FRAMES = (16, 24, 32)
MAIN_FRAMES = (48, 64, 256)


def tauri_icon(svg: Path, out: Path) -> None:
    npx = shutil.which("npx")
    if npx is None:
        sys.exit("make_icons: npx not found on PATH (install Node.js)")
    r = subprocess.run([npx, "--no-install", "tauri", "icon", str(svg), "-o", str(out)],
                       cwd=ROOT, capture_output=True, text=True)
    if r.returncode != 0:
        sys.stderr.write(r.stdout + r.stderr)
        sys.exit(f"make_icons: tauri icon failed on {svg.name}")


def ico_frames(path: Path) -> dict[int, bytes]:
    data = path.read_bytes()
    count = struct.unpack_from("<HHH", data)[2]
    frames = {}
    for i in range(count):
        w, _h, _c, _r, _p, _bpp, size, off = struct.unpack_from("<BBBBHHII", data, 6 + 16 * i)
        frames[w or 256] = data[off:off + size]
    return frames


def write_ico(path: Path, frames: list[tuple[int, bytes]]) -> None:
    head = struct.pack("<HHH", 0, 1, len(frames))
    off = 6 + 16 * len(frames)
    entries = b""
    for n, blob in frames:
        d = 0 if n == 256 else n
        entries += struct.pack("<BBBBHHII", d, d, 0, 0, 1, 32, len(blob), off)
        off += len(blob)
    path.write_bytes(head + entries + b"".join(b for _, b in frames))


def icns_chunks(data: bytes) -> list[tuple[bytes, bytes]]:
    assert data[:4] == b"icns" and struct.unpack(">I", data[4:8])[0] == len(data)
    chunks, pos = [], 8
    while pos < len(data):
        kind, size = data[pos:pos + 4], struct.unpack(">I", data[pos + 4:pos + 8])[0]
        assert size >= 8 and pos + size <= len(data), "bad icns chunk"
        chunks.append((kind, data[pos + 8:pos + size]))
        pos += size
    assert pos == len(data), "icns chunk lengths do not add up"
    return chunks


def normalize_icns(data: bytes) -> bytes:
    """tauri writes icns chunks in hash-map order; sort them so reruns are identical."""
    body = b"".join(k + struct.pack(">I", len(b) + 8) + b for k, b in sorted(icns_chunks(data)))
    return b"icns" + struct.pack(">I", len(body) + 8) + body


def sha(p: Path) -> str:
    return hashlib.sha256(p.read_bytes()).hexdigest()


def check(staging: Path, runs: dict[str, Path]) -> None:
    ico = ico_frames(staging / "icon.ico")
    assert list(ico) == [16, 24, 32, 48, 64, 256], list(ico)
    small, main = ico_frames(runs["small"] / "icon.ico"), ico_frames(runs["main"] / "icon.ico")
    for n in SMALL_FRAMES:
        assert ico[n] == small[n], f"ico frame {n} not from the small drawing"
    for n in MAIN_FRAMES:
        assert ico[n] == main[n], f"ico frame {n} not from the main drawing"
    icns = icns_chunks((staging / "icon.icns").read_bytes())
    assert [k for k, _ in icns] == sorted(k for k, _ in icns), "icns chunks not sorted"
    assert set(icns) == set(icns_chunks((runs["mac"] / "icon.icns").read_bytes())), \
        "icon.icns not from the Mac drawing"
    assert set(icns) != set(icns_chunks((runs["main"] / "icon.icns").read_bytes())), \
        "icon.icns equals the main run's"
    assert (staging / "32x32.png").read_bytes() == (runs["small"] / "32x32.png").read_bytes()
    assert {p.name for p in staging.iterdir()} == TRACKED


def main() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        runs = {k: tmp / k for k in SOURCES}
        for k, svg in SOURCES.items():
            tauri_icon(ICONS / svg, runs[k])
        staging = tmp / "staging"
        staging.mkdir()
        for name in TRACKED - {"icon.icns", "icon.ico", "32x32.png"}:
            shutil.copyfile(runs["main"] / name, staging / name)
        (staging / "icon.icns").write_bytes(normalize_icns((runs["mac"] / "icon.icns").read_bytes()))
        shutil.copyfile(runs["small"] / "32x32.png", staging / "32x32.png")
        small, big = ico_frames(runs["small"] / "icon.ico"), ico_frames(runs["main"] / "icon.ico")
        write_ico(staging / "icon.ico",
                  [(n, small[n]) for n in SMALL_FRAMES] + [(n, big[n]) for n in MAIN_FRAMES])
        check(staging, runs)
        for p in sorted(staging.iterdir()):
            shutil.copyfile(p, ICONS / p.name)
            print("wrote", p.name)


if __name__ == "__main__":
    main()
