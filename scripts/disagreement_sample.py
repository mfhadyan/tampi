# Compare two run reports (old model vs new model) and build a blind labelling page of the pairs only one flags.
#   python scripts/disagreement_sample.py sample <old.json> <new.json> <out_dir>
#   python scripts/disagreement_sample.py score <out_dir>/sample.csv <labels.csv>
#   python scripts/disagreement_sample.py selftest
"""Disagreement check. Copies images only (never moves or writes in the dataset)."""
import csv, html, json, random, re, shutil, sys
from pathlib import Path

SEED, N = 20261212, 30

def flagged(report):
    """Pairs inside groups with cosine >= embed or hamming <= hash, keyed by the sorted rel_path pair."""
    t = report["settings"]["thresholds"]
    rel = [i["rel_path"] for i in report["images"]]
    return {tuple(sorted((rel[p["a"]], rel[p["b"]])))
            for g in report["groups"] for p in g["pairs"] if p["cosine"] >= t["embed"] or p["hamming"] <= t["hash"]}

def diff(old, new):
    o, n = flagged(old), flagged(new)
    return sorted(o - n), sorted(n - o)

def sample(old_f, new_f, out):
    old, new = (json.loads(Path(f).read_text(encoding="utf-8")) for f in (old_f, new_f))
    only_old, only_new = diff(old, new)
    rng = random.Random(SEED)
    rows = [(p, "old") for p in rng.sample(only_old, min(N, len(only_old)))] + \
           [(p, "new") for p in rng.sample(only_new, min(N, len(only_new)))]
    rng.shuffle(rows)
    out = Path(out)
    out.mkdir(parents=True, exist_ok=False)
    for (a, b), src in rows:
        for rel in (a, b):
            root = old["root"] if src == "old" else new["root"]
            target = out / "images" / Path(*rel.split("/"))
            if not target.exists():
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(Path(root, *rel.split("/")), target)  # copy only
    with (out / "sample.csv").open("w", newline="", encoding="utf-8") as f:
        w = csv.writer(f)
        w.writerow(["pair", "path_a", "path_b", "source"])
        for i, ((a, b), src) in enumerate(rows, 1):
            w.writerow([i, a, b, src])
    render(out, [p for p, _ in rows])
    print(f"only_old: {len(only_old)}, only_new: {len(only_new)}, sampled: {len(rows)}")
    print("page:", out / "label.html")

def render(out, pairs):
    # Render with the exact template tampi-core ships (label_page.rs).
    src = (Path(__file__).resolve().parent.parent / "crates/tampi-core/src/label_page.rs").read_text(encoding="utf-8")
    template = re.search(r'const TEMPLATE: &str = r#"(.*?)"#;', src, re.S).group(1)
    guide = re.search(r'pub const GUIDE: &str =\s*"(.*?)";', src, re.S).group(1)
    def enc(s):
        return "".join(chr(b) if (chr(b).isascii() and (chr(b).isalnum() or chr(b) in "-._~/")) else f"%{b:02X}" for b in s.encode())
    def esc(s):
        return html.escape(s, quote=True).replace("&#x27;", "&#39;")
    def fig(p):
        return f'<figure><a href="images/{enc(p)}" target="_blank"><img src="images/{enc(p)}" loading="lazy" alt="{esc(p)}"></a><figcaption>{esc(p)}</figcaption></figure>'
    h = 0xcbf2_9ce4_8422_2325
    for a, b in pairs:
        for byte in (a + "\t" + b + "\n").encode():
            h = ((h ^ byte) * 0x0100_0000_01b3) & 0xFFFF_FFFF_FFFF_FFFF
    sections = "".join(
        f'<section class="pair" data-a="{esc(a)}" data-b="{esc(b)}" hidden>\n<p class="where">Pair {i} of {len(pairs)}</p>\n'
        f'<div class="images">{fig(a)}{fig(b)}</div>\n</section>\n' for i, (a, b) in enumerate(pairs, 1))
    page = (template.replace("{{GUIDE}}", esc(guide)).replace("{{TOTAL}}", str(len(pairs)))
            .replace("{{KEY}}", f"{h:016x}").replace("{{SECTIONS}}", sections))
    (out / "label.html").write_text(page, encoding="utf-8")

def score(sample_csv, labels_csv):
    labels = {}
    for r in csv.DictReader(Path(labels_csv).open(encoding="utf-8")):
        labels[tuple(sorted((r["path_a"], r["path_b"])))] = r["label"] == "dup"
    stats = {"old": [0, 0], "new": [0, 0]}
    for r in csv.DictReader(Path(sample_csv).open(encoding="utf-8")):
        k = tuple(sorted((r["path_a"], r["path_b"])))
        if k in labels:
            stats[r["source"]][0] += labels[k]
            stats[r["source"]][1] += 1
    rate = {s: d / n if n else 0.0 for s, (d, n) in stats.items()}
    for s, (d, n) in stats.items():
        print(f"{s}: {d} / {n} dup, rate {rate[s]:.3f}")
    print("PASS" if rate["new"] >= rate["old"] else "FAIL")

def selftest():
    def rep(extra, t=0.9):
        return {"settings": {"thresholds": {"embed": t, "hash": 4}},
                "images": [{"rel_path": p} for p in "abcdef"],
                "groups": [{"pairs": [{"a": 0, "b": 1, "cosine": 0.95, "hamming": 20},   # shared
                                      {"a": 4, "b": 5, "cosine": 0.50, "hamming": 20},   # below both thresholds
                                      extra]}]}
    old = rep({"a": 2, "b": 3, "cosine": 0.95, "hamming": 20})   # c-d: old only
    new = rep({"a": 3, "b": 2, "cosine": 0.20, "hamming": 2})    # d-c passes by hash: key is order-free
    new["groups"][0]["pairs"].append({"a": 0, "b": 4, "cosine": 0.99, "hamming": 20})  # a-e: new only
    old["groups"][0]["pairs"][2]["cosine"] = 0.95
    o, n = diff(old, new)
    assert o == [], o  # c-d is flagged by both (hash in new), so nothing is old-only here
    assert n == [("a", "e")], n
    new["groups"][0]["pairs"][2] = {"a": 3, "b": 2, "cosine": 0.20, "hamming": 20}  # now c-d is dropped by new
    o, n = diff(old, new)
    assert o == [("c", "d")] and n == [("a", "e")], (o, n)
    assert ("a", "b") not in o + n and ("e", "f") not in o + n
    print("ok")

if __name__ == "__main__":
    cmd, args = (sys.argv[1] if len(sys.argv) > 1 else ""), sys.argv[2:]
    if cmd == "sample" and len(args) == 3: sample(*args)
    elif cmd == "score" and len(args) == 2: score(*args)
    elif cmd == "selftest": selftest()
    else: sys.exit(__doc__)
