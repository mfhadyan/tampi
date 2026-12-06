//! `tampi-bench pairs-suggest`: propose pairs for the owner to label, copy
//! only their images out of the dataset, and write the labelling page.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use tampi_core::calibrate::parse_pairs;
use tampi_core::encoder::{Embedding, Encoder};
use tampi_core::onnx::OnnxEncoder;
use tampi_core::pipeline::{Mode, extract_features};
use tampi_core::presets::BALANCED;
use tampi_core::scan::scan;
use tampi_core::suggest::{shuffle, suggest_hard_pairs, suggest_pairs};
use tampi_core::{Error, Result, label_page};

use crate::paths::{default_model, is_inside};
use crate::run::ProgressPrinter;

fn invalid(path: &Path, msg: String) -> Error {
    Error::Io { path: path.to_path_buf(), source: std::io::Error::new(std::io::ErrorKind::InvalidInput, msg) }
}

fn io_err(path: &Path) -> impl FnOnce(std::io::Error) -> Error + '_ {
    move |source| Error::Io { path: path.to_path_buf(), source }
}

/// `base` joined with a `/`-separated relative path, one component at a time.
fn join_rel(base: &Path, rel: &str) -> PathBuf {
    let mut p = base.to_path_buf();
    p.extend(rel.split('/'));
    p
}

/// Copy `src` to `dst` without ever replacing a file: an identical file
/// already there is kept, a different one is an error.
fn copy_new(src: &Path, dst: &Path) -> Result<()> {
    let bytes = std::fs::read(src).map_err(io_err(src))?;
    if let Some(parent) = dst.parent() {
        std::fs::create_dir_all(parent).map_err(io_err(parent))?;
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(dst) {
        Ok(mut f) => f.write_all(&bytes).map_err(io_err(dst)),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if std::fs::read(dst).map_err(io_err(dst))? == bytes {
                Ok(())
            } else {
                Err(invalid(dst, "a different file is already there; use a new --out".into()))
            }
        }
        Err(e) => Err(io_err(dst)(e)),
    }
}

fn write_new(path: &Path, text: &str) -> Result<()> {
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(io_err(path))?;
    f.write_all(text.as_bytes()).map_err(io_err(path))
}

/// Which pairs to propose.
pub enum Round {
    /// Neighbours in file order and look-alikes.
    First,
    /// Far-apart look-alikes and hash-near pairs, skipping the pairs in `exclude`.
    Hard { exclude: Option<PathBuf> },
}

/// `(a, b)` with `a <= b`, so a pair matches in either order.
fn key(a: &str, b: &str) -> (String, String) {
    if a <= b { (a.to_string(), b.to_string()) } else { (b.to_string(), a.to_string()) }
}

#[allow(clippy::too_many_arguments)]
pub fn cmd_pairs_suggest(
    root: PathBuf,
    out: PathBuf,
    per_class: usize,
    classes: Vec<String>,
    seed: u64,
    round: Round,
    model: Option<PathBuf>,
    mode: Mode,
) -> Result<()> {
    // Checks that need no model. Nothing is ever written inside the dataset root.
    if is_inside(&out, &root) {
        return Err(invalid(&out, "--out is inside the dataset root; choose a folder outside it".into()));
    }
    if is_inside(&root, &out.join("images")) {
        return Err(invalid(&out, "the dataset root is inside <out>/images; choose another --out".into()));
    }
    for name in ["pairs-todo.csv", "label.html"] {
        let p = out.join(name);
        if p.exists() {
            return Err(invalid(
                &p,
                "already exists; an earlier labelling session may be in progress, so use a new --out".into(),
            ));
        }
    }
    let labelled: HashSet<(String, String)> = match &round {
        Round::Hard { exclude: Some(file) } => {
            let text = std::fs::read_to_string(file).map_err(io_err(file))?;
            parse_pairs(&text)?.iter().map(|p| key(&p.a, &p.b)).collect()
        }
        _ => HashSet::new(),
    };
    let selected = if classes.is_empty() { None } else { Some(classes) };
    let scanned = scan(&root, selected.as_deref())?;
    if let Some(bad) = scanned.images.iter().find(|e| e.rel_path.contains([',', '"', '\n', '\r'])) {
        return Err(invalid(
            &bad.abs_path,
            "file names with commas, quotes or line breaks cannot go into pairs.csv; rename it or leave its class out"
                .into(),
        ));
    }

    let model = model.unwrap_or_else(default_model);
    let mut encoder = OnnxEncoder::new(&model, mode.intra_threads())?;
    eprintln!("model {} ({})", model.display(), encoder.model_id());
    let printer = ProgressPrinter::new();
    let features = extract_features(
        &scanned.images,
        &mut encoder,
        mode,
        &|p| printer.on_progress(p),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )?;

    let wanted: Vec<&str> = scanned
        .classes
        .iter()
        .map(|c| c.name.as_str())
        .filter(|name| selected.as_ref().is_none_or(|sel| sel.iter().any(|s| s == name)))
        .collect();
    let mut pairs: Vec<(String, String)> = Vec::new();
    let mut used_classes = 0;
    for (k, class) in wanted.iter().enumerate() {
        let mut names: Vec<String> = Vec::new();
        let mut embeddings: Vec<Embedding> = Vec::new();
        let mut hashes: Vec<u64> = Vec::new();
        for (entry, f) in scanned.images.iter().zip(&features) {
            if entry.class == *class
                && let Ok(f) = f
            {
                names.push(entry.rel_path.clone());
                embeddings.push(f.embedding);
                hashes.push(f.dhash);
            }
        }
        let suggested = match &round {
            Round::First => suggest_pairs(&names, &embeddings, per_class, seed.wrapping_add(k as u64)),
            Round::Hard { .. } => {
                let index: HashMap<&str, usize> = names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
                let exclude: HashSet<(usize, usize)> = labelled
                    .iter()
                    .filter_map(|(a, b)| Some((*index.get(a.as_str())?, *index.get(b.as_str())?)))
                    .map(|(a, b)| if a < b { (a, b) } else { (b, a) })
                    .collect();
                suggest_hard_pairs(&names, &embeddings, &hashes, per_class, BALANCED.embed, &exclude)
            }
        };
        if !suggested.is_empty() {
            used_classes += 1;
        }
        pairs.extend(suggested.into_iter().map(|p| (names[p.a].clone(), names[p.b].clone())));
    }
    shuffle(&mut pairs, seed);

    let images_out = out.join("images");
    let mut involved: Vec<&str> = pairs.iter().flat_map(|(a, b)| [a.as_str(), b.as_str()]).collect();
    involved.sort_unstable();
    involved.dedup();
    for rel in &involved {
        copy_new(&join_rel(&root, rel), &join_rel(&images_out, rel))?;
    }
    let mut todo = String::from("path_a,path_b,label\n");
    for (a, b) in &pairs {
        todo.push_str(&format!("{a},{b},\n"));
    }
    write_new(&out.join("pairs-todo.csv"), &todo)?;
    let page = out.join("label.html");
    write_new(&page, &label_page::render(&pairs))?;
    println!("suggested {} pairs from {} classes; open {}", pairs.len(), used_classes, page.display());
    Ok(())
}
