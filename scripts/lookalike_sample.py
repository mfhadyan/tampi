# Drew the 2026-12-01 look-alike sample (seed 20261201): python scripts/lookalike_sample.py <applied plan.json> . calibration/round3
"""Sample 100 look-alike moves (embedding-only: hamming > T_hash) from the first cleanup pass and build an
offline labelling page from tampi-core's own label-page template. Copies images; never moves or writes in the dataset."""
import csv, html, json, random, re, shutil, sys
from pathlib import Path, PureWindowsPath

plan_file, repo, out = Path(sys.argv[1]), Path(sys.argv[2]), Path(sys.argv[3])
N, SEED = 100, 20261201
plan = json.loads(plan_file.read_text(encoding="utf-8"))
root, dest = PureWindowsPath(plan["root"]), PureWindowsPath(plan["dest"])
T, H = plan["thresholds"]["embed"], plan["thresholds"]["hash"]

def rel_of(p, base):
    return "/".join(PureWindowsPath(p).relative_to(base).parts)

# Where each file is now: pass-1 moves, then pass-2 moves (a pass-1 keeper may have moved in pass 2).
now = {}
for log in sorted(Path(str(dest), ".tampi").glob("log-*.csv")):
    for r in csv.DictReader(log.open(encoding="utf-8")):
        now[rel_of(r["original_path"], root)] = Path(r["new_path"])
def current(rel):
    return now.get(rel, Path(str(root), *rel.split("/")))

moves = [r for r in plan["rows"] if r["action"] == "move" and r["hamming"] > H]
eligible = [r for r in moves if current(r["rel_path"]).is_file() and current(r["keeper"]).is_file()]
print(f"look-alike moves: {len(moves)}; both files present: {len(eligible)}")
sample = random.Random(SEED).sample(eligible, N)

out.mkdir(parents=True, exist_ok=False)
for r in sample:
    for rel in (r["keeper"], r["rel_path"]):
        target = out / "images" / Path(*rel.split("/"))
        if not target.exists():
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(current(rel), target)  # copy only

with (out / "sample.csv").open("w", newline="", encoding="utf-8") as f:
    w = csv.writer(f)
    w.writerow(["pair", "path_a", "path_b", "class", "group_id", "cosine", "hamming", "keeper_moved_in_pass2"])
    for i, r in enumerate(sample, 1):
        w.writerow([i, r["keeper"], r["rel_path"], r["class"], r["group_id"], r["cosine"], r["hamming"], r["keeper"] in now])

# Render with the exact template tampi-core ships (label_page.rs).
src = (repo / "crates/tampi-core/src/label_page.rs").read_text(encoding="utf-8")
template = re.search(r'const TEMPLATE: &str = r#"(.*?)"#;', src, re.S).group(1)
guide = re.search(r'pub const GUIDE: &str =\s*"(.*?)";', src, re.S).group(1)
def enc(s):
    return "".join(chr(b) if (chr(b).isascii() and (chr(b).isalnum() or chr(b) in "-._~/")) else f"%{b:02X}" for b in s.encode())
def esc(s):
    return html.escape(s, quote=True).replace("&#x27;", "&#39;")
def fig(p):
    return f'<figure><a href="images/{enc(p)}" target="_blank"><img src="images/{enc(p)}" loading="lazy" alt="{esc(p)}"></a><figcaption>{esc(p)}</figcaption></figure>'
pairs = [(r["keeper"], r["rel_path"]) for r in sample]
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
cos = sorted(r["cosine"] for r in sample)
print(f"sampled {len(sample)}; cosine {cos[0]:.4f}..{cos[-1]:.4f}; images copied: {sum(1 for _ in (out / 'images').rglob('*.jpg'))}")
print("page:", out / "label.html")
