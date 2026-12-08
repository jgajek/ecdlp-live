//! Ordinary ideal roots for proved primes through 10^12, without a factor-base catalog.
use super::*;
const MAX_Q: u64 = 1_000_000_000_000;
const MAX_INTERVAL: u64 = 1_000_000;
const NONRESIDUE_LIMIT: u64 = 4096;
fn multiply(a: u64, b: u64, p: u64) -> u64 {
    (u128::from(a) * u128::from(b) % u128::from(p)) as u64
}
fn power(mut a: u64, mut n: u64, p: u64) -> u64 {
    let mut out = 1;
    while n != 0 {
        if n & 1 != 0 {
            out = multiply(out, a, p);
        }
        a = multiply(a, a, p);
        n >>= 1;
    }
    out
}
fn prime(p: u64) -> bool {
    for small in [2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37] {
        if p == small {
            return true;
        }
        if p < 2 || p.is_multiple_of(small) {
            return false;
        }
    }
    let s = (p - 1).trailing_zeros();
    let d = (p - 1) >> s;
    'base: for &base in &cofactor::MR64 {
        let a = base % p;
        if a == 0 {
            continue;
        }
        let mut x = power(a, d, p);
        if x == 1 || x == p - 1 {
            continue;
        }
        for _ in 1..s {
            x = multiply(x, x, p);
            if x == p - 1 {
                continue 'base;
            }
        }
        return false;
    }
    true
}
fn residue(value: &BigInt, p: u64) -> u64 {
    let r = value % p;
    let n = r.magnitude().to_u64().unwrap();
    if r.sign() == num_bigint::Sign::Minus {
        (p - n) % p
    } else {
        n
    }
}
fn nonsquare(p: u64) -> Result<u64> {
    (2..p.min(NONRESIDUE_LIMIT + 2))
        .find(|&n| power(n, (p - 1) / 2, p) == p - 1)
        .ok_or_else(|| {
            "bounded special-q nonresidue search exhausted; no root result published".into()
        })
}
// p is proved odd prime by select; all operands stay reduced. Each output is
// checked by exact modular squaring before use, including the fast p=3 mod4 case.
pub(in crate::sieve::relations) fn square_root(a: u64, p: u64) -> Result<Option<u64>> {
    if a == 0 {
        return Ok(Some(0));
    }
    if power(a, (p - 1) / 2, p) != 1 {
        return Ok(None);
    }
    let mut x;
    if p % 4 == 3 {
        x = power(a, (p + 1) / 4, p);
    } else {
        let mut m = (p - 1).trailing_zeros();
        let odd = (p - 1) >> m;
        let mut c = power(nonsquare(p)?, odd, p);
        x = power(a, odd.div_ceil(2), p);
        let mut t = power(a, odd, p);
        while t != 1 {
            let (mut y, mut i) = (t, 0);
            while y != 1 && i < m {
                y = multiply(y, y, p);
                i += 1;
            }
            if i == 0 || i == m {
                return Err("special-q Tonelli invariant failed".into());
            }
            let b = power(c, 1u64 << (m - i - 1), p);
            x = multiply(x, b, p);
            c = multiply(b, b, p);
            t = multiply(t, c, p);
            m = i;
        }
    }
    if multiply(x, x, p) != a {
        return Err("special-q square-root verification failed".into());
    }
    Ok(Some(x.min(p - x)))
}
fn evaluate(poly: &[BigInt], root: u64, p: u64) -> u64 {
    poly.iter()
        .rev()
        .fold(0, |a, c| (multiply(a, root, p) + residue(c, p)) % p)
}
// Caller proves p before using inverses or Euler's criterion. Exceptional
// leading/discriminant primes supply no ordinary simple ideals.
fn roots(poly: &[BigInt], side: usize, p: u64) -> Result<Vec<u64>> {
    let mut out = Vec::new();
    if side == 0 {
        if poly != [1.into(), 0.into(), 0.into(), 0.into(), 1.into()] {
            return Err("unsupported special-q quartic".into());
        }
        if p % 8 == 1 {
            let t = power(nonsquare(p)?, (p - 1) / 8, p);
            let other = multiply(multiply(t, t, p), t, p);
            out.extend([t, p - t, other, p - other]);
        }
    } else {
        if side != 1 || poly.len() != 3 {
            return Err("unsupported special-q side or quadratic".into());
        }
        let a = residue(&poly[2], p);
        let b = residue(&poly[1], p);
        let c = residue(&poly[0], p);
        let disc = (multiply(b, b, p) + p - multiply(4 % p, multiply(a, c, p), p)) % p;
        if a != 0 && disc != 0 {
            if let Some(d) = square_root(disc, p)? {
                let inverse = power(2 * a % p, p - 2, p);
                let negative = (p - b) % p;
                out.extend([
                    multiply((negative + d) % p, inverse, p),
                    multiply((negative + p - d) % p, inverse, p),
                ]);
            }
        }
    }
    out.sort_unstable();
    let derivative: Vec<_> = poly
        .iter()
        .enumerate()
        .skip(1)
        .map(|(i, c)| c * BigInt::from(i))
        .collect();
    if out.windows(2).any(|pair| pair[0] >= pair[1])
        || out
            .iter()
            .any(|&r| r == 0 || evaluate(poly, r, p) != 0 || evaluate(&derivative, r, p) == 0)
    {
        return Err("generated special-q root failed membership, simplicity or uniqueness".into());
    }
    Ok(out)
}
pub(super) fn select(
    template: &Manifest,
    side: usize,
    lo: u64,
    hi: u64,
    limit: usize,
    frobenius: bool,
) -> Result<Vec<lattice::Plan>> {
    select_where(template, side, lo, hi, limit, frobenius, |_| Ok(true))
}
pub(super) fn select_where(
    template: &Manifest,
    side: usize,
    lo: u64,
    hi: u64,
    limit: usize,
    frobenius: bool,
    mut accept: impl FnMut(&lattice::Plan) -> Result<bool>,
) -> Result<Vec<lattice::Plan>> {
    if side > 1
        || lo < 3
        || lo > hi
        || hi > MAX_Q
        || hi - lo >= MAX_INTERVAL
        || !(1..=MAX_JOBS).contains(&limit)
    {
        return Err(
            "generated q requires an interval of 1–1000000 integers in 3..10^12 and 1–4096 ideals"
                .into(),
        );
    }
    let allowed = template
        .large_primes
        .as_ref()
        .map_or(u64::from(template.factor_base.bound()), |p| p.bound);
    if hi > allowed {
        return Err(
            "generated q interval exceeds the active factor base/large-prime allowance".into(),
        );
    }
    let fields = template.factor_base.polynomial().polynomials()?;
    if frobenius {
        super::orbits::require_family(template)?;
    }
    let mut out = Vec::new();
    for q in lo..=hi {
        if (side == 0 && q % 8 != 1) || !prime(q) {
            continue;
        }
        for root in roots(&fields[side], side, q)? {
            let ideal = lattice::Plan::new(side, q, root)?;
            if frobenius && !super::orbits::keep(&ideal)? {
                continue;
            }
            if !accept(&ideal)? {
                continue;
            }
            out.push(ideal);
            if out.len() == limit {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
