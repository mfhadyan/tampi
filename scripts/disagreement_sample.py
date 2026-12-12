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
    with Path(labels_csv).open(newline="", encoding="utf-8-sig") as f:
        for i, r in enumerate(csv.DictReader(f), 2):
            if r["label"] not in ("dup", "not_dup"):
                sys.exit(f"labels row {i}: unknown label {r['label']!r} (expected dup or not_dup)")
            labels[tuple(sorted((r["path_a"], r["path_b"])))] = r["label"] == "dup"
    stats = {"old": [0, 0], "new": [0, 0]}
    missing = 0
    with Path(sample_csv).open(newline="", encoding="utf-8-sig") as f:
        for r in csv.DictReader(f):
            k = tuple(sorted((r["path_a"], r["path_b"])))
            if k not in labels:
                missing += 1
                continue
            stats[r["source"]][0] += labels[k]
            stats[r["source"]][1] += 1
    if missing:
        sys.exit(f"{missing} sampled pair(s) have no label")
    for s, (d, n) in stats.items():
        if n == 0:
            sys.exit(f"no labelled pairs for source {s!r}")
    rate = {s: d / n for s, (d, n) in stats.items()}
    for s, (d, n) in stats.items():
        print(f"{s}: {d} / {n} dup, rate {rate[s]:.3f}")
    print("PASS" if rate["new"] >= rate["old"] else "FAIL")

def selftest():
    import contextlib, io, tempfile
    def rep(embed, pairs):  # pairs: (a, b, cosine, hamming) over images a..f
        idx = {c: i for i, c in enumerate("abcdef")}
        return {"settings": {"thresholds": {"embed": embed, "hash": 4}},
                "images": [{"rel_path": c} for c in "abcdef"],
                "groups": [{"pairs": [{"a": idx[a], "b": idx[b], "cosine": c, "hamming": h} for a, b, c, h in pairs]}]}
    shared = ("a", "b", 0.96, 20)   # flagged by both
    below = ("e", "f", 0.50, 20)    # flagged by neither
    mid = ("c", "d", 0.93, 20)      # between old embed 0.95 and new embed 0.90: new flags it only
    own_old = ("a", "c", 0.99, 20)  # only in the old report
    own_new = ("b", "e", 0.99, 20)  # only in the new report
    old = rep(0.95, [shared, below, mid, own_old])
    new = rep(0.90, [shared, below, ("d", "c", 0.93, 20), own_new])  # reversed order: key is order-free
    o, n = diff(old, new)
    assert o == [("a", "c")], o
    assert n == [("b", "e"), ("c", "d")], n
    assert flagged(old) & flagged(new) == {("a", "b")}

    def run(sample_rows, label_rows, expect):
        with tempfile.TemporaryDirectory() as d:
            sp, lp = Path(d, "sample.csv"), Path(d, "pairs.csv")
            sp.write_text("pair,path_a,path_b,source\n" + "".join(f"{i},{a},{b},{s}\n" for i, (a, b, s) in enumerate(sample_rows, 1)), encoding="utf-8")
            lp.write_text("\ufeffpath_a,path_b,label\n" + "".join(f"{a},{b},{l}\n" for a, b, l in label_rows), encoding="utf-8")
            out = io.StringIO()
            try:
                with contextlib.redirect_stdout(out):
                    score(sp, lp)
                got = out.getvalue().split()[-1]
            except SystemExit as e:
                got = f"exit:{e.code}"
            assert got.startswith(expect), (expect, got)
    S = [("a", "c", "old"), ("b", "e", "new")]
    run(S, [("c", "a", "not_dup"), ("b", "e", "dup")], "PASS")      # reversed key, BOM header
    run(S, [("a", "c", "dup"), ("b", "e", "not_dup")], "FAIL")
    run(S, [("a", "c", "dup")], "exit:1 sampled pair")              # missing label
    run(S, [("a", "c", "dup"), ("b", "e", "maybe")], "exit:labels row 3")  # unknown label
    run([("a", "c", "old"), ("b", "e", "old")], [("a", "c", "dup"), ("b", "e", "dup")], "exit:no labelled pairs for source 'new'")
    print("ok")

if __name__ == "__main__":
    cmd, args = (sys.argv[1] if len(sys.argv) > 1 else ""), sys.argv[2:]
    if cmd == "sample" and len(args) == 3: sample(*args)
    elif cmd == "score" and len(args) == 2: score(*args)
    elif cmd == "selftest": selftest()
    else: sys.exit(__doc__)
