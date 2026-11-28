//! Pair suggestions for the owner's labelling session (`tampi-bench pairs-suggest`).
//!
//! Per class, half the pairs are neighbours in natural file-name order
//! (likely repeat shots, chosen without the model); the rest are look-alikes:
//! each image's most similar image at least [`MIN_LOOK_ALIKE_GAP`] positions
//! away, the hard-negative candidates.

use std::cmp::Ordering;
use std::collections::HashSet;

use rayon::prelude::*;

use crate::encoder::{Embedding, cosine};

/// Look-alike partners are at least this many positions apart in natural order.
pub const MIN_LOOK_ALIKE_GAP: usize = 3;

/// Compare file names with digit runs as numbers: `blast_2` < `blast_10`.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        match (x.first(), y.first()) {
            (None, None) => return a.cmp(b),
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(cx), Some(cy)) if cx.is_ascii_digit() && cy.is_ascii_digit() => {
                let dx = x.iter().take_while(|c| c.is_ascii_digit()).count();
                let dy = y.iter().take_while(|c| c.is_ascii_digit()).count();
                let (nx, ny) = (trim_zeros(&x[..dx]), trim_zeros(&y[..dy]));
                let ord = nx.len().cmp(&ny.len()).then_with(|| nx.cmp(ny));
                if ord != Ordering::Equal {
                    return ord;
                }
                x = &x[dx..];
                y = &y[dy..];
            }
            (Some(cx), Some(cy)) => {
                if cx != cy {
                    return cx.cmp(cy);
                }
                x = &x[1..];
                y = &y[1..];
            }
        }
    }
}

fn trim_zeros(digits: &[u8]) -> &[u8] {
    let zeros = digits.iter().take_while(|&&c| c == b'0').count();
    &digits[zeros..]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairSource {
    Sequence,
    LookAlike,
}

/// A suggested pair: indices into the `names` given to [`suggest_pairs`], `a < b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suggested {
    pub a: usize,
    pub b: usize,
    pub source: PairSource,
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Fisher–Yates shuffle driven by SplitMix64: the same seed gives the same order.
pub fn shuffle<T>(items: &mut [T], seed: u64) {
    let mut state = seed;
    for i in (1..items.len()).rev() {
        let j = (splitmix64(&mut state) % (i as u64 + 1)) as usize;
        items.swap(i, j);
    }
}

fn ordered(a: usize, b: usize) -> (usize, usize) {
    if a < b { (a, b) } else { (b, a) }
}

/// Suggest up to `per_class` pairs from one class. `names` are the class's
/// rel_paths and `embeddings` are index-aligned with them. Returns the
/// sequence pairs first (in their shuffled pick order), then the look-alike
/// pairs by descending cosine. A class with fewer than 4 images gives only
/// sequence pairs.
pub fn suggest_pairs(names: &[String], embeddings: &[Embedding], per_class: usize, seed: u64) -> Vec<Suggested> {
    assert_eq!(names.len(), embeddings.len(), "names and embeddings differ in length");
    let n = names.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&i, &j| natural_cmp(&names[i], &names[j]));

    let mut neighbours: Vec<(usize, usize)> = order.windows(2).map(|w| ordered(w[0], w[1])).collect();
    shuffle(&mut neighbours, seed);
    let mut out: Vec<Suggested> = neighbours
        .into_iter()
        .take(per_class / 2)
        .map(|(a, b)| Suggested { a, b, source: PairSource::Sequence })
        .collect();
    if n < 4 {
        return out;
    }

    let mut chosen: HashSet<(usize, usize)> = out.iter().map(|p| (p.a, p.b)).collect();
    let mut look: Vec<(f32, usize, usize)> = (0..n)
        .into_par_iter()
        .filter_map(|p| {
            let i = order[p];
            (0..n)
                .filter(|&q| p.abs_diff(q) >= MIN_LOOK_ALIKE_GAP)
                .map(|q| (cosine(&embeddings[i], &embeddings[order[q]]), order[q]))
                .fold(None, |best: Option<(f32, usize)>, (c, j)| match best {
                    Some((bc, _)) if bc >= c => best,
                    _ => Some((c, j)),
                })
                .map(|(c, j)| {
                    let (a, b) = ordered(i, j);
                    (c, a, b)
                })
        })
        .collect();
    look.sort_by(|x, y| y.0.total_cmp(&x.0).then((x.1, x.2).cmp(&(y.1, y.2))));
    for (_, a, b) in look {
        if out.len() >= per_class {
            break;
        }
        if chosen.insert((a, b)) {
            out.push(Suggested { a, b, source: PairSource::LookAlike });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::EMBED_DIM;

    #[test]
    fn natural_order_compares_numbers() {
        let mut v = vec!["blast_10.jpg", "blast_2.jpg", "blast_1.jpg", "a2b10", "a2b9"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, ["a2b9", "a2b10", "blast_1.jpg", "blast_2.jpg", "blast_10.jpg"]);
    }

    #[test]
    fn suggestions_mix_sequence_and_look_alikes() {
        // c/img_1..img_10 in natural order; img_k is the unit vector at dim k,
        // except img_9, an exact copy of img_1 eight positions away.
        let names: Vec<String> = (1..=10).map(|k| format!("c/img_{k}.jpg")).collect();
        let embeddings: Vec<Embedding> = (1..=10)
            .map(|k| {
                let mut e = [0.0; EMBED_DIM];
                e[if k == 9 { 1 } else { k }] = 1.0;
                e
            })
            .collect();
        let s = suggest_pairs(&names, &embeddings, 6, 42);
        assert_eq!(s.len(), 6);
        assert_eq!(s.iter().filter(|p| p.source == PairSource::Sequence).count(), 3);
        assert!(s.iter().filter(|p| p.source == PairSource::Sequence).all(|p| p.b == p.a + 1));
        let first_look = s.iter().find(|p| p.source == PairSource::LookAlike).unwrap();
        assert_eq!((first_look.a, first_look.b), (0, 8));
        assert_eq!(s, suggest_pairs(&names, &embeddings, 6, 42));
        let mut set = std::collections::HashSet::new();
        assert!(s.iter().all(|p| set.insert((p.a, p.b))));
    }

    #[test]
    fn small_classes_give_only_sequence_pairs() {
        let names: Vec<String> = ["x/b.jpg", "x/a.jpg", "x/c.jpg"].map(String::from).to_vec();
        let embeddings = vec![[0.0; EMBED_DIM]; 3];
        let s = suggest_pairs(&names, &embeddings, 16, 1);
        // natural order a(1), b(0), c(2): neighbours (0,1) and (0,2)
        let mut got: Vec<(usize, usize)> = s.iter().map(|p| (p.a, p.b)).collect();
        got.sort();
        assert_eq!(got, vec![(0, 1), (0, 2)]);
        assert!(s.iter().all(|p| p.source == PairSource::Sequence));
    }

    #[test]
    fn shuffle_is_seeded() {
        let mut a: Vec<u32> = (0..20).collect();
        let mut b = a.clone();
        shuffle(&mut a, 7);
        shuffle(&mut b, 7);
        assert_eq!(a, b);
        assert_ne!(a, (0..20).collect::<Vec<_>>());
        let mut sorted = a.clone();
        sorted.sort();
        assert_eq!(sorted, (0..20).collect::<Vec<_>>());
    }
}
