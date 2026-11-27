//! Union-find grouping of candidate pairs.

use crate::compare::Candidate;

/// Connected components of the candidate graph with at least 2 members.
/// Members are ascending; groups are ordered by their first member.
pub fn group(n: usize, candidates: &[Candidate]) -> Vec<Vec<usize>> {
    let mut uf = UnionFind::new(n);
    for c in candidates {
        uf.union(c.a, c.b);
    }
    // Members are visited in ascending order, so each group's members are
    // ascending and groups appear in order of their first member.
    let mut slot_of_root: Vec<Option<usize>> = vec![None; n];
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..n {
        let root = uf.find(i);
        if uf.size[root] < 2 {
            continue;
        }
        let slot = *slot_of_root[root].get_or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[slot].push(i);
    }
    groups
}

struct UnionFind {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl UnionFind {
    fn new(n: usize) -> Self {
        UnionFind {
            parent: (0..n).collect(),
            size: vec![1; n],
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        let mut root = x;
        while self.parent[root] != root {
            root = self.parent[root];
        }
        while self.parent[x] != root {
            let next = self.parent[x];
            self.parent[x] = root;
            x = next;
        }
        root
    }

    fn union(&mut self, a: usize, b: usize) {
        let (mut ra, mut rb) = (self.find(a), self.find(b));
        if ra == rb {
            return;
        }
        if self.size[ra] < self.size[rb] {
            std::mem::swap(&mut ra, &mut rb);
        }
        self.parent[rb] = ra;
        self.size[ra] += self.size[rb];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cand(a: usize, b: usize) -> Candidate {
        Candidate {
            a,
            b,
            cosine: 1.0,
            hamming: 0,
        }
    }

    #[test]
    fn chains_merge_into_one_group() {
        assert_eq!(group(4, &[cand(0, 1), cand(1, 2)]), vec![vec![0, 1, 2]]);
    }

    #[test]
    fn disjoint_pairs_and_singletons() {
        assert_eq!(group(6, &[cand(4, 5), cand(0, 2)]), vec![vec![0, 2], vec![4, 5]]);
    }

    #[test]
    fn no_candidates_no_groups() {
        assert!(group(3, &[]).is_empty());
    }
}
