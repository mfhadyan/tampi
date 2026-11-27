//! Candidate duplicate pairs: `cosine ≥ T_embed` OR `hamming ≤ T_hash`.

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::encoder::{Embedding, cosine};
use crate::features::hamming;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Thresholds {
    pub embed: f32,
    pub hash: u32,
}

impl Default for Thresholds {
    /// Placeholders until M1 calibrates them (SPEC §6).
    fn default() -> Self {
        Thresholds { embed: 0.92, hash: 4 }
    }
}

/// A candidate pair of image indices, `a < b`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Candidate {
    pub a: usize,
    pub b: usize,
    pub cosine: f32,
    pub hamming: u32,
}

pub fn find_candidates(
    embeddings: &[Embedding],
    hashes: &[u64],
    class_ids: &[u32],
    cross_class: bool,
    t: Thresholds,
) -> Vec<Candidate> {
    let n = embeddings.len();
    assert!(
        hashes.len() == n && class_ids.len() == n,
        "embeddings, hashes and class_ids differ in length"
    );
    let mut out: Vec<Candidate> = (0..n)
        .into_par_iter()
        .flat_map_iter(|a| {
            (a + 1..n).filter_map(move |b| {
                if !cross_class && class_ids[a] != class_ids[b] {
                    return None;
                }
                let hamming = hamming(hashes[a], hashes[b]);
                let cosine = cosine(&embeddings[a], &embeddings[b]);
                (cosine >= t.embed || hamming <= t.hash).then_some(Candidate { a, b, cosine, hamming })
            })
        })
        .collect();
    out.sort_by_key(|c| (c.a, c.b));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encoder::{EMBED_DIM, l2_normalize};

    fn unit(parts: &[(usize, f32)]) -> Embedding {
        let mut e = [0.0; EMBED_DIM];
        for &(i, v) in parts {
            e[i] = v;
        }
        l2_normalize(&mut e);
        e
    }
    fn pairs(c: &[Candidate]) -> Vec<(usize, usize)> {
        c.iter().map(|c| (c.a, c.b)).collect()
    }

    #[test]
    fn defaults_match_spec() {
        assert_eq!(Thresholds::default(), Thresholds { embed: 0.92, hash: 4 });
    }

    #[test]
    fn cosine_rule() {
        let a = unit(&[(0, 1.0)]);
        let b = unit(&[(0, 0.95), (1, 0.312_25)]); // cos(a,b) = 0.95
        let c = unit(&[(0, 0.90), (2, 0.435_89)]); // cos(a,c) = 0.90, cos(b,c) = 0.855
        let h = [0u64, u64::MAX, 0x5555_5555_5555_5555];
        let got = find_candidates(&[a, b, c], &h, &[0, 0, 0], false, Thresholds::default());
        assert_eq!(pairs(&got), vec![(0, 1)]);
        assert!((got[0].cosine - 0.95).abs() < 1e-4);
        assert_eq!(got[0].hamming, 64);
    }

    #[test]
    fn hash_rule_is_inclusive() {
        let e = [unit(&[(0, 1.0)]), unit(&[(1, 1.0)]), unit(&[(2, 1.0)])]; // orthogonal
        let h = [0u64, 0b1111, 0b1_1111_0000_0000]; // 0–1: 4 bits, 0–2: 5, 1–2: 9
        assert_eq!(
            pairs(&find_candidates(&e, &h, &[0, 0, 0], false, Thresholds::default())),
            vec![(0, 1)]
        );
    }

    #[test]
    fn classes_gate_pairs_unless_cross_class() {
        let e = unit(&[(0, 1.0)]);
        let h = [7u64; 3];
        let t = Thresholds::default();
        assert_eq!(
            pairs(&find_candidates(&[e, e, e], &h, &[0, 1, 1], false, t)),
            vec![(1, 2)]
        );
        assert_eq!(
            pairs(&find_candidates(&[e, e, e], &h, &[0, 1, 1], true, t)),
            vec![(0, 1), (0, 2), (1, 2)]
        );
    }

    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            self.0
        }
        /// Uniform in [-1, 1).
        fn unit_f32(&mut self) -> f32 {
            ((self.next() >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
        }
    }

    #[test]
    fn parallel_result_matches_naive_loop() {
        let mut rng = Lcg(42);
        let mut embeddings: Vec<Embedding> = Vec::new();
        let mut hashes = Vec::new();
        while embeddings.len() < 300 {
            let mut e = [0.0f32; EMBED_DIM];
            e.iter_mut().for_each(|v| *v = rng.unit_f32());
            l2_normalize(&mut e);
            let i = embeddings.len();
            embeddings.push(e);
            hashes.push(rng.next());
            if i.is_multiple_of(10) && embeddings.len() < 300 {
                let mut near = e;
                for _ in 0..5 {
                    let d = (rng.next() % EMBED_DIM as u64) as usize;
                    near[d] += 0.01;
                }
                l2_normalize(&mut near);
                embeddings.push(near);
                hashes.push(rng.next());
            }
        }
        let class_ids: Vec<u32> = (0..300).map(|i| (i % 3) as u32).collect();
        let t = Thresholds::default();
        for cross_class in [false, true] {
            let mut expected = Vec::new();
            for a in 0..300 {
                for b in a + 1..300 {
                    if !cross_class && class_ids[a] != class_ids[b] {
                        continue;
                    }
                    let (cos, ham) = (cosine(&embeddings[a], &embeddings[b]), hamming(hashes[a], hashes[b]));
                    if cos >= t.embed || ham <= t.hash {
                        expected.push(Candidate {
                            a,
                            b,
                            cosine: cos,
                            hamming: ham,
                        });
                    }
                }
            }
            let got = find_candidates(&embeddings, &hashes, &class_ids, cross_class, t);
            assert_eq!(got, expected, "cross_class = {cross_class}");
            if cross_class {
                assert!(expected.len() >= 25, "near copies should pair up: {}", expected.len());
            }
        }
    }
}
