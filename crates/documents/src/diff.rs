//! Finds what two lists share. Knows nothing of documents.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::LazyLock;

/// How many differences we look for with the exact way. It needs time and memory for the square of this.
const MAX_EDITS: usize = 800;
/// Two lists that are longer than this are compared only around the same height.
const BAND: usize = 64;

/// We compare long things by a number made of them. It's different every time the program starts, so nobody can make a
/// file in which two different words get the same number.
pub fn hash(of: impl Hash) -> u64 {
    static KEY: LazyLock<RandomState> = LazyLock::new(RandomState::new);
    KEY.hash_one(of)
}

/// The same things in the same order, as places in both lists.
pub fn align<T: Copy + Eq + Hash>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    // From a0 to a1 and from b0 to b1 still has to be done
    let mut todo = vec![(0, a.len(), 0, b.len(), 0)];
    while let Some((mut a0, mut a1, mut b0, mut b1, round)) = todo.pop() {
        while a0 < a1 && b0 < b1 && a[a0] == b[b0] {
            pairs.push((a0, b0));
            (a0, b0) = (a0 + 1, b0 + 1);
        }
        while a0 < a1 && b0 < b1 && a[a1 - 1] == b[b1 - 1] {
            (a1, b1) = (a1 - 1, b1 - 1);
            pairs.push((a1, b1));
        }
        if a0 == a1 || b0 == b1 {
            continue;
        }
        let (x, y) = (&a[a0..a1], &b[b0..b1]);
        let shift = |(i, j): (usize, usize)| (a0 + i, b0 + j);
        let short = x.len() + y.len() <= MAX_EDITS;
        if !short && round < 12 {
            let sure = anchors(x, y);
            if !sure.is_empty() {
                let (mut i, mut j) = (a0, b0);
                for (p, q) in sure.into_iter().map(shift) {
                    pairs.push((p, q));
                    todo.push((i, p, j, q, round + 1));
                    (i, j) = (p + 1, q + 1);
                }
                todo.push((i, a1, j, b1, round + 1));
                continue;
            }
        }
        let found = myers(x, y).unwrap_or_else(|| rough(x, y));
        pairs.extend(found.into_iter().map(shift));
    }
    pairs.sort_unstable();
    pairs
}

/// Things that are in both lists exactly once, as many as stand in the same order.
fn anchors<T: Copy + Eq + Hash>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let mut seen: HashMap<T, (u32, usize, u32, usize)> = HashMap::new();
    for (i, t) in a.iter().enumerate() {
        let s = seen.entry(*t).or_default();
        (s.0, s.1) = (s.0.saturating_add(1), i);
    }
    for (j, t) in b.iter().enumerate() {
        if let Some(s) = seen.get_mut(t) {
            (s.2, s.3) = (s.2.saturating_add(1), j);
        }
    }
    let mut once: Vec<_> = seen
        .into_values()
        .filter(|s| s.0 == 1 && s.2 == 1)
        .map(|s| (s.1, s.3))
        .collect();
    once.sort_unstable();
    rising(&once)
}

/// The longest row in which the second number goes up too.
fn rising(all: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ends: Vec<usize> = Vec::new();
    let mut before = vec![usize::MAX; all.len()];
    for (i, p) in all.iter().enumerate() {
        let at = ends.partition_point(|&e| all[e].1 < p.1);
        if at > 0 {
            before[i] = ends[at - 1];
        }
        if at == ends.len() {
            ends.push(i);
        } else {
            ends[at] = i;
        }
    }
    let (mut row, mut next) = (Vec::new(), ends.last().copied());
    while let Some(i) = next {
        row.push(all[i]);
        next = Some(before[i]).filter(|&b| b != usize::MAX);
    }
    row.reverse();
    row
}

/// The way of Eugene Myers: the fewest differences. None: there are too many.
fn myers<T: Eq>(a: &[T], b: &[T]) -> Option<Vec<(usize, usize)>> {
    let (n, m) = (a.len() as i32, b.len() as i32);
    let max = (a.len() + b.len()).min(MAX_EDITS) as i32;
    let mid = max + 1;
    let mut v = vec![0i32; 2 * mid as usize + 1];
    let mut trace: Vec<Vec<i32>> = Vec::new();
    for d in 0..=max {
        trace.push(v[(mid - d) as usize..=(mid + d) as usize].to_vec());
        for k in (-d..=d).step_by(2) {
            let i = (mid + k) as usize;
            let down = k == -d || k != d && v[i - 1] < v[i + 1];
            let mut x = if down { v[i + 1] } else { v[i - 1] + 1 };
            while x < n && x - k < m && a[x as usize] == b[(x - k) as usize] {
                x += 1;
            }
            v[i] = x;
            if x < n || x - k < m {
                continue;
            }
            return Some(back(&trace, n, m));
        }
    }
    None
}

/// From the end to the start, along the way that was found.
fn back(trace: &[Vec<i32>], mut x: i32, mut y: i32) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for d in (0..trace.len() as i32).rev() {
        let k = x - y;
        let v = |k: i32| {
            let i = usize::try_from(k + d).ok();
            i.and_then(|i| trace[d as usize].get(i))
                .copied()
                .unwrap_or(-1)
        };
        let down = k == -d || k != d && v(k - 1) < v(k + 1);
        let (px, py) = match () {
            () if d == 0 => (0, 0),
            () if down => (v(k + 1), v(k + 1) - k - 1),
            () => (v(k - 1), v(k - 1) - k + 1),
        };
        while x > px && y > py {
            (x, y) = (x - 1, y - 1);
            pairs.push((x as usize, y as usize));
        }
        (x, y) = (px, py);
    }
    pairs
}

/// For long lists that have hardly anything in common: takes the first that fits, not far away.
fn rough<T: Copy + Eq + Hash>(a: &[T], b: &[T]) -> Vec<(usize, usize)> {
    let mut places: HashMap<T, Vec<usize>> = HashMap::new();
    for (j, t) in b.iter().enumerate() {
        places.entry(*t).or_default().push(j);
    }
    let (mut pairs, mut from) = (Vec::new(), 0);
    for (i, t) in a.iter().enumerate() {
        let Some(p) = places.get(t) else { continue };
        let next = p.get(p.partition_point(|&j| j < from));
        if let Some(&j) = next.filter(|&&j| j < from + 50) {
            pairs.push((i, j));
            from = j + 1;
        }
    }
    pairs
}

/// Puts things together that look alike, in the same order. `alike` says how much, from 0 to 1. 0: never.
pub fn pair(n: usize, m: usize, alike: impl Fn(usize, usize) -> f32) -> Vec<(usize, usize)> {
    if n == 0 || m == 0 {
        return Vec::new();
    }
    // For each i only the j around the same height, so long lists take no more time than short ones
    let wide = m.min(2 * BAND);
    let low = |i: usize| (i * m / n).saturating_sub(BAND).min(m - wide);
    let mut best = vec![0f32; m + 1];
    // 0: not i, 1: not j, 2: together
    let mut how = vec![0u8; n * wide];
    for i in 0..n {
        let lo = low(i);
        let mut corner = best[lo];
        for w in 0..wide {
            let j = lo + w;
            let up = best[j + 1];
            let score = alike(i, j);
            let both = if score > 0.0 { corner + score } else { -1.0 };
            let (value, choice) = match () {
                () if both > up && both > best[j] => (both, 2),
                () if best[j] > up => (best[j], 1),
                () => (up, 0),
            };
            corner = up;
            best[j + 1] = value;
            how[i * wide + w] = choice;
        }
        // The next one can look a bit further
        let last = best[lo + wide];
        best[lo + wide..=low((i + 1).min(n - 1)) + wide].fill(last);
    }
    let (mut pairs, mut j) = (Vec::new(), m);
    for i in (0..n).rev() {
        let lo = low(i);
        j = j.min(lo + wide);
        while j > lo {
            match how[i * wide + j - 1 - lo] {
                0 => break,
                1 => j -= 1,
                _ => {
                    j -= 1;
                    pairs.push((i, j));
                    break;
                }
            }
        }
    }
    pairs.reverse();
    pairs
}

/// The places between pairs: from where to where in both lists. Also before the first and after the last.
pub fn gaps(
    pairs: &[(usize, usize)],
    n: usize,
    m: usize,
) -> Vec<(std::ops::Range<usize>, std::ops::Range<usize>)> {
    let (mut all, mut i, mut j) = (Vec::new(), 0, 0);
    for &(p, q) in pairs.iter().chain(&[(n, m)]) {
        if i < p || j < q {
            all.push((i..p, j..q));
        }
        (i, j) = (p + 1, q + 1);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn random(n: usize, kinds: u64, seed: &mut u64) -> Vec<u64> {
        let next = |_| {
            *seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (*seed >> 33) % kinds
        };
        (0..n).map(next).collect()
    }

    /// The slow way everyone knows, to check the others with.
    fn best(a: &[u64], b: &[u64]) -> usize {
        let mut row = vec![0; b.len() + 1];
        for x in a {
            let mut corner = 0;
            for (j, y) in b.iter().enumerate() {
                let up = row[j + 1];
                row[j + 1] = if x == y { corner + 1 } else { up.max(row[j]) };
                corner = up;
            }
        }
        row[b.len()]
    }

    fn check(a: &[u64], b: &[u64], pairs: &[(usize, usize)]) {
        assert!(pairs.iter().all(|&(i, j)| a[i] == b[j]));
        assert!(pairs.windows(2).all(|w| w[0].0 < w[1].0 && w[0].1 < w[1].1));
    }

    #[test]
    fn finds_the_most_in_common() {
        let mut seed = 5;
        for round in 0..400 {
            let kinds = 2 + round % 9;
            let a = random(round as usize % 37, kinds, &mut seed);
            let b = random(round as usize * 7 % 41, kinds, &mut seed);
            let pairs = align(&a, &b);
            check(&a, &b, &pairs);
            assert_eq!(pairs.len(), best(&a, &b), "{a:?} {b:?}");
        }
    }

    #[test]
    fn long_lists_stay_fast() {
        let mut seed = 9;
        for kinds in [2, 1000, u64::MAX] {
            let a = random(200_000, kinds, &mut seed);
            let mut b = a.clone();
            b.splice(50_000..50_010, [1, 2, 3]);
            let pairs = align(&a, &b);
            check(&a, &b, &pairs);
            assert!(pairs.len() >= 199_980, "{}", pairs.len());
            let other = random(200_000, kinds, &mut seed);
            check(&a, &other, &align(&a, &other));
        }
    }

    #[test]
    fn pairs_what_looks_alike() {
        let alike = |a: &[i32], b: &[i32]| {
            let close = |i: usize, j: usize| 1.0 - (a[i] - b[j]).abs() as f32 / 10.0;
            pair(a.len(), b.len(), |i, j| close(i, j).max(0.0))
        };
        assert_eq!(alike(&[10, 50, 90], &[11, 30, 89]), [(0, 0), (2, 2)]);
        assert_eq!(alike(&[50], &[10, 51, 90]), [(0, 1)]);
        let a: Vec<i32> = (0..1000).map(|i| i * 100).collect();
        let b: Vec<i32> = a[20..].iter().map(|x| x + 1).collect();
        let pairs = alike(&a, &b);
        assert_eq!(pairs.len(), 980);
        assert!(pairs.iter().all(|&(i, j)| i == j + 20));
    }
}
