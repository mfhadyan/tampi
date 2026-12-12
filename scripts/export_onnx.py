# /// script
# requires-python = ">=3.10,<3.13"
# dependencies = [
#   "torch==2.8.*",
#   "transformers>=4.56,<5",
#   "onnx>=1.16",
#   "onnxruntime>=1.19",
#   "pillow>=10",
#   "numpy",
# ]
# ///
"""Export DINOv3 ViT-S/16 to ONNX for Tampi, validate it, and optionally write
reference embeddings for the Rust parity test.

  uv run scripts/export_onnx.py --out models/dinov3-vits16.onnx \\
      --fixtures fixtures/source [--reference fixtures/reference_embeddings.json]

The ONNX contract: input `pixel_values` [N,3,160,160] float32, output `cls`
[N,384] (raw CLS token, not normalized), opset 17, dynamic N, metadata
`tampi_model_id = dinov3-vits16-cls-160-v1`.

Needs Hugging Face access to the gated model (`hf auth login`). Without
`--reference` the script validates but writes no reference file (CI).
"""

from __future__ import annotations

import argparse
import json
import math
import sys
from pathlib import Path

import numpy as np
import onnx
import onnxruntime as ort
import torch
from PIL import Image, ImageOps
from transformers import AutoModel

MODEL_REPO = "facebook/dinov3-vits16-pretrain-lvd1689m"
MODEL_ID = "dinov3-vits16-cls-160-v1"
INPUT_SIZE = 160
MODEL_ID_KEY = "tampi_model_id"
PREPROCESS_ID = "exif_transpose>flatten_white>fit512_bilinear>160_bilinear>imagenet"
MEAN = np.array([0.485, 0.456, 0.406], dtype=np.float32)
STD = np.array([0.229, 0.224, 0.225], dtype=np.float32)
FIXTURE_EXTENSIONS = {".jpg", ".jpeg", ".png", ".webp"}
MIN_FIXTURES = 10


class ClsWrapper(torch.nn.Module):
    """Returns only the CLS token of the last hidden state."""

    def __init__(self, model: torch.nn.Module) -> None:
        super().__init__()
        self.model = model

    def forward(self, pixel_values: torch.Tensor) -> torch.Tensor:
        return self.model(pixel_values=pixel_values).last_hidden_state[:, 0, :]


# Pinned: must match tampi-core's decode_bytes + to_input_tensor. Rust decodes
# JPEGs of 1,024 px or more at a reduced DCT scale; the fixtures stay at most
# 640 px, so they take the full path and parity holds.
def preprocess(path):
    img = ImageOps.exif_transpose(Image.open(path))
    if img.mode in ("RGBA", "LA") or (img.mode == "P" and "transparency" in img.info):
        rgba = img.convert("RGBA")
        img = Image.alpha_composite(Image.new("RGBA", rgba.size, (255, 255, 255, 255)), rgba)
    img = img.convert("RGB")
    w, h = img.size
    if max(w, h) > 512:
        s = 512 / max(w, h)
        img = img.resize((512, max(1, math.floor(h * s + 0.5))) if w >= h else (max(1, math.floor(w * s + 0.5)), 512), Image.BILINEAR)
    img = img.resize((INPUT_SIZE, INPUT_SIZE), Image.BILINEAR)
    x = (np.asarray(img, dtype=np.float32) / 255.0 - MEAN) / STD
    return x.transpose(2, 0, 1)


def l2_normalize(x: np.ndarray) -> np.ndarray:
    return x / np.linalg.norm(x, axis=1, keepdims=True)


def min_cosine(a: np.ndarray, b: np.ndarray) -> float:
    return float((l2_normalize(a) * l2_normalize(b)).sum(axis=1).min())


def export(model: torch.nn.Module, out: Path) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    wrapper = ClsWrapper(model).eval()
    with torch.no_grad():
        torch.onnx.export(
            wrapper,
            torch.zeros(2, 3, INPUT_SIZE, INPUT_SIZE),
            str(out),
            input_names=["pixel_values"],
            output_names=["cls"],
            dynamic_axes={"pixel_values": {0: "batch"}, "cls": {0: "batch"}},
            opset_version=17,
            dynamo=False,
            do_constant_folding=True,
        )
    m = onnx.load(str(out))
    onnx.helper.set_model_props(m, {MODEL_ID_KEY: MODEL_ID, "source": MODEL_REPO})
    onnx.checker.check_model(m)
    onnx.save(m, str(out))


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--out", type=Path, required=True, help="where to write the .onnx file")
    parser.add_argument("--fixtures", type=Path, required=True, help="directory of validation images")
    parser.add_argument("--reference", type=Path, help="write PyTorch reference embeddings here")
    args = parser.parse_args()

    fixtures = sorted(p for p in args.fixtures.iterdir() if p.is_file() and p.suffix.lower() in FIXTURE_EXTENSIONS)
    if len(fixtures) < MIN_FIXTURES:
        sys.exit(f"need at least {MIN_FIXTURES} fixtures in {args.fixtures}, found {len(fixtures)}")

    # Eager attention exports to plain MatMul/Softmax, the most portable ONNX form.
    model = AutoModel.from_pretrained(MODEL_REPO, torch_dtype=torch.float32, attn_implementation="eager").eval()
    export(model, args.out)
    print(f"exported {args.out} ({args.out.stat().st_size / 1e6:.1f} MB)")

    batch = np.stack([preprocess(p) for p in fixtures]).astype(np.float32)
    with torch.no_grad():
        outputs = model(pixel_values=torch.from_numpy(batch))
    torch_cls = outputs.last_hidden_state[:, 0, :].numpy()
    pooler = outputs.pooler_output.numpy()

    session = ort.InferenceSession(str(args.out), providers=["CPUExecutionProvider"])
    ort_batch = session.run(["cls"], {"pixel_values": batch})[0]
    ort_single = np.concatenate([session.run(["cls"], {"pixel_values": batch[i : i + 1]})[0] for i in range(len(batch))])

    n = len(fixtures)
    pooler_diff = float(np.abs(pooler - torch_cls).max())
    cos_ort_torch = min_cosine(ort_batch, torch_cls)
    cos_batch_single = min_cosine(ort_single, ort_batch)
    checks = [
        ("pooler_output vs last_hidden_state[:, 0]", pooler_diff <= 1e-5, f"max abs diff {pooler_diff:.2e}"),
        (f"onnxruntime vs pytorch, N={n}", cos_ort_torch >= 0.9999 and n >= MIN_FIXTURES, f"min cosine {cos_ort_torch:.7f}"),
        ("onnx batch vs one at a time", cos_batch_single >= 0.99999, f"min cosine {cos_batch_single:.8f}"),
    ]
    for name, ok, detail in checks:
        print(f"CHECK {name}: {detail} ... {'ok' if ok else 'FAIL'}")
    if not all(ok for _, ok, _ in checks):
        print("FAIL")
        sys.exit(1)

    if args.reference:
        ref = l2_normalize(torch_cls.astype(np.float64))
        doc = {
            "model_id": MODEL_ID,
            "preprocess": PREPROCESS_ID,
            "embeddings": {p.name: [float(v) for v in row] for p, row in zip(fixtures, ref)},
        }
        args.reference.parent.mkdir(parents=True, exist_ok=True)
        args.reference.write_text(json.dumps(doc) + "\n", encoding="utf-8", newline="\n")
        print(f"wrote {args.reference} ({n} embeddings)")
    print("PASS")


if __name__ == "__main__":
    main()
