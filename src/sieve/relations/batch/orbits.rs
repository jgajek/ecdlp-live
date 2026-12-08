//! Exact coverage-preserving suppression of Frobenius-conjugate q grids.
use super::*;

pub(super) fn require_family(job: &Manifest) -> Result<()> {
    if job.quadratic_root {
        return Err("Frobenius grid suppression is not proved for quadratic-root strips".into());
    }
    let fields = job.polynomial().polynomials()?;
    // For this verified family alpha^p=alpha^3=-1/alpha. Multiplying
    // Frobenius(a+b*alpha) by alpha gives -b+a*alpha; alpha has order 8.
    // Thus the anti-invariant logarithm equation is unchanged up to sign.
    if fields[0] != [1.into(), 0.into(), 0.into(), 0.into(), 1.into()]
        || fields[1].len() != 3
        || fields[1][0] != -&fields[1][2]
    {
        return Err(
            "--frobenius-q requires the verified Phi8/negative-constant quadratic family".into(),
        );
    }
    Ok(())
}

// The caller supplies a proved ordinary root of an odd prime in the verified
// family. Root sets contain its conjugate on the same side at the same prime.
pub(super) fn keep(ideal: &lattice::Plan) -> Result<bool> {
    let (q, r) = (ideal.prime, ideal.root);
    if q < 3 || r == 0 || r >= q {
        return Err("Frobenius q selection requires a nonzero ordinary odd-prime root".into());
    }
    let conjugate = q - power_mod(r, q - 2, q);
    if r <= conjugate {
        return Ok(true);
    }
    let representative = lattice::Plan::new(ideal.side, q, conjugate)?;
    // Rotation maps L(conjugate) onto L(r), but Gauss reduction can choose
    // different long vectors at ties. Only independent vector sign changes
    // preserve our symmetric-i, positive-j box after physical sign folding.
    // Retain both jobs whenever the exact bases do not establish that fact.
    let covered = representative
        .basis
        .iter()
        .zip(&ideal.basis)
        .all(|(&[a, b], &actual)| actual == [-b, a] || actual == [b, -a]);
    Ok(!covered)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_suppressed_grid_is_an_exact_signed_rotation_including_reduction_ties() {
        let mut omitted = 0;
        let mut ties_kept = 0;
        for q in (3..257).filter(|&q| cofactor::prime64_reference(&q.into())) {
            for r in 1..q {
                let ideal = lattice::Plan::new(0, q, r).unwrap();
                let conjugate = q - power_mod(r, q - 2, q);
                if keep(&ideal).unwrap() {
                    ties_kept += usize::from(r > conjugate);
                    continue;
                }
                omitted += 1;
                let other = lattice::Plan::new(0, q, conjugate).unwrap();
                assert!(keep(&other).unwrap());
                let mut actual = BTreeSet::new();
                let mut rotated = BTreeSet::new();
                for j in 1..=4 {
                    for i in -7..=7 {
                        actual.insert(ideal.pair(i, j));
                        let (a, b) = other.pair(i, j);
                        // Some physical representatives have b=0. Preserve
                        // their two signs; collectors reject both as before.
                        let (a, b) = if a < 0 {
                            (b as i32, a.unsigned_abs())
                        } else {
                            (-(b as i32), a as u32)
                        };
                        rotated.insert((a, b));
                    }
                }
                actual.retain(|(_, b)| *b != 0);
                rotated.retain(|(_, b)| *b != 0);
                assert_eq!(actual, rotated, "q={q} r={r}");
            }
        }
        assert!(omitted > 1000);
        assert!(ties_kept > 0);
        assert!(keep(&lattice::Plan::new(0, 17, 0).unwrap()).is_err());
    }

    #[test]
    fn ordinary_orbits_preserve_both_norms_admissibility_and_selection_limits() {
        for curve in ["ss-36", "ss-52", "ss-128"] {
            let job = crate::sieve::relations::tests::job(curve, 1000);
            require_family(&job).unwrap();
            let ctx = Context::new(&job).unwrap();
            for side in 0..2 {
                let all = generate::select(&job, side, 3, 1000, 4096, false).unwrap();
                let chosen = generate::select(&job, side, 3, 1000, 4096, true).unwrap();
                let prefix = generate::select(&job, side, 3, 1000, 7, true).unwrap();
                assert!(chosen.len() < all.len());
                assert_eq!(prefix.len(), 7);
                assert!(prefix
                    .iter()
                    .zip(&chosen)
                    .all(|(a, b)| a.prime == b.prime && a.root == b.root));
                for ideal in all.iter().filter(|p| !keep(p).unwrap()) {
                    let r = ideal.prime - power_mod(ideal.root, ideal.prime - 2, ideal.prime);
                    assert!(chosen.iter().any(|p| p.prime == ideal.prime && p.root == r));
                    for j in 1..=3 {
                        for i in -3..=3 {
                            let (a, b) = ideal.pair(i, j);
                            if a == 0 || b == 0 {
                                continue;
                            }
                            let (c, d) = if a < 0 {
                                (b as i32, a.unsigned_abs())
                            } else {
                                (-(b as i32), a as u32)
                            };
                            let n = ctx.forms(a, b);
                            let m = ctx.forms(c, d);
                            assert_eq!(n, [m[0], -m[1]]);
                            assert_eq!(
                                ctx.admissible(a, b) && ctx.ordinary_norm(n[1].unsigned_abs()),
                                ctx.admissible(c, d) && ctx.ordinary_norm(m[1].unsigned_abs())
                            );
                        }
                    }
                }
            }
        }
    }
}
