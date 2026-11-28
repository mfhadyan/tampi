# /// script
# requires-python = ">=3.10,<3.13"
# dependencies = ["imagededup==0.3.3"]
# ///
"""Score imagededup's PHash and CNN on labelled pairs, for `tampi-bench compare-imagededup`.

  uv run scripts/compare_imagededup.py --images DIR --pairs-json FILE --out FILE

--pairs-json is a list of {"a": rel_path, "b": rel_path} with `/` separators,
relative to --images. The output JSON holds imagededup's version, the encode
time of each method over the whole folder, and per pair the PHash Hamming
distance and the CNN cosine (null where imagededup could not encode an image).
Each method runs with imagededup's own defaults, including its worker count.
"""

from __future__ import annotations

import argparse
import json
import os
import time
from pathlib import Path


def _normalize(encodings: dict) -> dict:
    return {str(k).replace(os.sep, "/"): v for k, v in encodings.items()}


def _version() -> str:
    import imagededup

    version = getattr(imagededup, "__version__", None)
    if version:
        return str(version)
    from importlib.metadata import version as dist_version

    return dist_version("imagededup")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--images", type=Path, required=True)
    parser.add_argument("--pairs-json", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()

    import numpy as np
    from imagededup.methods import CNN, PHash

    pairs = json.loads(args.pairs_json.read_text(encoding="utf-8"))

    phasher = PHash()
    t0 = time.perf_counter()
    phashes = _normalize(phasher.encode_images(image_dir=str(args.images), recursive=True))
    phash_seconds = time.perf_counter() - t0

    cnn = CNN()
    t0 = time.perf_counter()
    vectors = _normalize(cnn.encode_images(image_dir=str(args.images), recursive=True))
    cnn_seconds = time.perf_counter() - t0

    def phash_distance(a: str, b: str):
        ha, hb = phashes.get(a), phashes.get(b)
        if ha is None or hb is None:
            return None
        return float(phasher.hamming_distance(ha, hb))

    def cnn_cosine(a: str, b: str):
        va, vb = vectors.get(a), vectors.get(b)
        if va is None or vb is None:
            return None
        va, vb = np.asarray(va, dtype=np.float64).ravel(), np.asarray(vb, dtype=np.float64).ravel()
        return float(va.dot(vb) / (np.linalg.norm(va) * np.linalg.norm(vb)))

    out = {
        "imagededup_version": _version(),
        "phash_seconds": phash_seconds,
        "cnn_seconds": cnn_seconds,
        "pairs": [
            {"a": p["a"], "b": p["b"], "phash_distance": phash_distance(p["a"], p["b"]), "cnn_cosine": cnn_cosine(p["a"], p["b"])}
            for p in pairs
        ],
    }
    args.out.write_text(json.dumps(out, indent=1) + "\n", encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
