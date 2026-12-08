//! Enumerate a two-dimensional lattice inside an exact integer box.
//! Inverse-basis bounds restrict the long-vector coefficient; intersecting the
//! two coordinate intervals gives every short-vector coefficient exactly once.

fn ceil(n: i128, d: i128) -> i128 {
    n.div_euclid(d) + i128::from(n.rem_euclid(d) != 0)
}
fn restrict(x: i128, offset: i128, lo: i128, hi: i128, min: &mut i128, max: &mut i128) -> bool {
    if x == 0 {
        return (lo..=hi).contains(&offset);
    }
    let (nlo, nhi, d) = if x > 0 {
        (lo - offset, hi - offset, x)
    } else {
        (offset - hi, offset - lo, -x)
    };
    *min = (*min).max(ceil(nlo, d));
    *max = (*max).min(nhi.div_euclid(d));
    *min <= *max
}
pub(super) fn enumerate(
    basis: [[i32; 2]; 2],
    bounds: [i64; 4],
    mut visit: impl FnMut(i64, u32) -> bool,
) -> bool {
    let [ilo, ihi, jlo, jhi] = bounds.map(i128::from);
    if ilo > ihi || jlo > jhi {
        return true;
    }
    let [[x, y], [u, v]] = basis.map(|b| b.map(i128::from));
    let determinant = x * v - y * u;
    if determinant == 0 {
        return false;
    }
    let sign = determinant.signum();
    let d = determinant.abs();
    let mut low = i128::MAX;
    let mut high = i128::MIN;
    for i in [ilo, ihi] {
        for j in [jlo, jhi] {
            let n = (x * j - y * i) * sign;
            low = low.min(n);
            high = high.max(n);
        }
    }
    for t in ceil(low, d)..=high.div_euclid(d) {
        let mut min = i128::MIN;
        let mut max = i128::MAX;
        if !restrict(x, u * t, ilo, ihi, &mut min, &mut max)
            || !restrict(y, v * t, jlo, jhi, &mut min, &mut max)
        {
            continue;
        }
        for k in min..=max {
            let i = x * k + u * t;
            let j = y * k + v * t;
            if !visit(i as i64, j as u32) {
                return false;
            }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;
    #[test]
    fn exact_boxes_match_exhaustive_congruences_at_signed_and_large_offsets() {
        for p in [3, 5, 7, 17, 101, 257, 1009, 999983] {
            for r in 0..p.min(23) {
                let plan = super::super::lattice::Plan::new(0, p, r).unwrap();
                let basis = plan.basis.map(|b| b.map(|x| i32::try_from(x).unwrap()));
                for bounds in [
                    [-8, 8, 1, 16],
                    [-100, -75, 30, 45],
                    [-31, -30, 1000, 1016],
                    [2147483500, 2147483550, 999980, 1000000],
                ] {
                    let mut actual = BTreeSet::new();
                    assert!(enumerate(basis, bounds, |i, j| {
                        assert!(actual.insert((i, j)));
                        true
                    }));
                    let mut expected = BTreeSet::new();
                    for i in bounds[0]..=bounds[1] {
                        for j in bounds[2]..=bounds[3] {
                            if (i128::from(i) + i128::from(r) * i128::from(j))
                                .rem_euclid(i128::from(p))
                                == 0
                            {
                                expected.insert((i, j as u32));
                            }
                        }
                    }
                    assert_eq!(actual, expected);
                }
            }
        }
    }
    #[test]
    fn visitor_exhaustion_is_explicit_and_empty_boxes_are_safe() {
        let basis = [[1, 0], [0, 1]];
        let mut calls = 0;
        assert!(!enumerate(basis, [-2, 2, 1, 8], |_, _| {
            calls += 1;
            calls < 3
        }));
        assert_eq!(calls, 3);
        assert!(enumerate(basis, [1, 0, 1, 8], |_, _| panic!("empty box")));
    }
}
