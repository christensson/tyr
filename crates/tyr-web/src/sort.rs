//! Stable sorts through one copy of the standard library's sort. `slice::sort_by` copies
//! the whole sort (about 3 KB of wasm) for every element type and comparison it is called
//! with; these sort the positions, through a comparison behind a reference, and then move
//! the elements: the same order as `sort_by`, equal elements keeping theirs.

use std::cmp::Ordering;

/// Sort `v` by `cmp`, stably, as `v.sort_by(cmp)` does.
pub fn by<T>(v: &mut [T], cmp: impl Fn(&T, &T) -> Ordering) {
    let order = order(v.len(), &|a, b| cmp(&v[a], &v[b]));
    // `to[k]`: where the element now at `k` goes. Each swap puts one element in place.
    let mut to = vec![0; order.len()];
    for (new, old) in order.into_iter().enumerate() {
        to[old] = new;
    }
    for k in 0..v.len() {
        while to[k] != k {
            let j = to[k];
            v.swap(k, j);
            to.swap(k, j);
        }
    }
}

/// Sort `v` by the key `f` gives, stably, as `v.sort_by_key(f)` does.
pub fn by_key<T, K: Ord>(v: &mut [T], f: impl Fn(&T) -> K) {
    by(v, |a, b| f(a).cmp(&f(b)));
}

/// Sort `v` in its order, as `v.sort()` does.
pub fn plain<T: Ord>(v: &mut [T]) {
    by(v, T::cmp);
}

/// The positions `0..n` in the order `cmp` gives them, stably: the one sort.
#[inline(never)]
fn order(n: usize, cmp: &dyn Fn(usize, usize) -> Ordering) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| cmp(*a, *b));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="283950eb-1efd-4802-916f-1b87980725c6" type="unittest">
    /// The same order as the standard library's stable sort, equal elements in theirs.
    /// <tyr-link type="verifies" target="031db0d1-3758-488a-8f72-c084b1ab4078"></tyr-link>
    /// </tyr-item>
    #[test]
    fn sorts_as_the_standard_sort() {
        let mut seed = 7u64;
        for n in [0, 1, 2, 5, 17, 100, 333] {
            let v: Vec<(u8, usize)> = (0..n)
                .map(|i| {
                    seed = seed
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    ((seed >> 59) as u8, i)
                })
                .collect();
            let mut want = v.clone();
            want.sort_by_key(|x| std::cmp::Reverse(x.0));
            let mut got = v.clone();
            by_key(&mut got, |x| std::cmp::Reverse(x.0));
            assert_eq!(got, want, "{n}");
            let (mut want, mut got) = (v.clone(), v);
            want.sort();
            plain(&mut got);
            assert_eq!(got, want, "{n}");
        }
    }
}
