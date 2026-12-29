//! Sparse symmetric equations of the strength calculations: a Cholesky decomposition inside the profile of the matrix.

/// Collects a symmetric stiffness matrix. Unknowns that are held are left out.
pub struct System {
    /// Number of each unknown in the matrix, or `None` when it is held
    slot: Vec<Option<usize>>,
    /// First column of each row, and the values from there to the diagonal
    first: Vec<usize>,
    rows: Vec<Vec<f64>>,
}

impl System {
    /// `groups` are the unknowns of each element, `held` the ones that stay at zero
    pub fn new(count: usize, groups: &[Vec<usize>], held: &[bool]) -> System {
        // Order of Cuthill and McKee: neighbours get near numbers, so the profile is small
        let mut near: Vec<Vec<usize>> = vec![vec![]; count];
        let mut of: Vec<Vec<usize>> = vec![vec![]; count];
        for (g, list) in groups.iter().enumerate() {
            for i in list {
                of[*i].push(g);
            }
        }
        for i in 0..count {
            let mut all: Vec<usize> = of[i].iter().flat_map(|g| &groups[*g]).copied().filter(|j| *j != i && !held[*j]).collect();
            all.sort_unstable();
            all.dedup();
            near[i] = all;
        }
        let walk = |start: usize, seen: &mut Vec<bool>| {
            let mut out = vec![start];
            seen[start] = true;
            let mut at = 0;
            while at < out.len() {
                let mut next: Vec<usize> = near[out[at]].iter().copied().filter(|j| !seen[*j]).collect();
                next.sort_by_key(|j| near[*j].len());
                for j in next {
                    seen[j] = true;
                    out.push(j);
                }
                at += 1;
            }
            out
        };
        let mut seen = held.to_vec();
        let mut order = vec![];
        for i in 0..count {
            if !seen[i] {
                // The last one of a walk is at the border, which is a good start
                let mut trial = seen.clone();
                let far = *walk(i, &mut trial).last().expect("it has the start");
                order.extend(walk(far, &mut seen));
            }
        }
        order.reverse();
        let mut slot = vec![None; count];
        for (n, i) in order.iter().enumerate() {
            slot[*i] = Some(n);
        }
        let mut first: Vec<usize> = (0..order.len()).collect();
        for g in groups {
            let used: Vec<usize> = g.iter().filter_map(|i| slot[*i]).collect();
            if let Some(low) = used.iter().min().copied() {
                for i in used {
                    first[i] = first[i].min(low);
                }
            }
        }
        let rows = first.iter().enumerate().map(|(i, f)| vec![0.0; i - f + 1]).collect();
        System { slot, first, rows }
    }

    /// Adds the matrix of an element, row after row
    pub fn add(&mut self, unknowns: &[usize], k: &[f64]) {
        let n = unknowns.len();
        for (a, i) in unknowns.iter().enumerate() {
            let Some(i) = self.slot[*i] else { continue };
            for (b, j) in unknowns.iter().enumerate() {
                if let Some(j) = self.slot[*j].filter(|j| *j <= i) {
                    self.rows[i][j - self.first[i]] += k[a * n + b];
                }
            }
        }
    }

    /// `None` when something can move without a force
    pub fn factor(mut self) -> Option<Factor> {
        let start: Vec<f64> = self.rows.iter().map(|r| r[r.len() - 1]).collect();
        for i in 0..self.rows.len() {
            let (before, rest) = self.rows.split_at_mut(i);
            let (row, low) = (&mut rest[0], self.first[i]);
            for j in low..i {
                let (other, first) = (&before[j], self.first[j]);
                let from = low.max(first);
                let sum: f64 = dot(&row[from - low..j - low], &other[from - first..j - first]);
                row[j - low] = (row[j - low] - sum) / other[j - first];
            }
            let last = row.len() - 1;
            let rest = row[last] - dot(&row[..last], &row[..last]);
            if !(rest > start[i].abs() * 1e-11) {
                return None;
            }
            row[last] = rest.sqrt();
        }
        Some(Factor { slot: self.slot, first: self.first, rows: self.rows })
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    // Eight sums, so the compiler can use wide registers
    let (x, y) = (a.as_chunks::<8>(), b.as_chunks::<8>());
    let mut sums = [0.0; 8];
    for (p, q) in x.0.iter().zip(y.0) {
        for i in 0..8 {
            sums[i] += p[i] * q[i];
        }
    }
    sums.iter().sum::<f64>() + x.1.iter().zip(y.1).map(|(p, q)| p * q).sum::<f64>()
}

pub struct Factor {
    slot: Vec<Option<usize>>,
    first: Vec<usize>,
    rows: Vec<Vec<f64>>,
}

impl Factor {
    /// Movement of each unknown under the forces
    pub fn solve(&self, forces: &[f64]) -> Vec<f64> {
        let mut x = vec![0.0; self.rows.len()];
        for (i, s) in self.slot.iter().enumerate() {
            if let Some(s) = s {
                x[*s] = forces[i];
            }
        }
        for i in 0..x.len() {
            let (row, f) = (&self.rows[i], self.first[i]);
            let last = row.len() - 1;
            x[i] = (x[i] - dot(&row[..last], &x[f..i])) / row[last];
        }
        for i in (0..x.len()).rev() {
            let (row, f) = (&self.rows[i], self.first[i]);
            let last = row.len() - 1;
            x[i] /= row[last];
            let v = x[i];
            for (k, r) in row[..last].iter().enumerate() {
                x[f + k] -= r * v;
            }
        }
        self.slot.iter().map(|s| s.map_or(0.0, |s| x[s])).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_springs() {
        // Five springs of 2 N/mm in a row, held at the start, with 6 N at the end: each one gets 3 mm longer
        let chain = [4usize, 1, 5, 0, 3, 2];
        let groups: Vec<Vec<usize>> = chain.windows(2).map(|w| w.to_vec()).collect();
        let mut held = [false; 6];
        held[4] = true;
        let mut s = System::new(6, &groups, &held);
        for g in &groups {
            s.add(g, &[2.0, -2.0, -2.0, 2.0]);
        }
        let mut f = [0.0; 6];
        f[2] = 6.0;
        let x = s.factor().unwrap().solve(&f);
        for (n, i) in chain.iter().enumerate() {
            assert!((x[*i] - 3.0 * n as f64).abs() < 1e-12, "{x:?}");
        }
        // Nothing holds it
        let mut s = System::new(6, &groups, &[false; 6]);
        for g in &groups {
            s.add(g, &[2.0, -2.0, -2.0, 2.0]);
        }
        assert!(s.factor().is_none());
    }
}
