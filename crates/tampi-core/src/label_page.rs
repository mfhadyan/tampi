//! The offline labelling page written by `tampi-bench pairs-suggest`.
//!
//! One self-contained HTML file: no external scripts, styles, fonts or URLs.
//! It shows one pair at a time, keeps answers in `localStorage`, and builds
//! `pairs.csv` in the browser. Image paths are relative to the page
//! (`images/<rel_path>`), so it works opened straight from disk.

/// The one-line labelling guide shown above the pairs.
pub const GUIDE: &str =
    "Duplicate: the same leaf or object, shot again. Different: another leaf, even if it looks alike.";

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Percent-encode a `/`-separated relative path for a URL.
fn percent_encode_path(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// FNV-1a over the pair list: a stable `localStorage` key per labelling session.
fn session_key(pairs: &[(String, String)]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (a, b) in pairs {
        for byte in a.bytes().chain(*b"\t").chain(b.bytes()).chain(*b"\n") {
            h ^= byte as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{h:016x}")
}

fn figure(path: &str) -> String {
    let (src, text) = (percent_encode_path(path), html_escape(path));
    format!(
        r#"<figure><a href="images/{src}" target="_blank"><img src="images/{src}" loading="lazy" alt="{text}"></a><figcaption>{text}</figcaption></figure>"#
    )
}

/// The labelling page for `pairs` (paths relative to `images/`, with `/`).
pub fn render(pairs: &[(String, String)]) -> String {
    let n = pairs.len();
    let mut sections = String::new();
    for (i, (a, b)) in pairs.iter().enumerate() {
        sections.push_str(&format!(
            "<section class=\"pair\" data-a=\"{}\" data-b=\"{}\" hidden>\n<p class=\"where\">Pair {} of {n}</p>\n<div class=\"images\">{}{}</div>\n</section>\n",
            html_escape(a),
            html_escape(b),
            i + 1,
            figure(a),
            figure(b),
        ));
    }
    TEMPLATE
        .replace("{{GUIDE}}", &html_escape(GUIDE))
        .replace("{{TOTAL}}", &n.to_string())
        .replace("{{KEY}}", &session_key(pairs))
        .replace("{{SECTIONS}}", &sections)
}

const TEMPLATE: &str = r#"<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Tampi · label pairs</title>
<style>
:root { color-scheme: light dark; --bg: #fafaf8; --fg: #1f1f1e; --muted: #6b6a66; --line: #d9d7d0; --accent: #2f6fd6; --chosen: #e6f0fb; }
@media (prefers-color-scheme: dark) { :root { --bg: #1c1c1b; --fg: #ecebe6; --muted: #a3a29c; --line: #3a3936; --accent: #7fb0f0; --chosen: #22344d; } }
* { box-sizing: border-box; }
body { margin: 0; padding: 12px 16px; font: 15px/1.5 system-ui, sans-serif; background: var(--bg); color: var(--fg); }
header { display: flex; align-items: baseline; gap: 16px; flex-wrap: wrap; }
h1 { font-size: 18px; font-weight: 600; margin: 0; }
#progress { margin: 0; font-weight: 600; }
#counts, .guide, .where, figcaption, #answer { color: var(--muted); font-size: 13px; margin: 0; }
.guide { margin: 4px 0 8px; }
.where { margin-bottom: 4px; }
.images { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 12px; }
figure { margin: 0; }
img { display: block; width: 100%; height: calc(100vh - 240px); min-height: 200px; object-fit: contain; background: var(--line); border-radius: 6px; }
figcaption { overflow-wrap: anywhere; margin-top: 4px; }
.actions { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin: 10px 0; }
button { font: inherit; padding: 8px 12px; border: 1px solid var(--line); border-radius: 6px; background: transparent; color: inherit; cursor: pointer; }
button:hover { border-color: var(--muted); }
button.chosen { background: var(--chosen); border-color: var(--accent); }
kbd { font: 12px ui-monospace, monospace; color: var(--muted); }
footer { display: flex; align-items: center; gap: 12px; flex-wrap: wrap; }
#answer { flex: 1; text-align: center; }
#done { color: var(--accent); margin: 8px 0 0; }
</style>
</head>
<body>
<header>
<h1>Label pairs</h1>
<p id="progress">0 / {{TOTAL}} labelled</p>
<p id="counts"></p>
</header>
<p class="guide">{{GUIDE}}</p>
<main>
{{SECTIONS}}</main>
<div class="actions">
<button type="button" data-label="dup">Duplicate <kbd>D</kbd></button>
<button type="button" data-label="not_dup">Different <kbd>N</kbd></button>
<button type="button" data-label="skip">Skip <kbd>S</kbd></button>
</div>
<footer>
<button type="button" id="prev">&larr; Previous</button>
<span id="answer"></span>
<button type="button" id="next">Next &rarr;</button>
<button type="button" id="download">Download pairs.csv</button>
</footer>
<p id="done" hidden>All pairs answered. Download pairs.csv.</p>
<script>
"use strict";
const KEY = "tampi-labels-{{KEY}}";
const NAMES = { dup: "Duplicate", not_dup: "Different", skip: "Skipped" };
const pairs = Array.from(document.querySelectorAll("section.pair"));
let labels = {};
try { labels = JSON.parse(localStorage.getItem(KEY) || "{}") || {}; } catch (e) { labels = {}; }
const open = () => pairs.findIndex((_, i) => !(i in labels));
let current = Math.max(0, open());

function save() {
  try { localStorage.setItem(KEY, JSON.stringify(labels)); } catch (e) { /* answers stay in this tab only */ }
}

function show() {
  pairs.forEach((p, i) => { p.hidden = i !== current; });
  const values = Object.values(labels);
  const count = (l) => values.filter((v) => v === l).length;
  document.getElementById("progress").textContent = values.length + " / " + pairs.length + " labelled";
  document.getElementById("counts").textContent =
    count("dup") + " duplicate · " + count("not_dup") + " different · " + count("skip") + " skipped";
  const l = labels[current];
  document.getElementById("answer").textContent = l ? "Your answer: " + NAMES[l] : "";
  document.querySelectorAll("[data-label]").forEach((b) => b.classList.toggle("chosen", b.dataset.label === l));
  document.getElementById("done").hidden = values.length < pairs.length;
}

function label(l) {
  if (pairs.length === 0) return;
  labels[current] = l;
  save();
  if (current < pairs.length - 1) current += 1;
  else if (open() !== -1) current = open();
  show();
}

function move(step) {
  current = Math.min(pairs.length - 1, Math.max(0, current + step));
  show();
}

function download() {
  const rows = ["path_a,path_b,label"];
  pairs.forEach((p, i) => {
    const l = labels[i];
    if (l === "dup" || l === "not_dup") rows.push(p.dataset.a + "," + p.dataset.b + "," + l);
  });
  const a = document.createElement("a");
  a.href = URL.createObjectURL(new Blob([rows.join("\n") + "\n"], { type: "text/csv" }));
  a.download = "pairs.csv";
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 1000);
}

document.addEventListener("keydown", (e) => {
  if (e.ctrlKey || e.metaKey || e.altKey) return;
  const k = e.key.toLowerCase();
  if (k === "d") label("dup");
  else if (k === "n") label("not_dup");
  else if (k === "s") label("skip");
  else if (e.key === "ArrowLeft") move(-1);
  else if (e.key === "ArrowRight") move(1);
  else return;
  e.preventDefault();
});
document.querySelectorAll("[data-label]").forEach((b) => b.addEventListener("click", () => label(b.dataset.label)));
document.getElementById("prev").addEventListener("click", () => move(-1));
document.getElementById("next").addEventListener("click", () => move(1));
document.getElementById("download").addEventListener("click", download);
show();
</script>
</body>
</html>
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_page_encodes_paths_with_spaces() {
        let html = render(&[("Brown spot/a b.jpg".into(), "Brown spot/c&d.jpg".into())]);
        assert!(html.contains(r#"src="images/Brown%20spot/a%20b.jpg""#), "{html}");
        assert!(html.contains("Brown spot/c&amp;d.jpg"));
        assert!(html.contains(r#"href="images/Brown%20spot/c%26d.jpg""#));
        assert!(html.contains("Download pairs.csv") && html.contains("path_a,path_b,label"));
        assert!(!html.contains("http://") && !html.contains("https://"));
    }

    #[test]
    fn label_page_storage_key_depends_on_the_pairs() {
        let one = render(&[("a/1.jpg".into(), "a/2.jpg".into())]);
        let two = render(&[("a/1.jpg".into(), "a/3.jpg".into())]);
        let key = |h: &str| h.split("tampi-labels-").nth(1).unwrap()[..16].to_string();
        assert_ne!(key(&one), key(&two));
        assert_eq!(key(&one), key(&render(&[("a/1.jpg".into(), "a/2.jpg".into())])));
    }
}
