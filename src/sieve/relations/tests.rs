use super::*;
use std::{
    fs::OpenOptions,
    io::{Read, Seek, SeekFrom, Write},
};
fn job(curve: &str, bound: u32) -> Manifest {
    // Construct through the same verified public file boundary used by clients.
    let poly = polynomial::Certificate::for_curve(curve).unwrap();
    let base = FactorBase::construct(poly, bound).unwrap();
    let fields = base.polynomial().polynomials().unwrap();
    Manifest {
        schema: SCHEMA.into(),
        method: METHOD.into(),
        factor_base: base,
        radius: 32,
        b_max: 32,
        quadratic_denominator: denominator(&fields[1]),
    }
}
fn rows(job: &Manifest, ctx: &Context) -> Vec<Row> {
    let mut out = Vec::new();
    for b in 1..=job.b_max {
        let lo = -(job.radius as i32);
        let len = job.width() as usize;
        let s = block(ctx, lo, b, len);
        for cell in 0..len {
            if s.iter().all(|x| x.remaining[cell] == 1) {
                let a = lo + cell as i32;
                let row = Row {
                    index: u64::from(b - 1) * job.width() + cell as u64,
                    a,
                    b,
                    forms: ctx.forms(a, b).map(|x| x.to_string()),
                    powers: s.each_ref().map(|x| x.powers(cell)),
                    quartic_two_exponent: u32::from(a & 1 != 0 && b & 1 != 0),
                    quadratic_denominator_exponent: -1,
                    full_maps: ctx.maps.vectors(a, b).unwrap(),
                };
                ctx.verify(job, &row).unwrap();
                out.push(row);
            }
        }
    }
    out
}
#[test]
fn sieve_matches_independent_trial_division_and_resultants() {
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let job = job(curve, if curve == "ss-36" { 10000 } else { 500 });
        let ctx = Context::new(&job).unwrap();
        let found = rows(&job, &ctx);
        let positions: BTreeSet<_> = found.iter().map(|r| r.index).collect();
        for index in 0..job.total() {
            let (a, b) = job.pair(index);
            let input = [a.into(), b.into()];
            let mut norms = ctx.fields.each_ref().map(|f| {
                polynomial::resultant(f, &input)
                    .unwrap()
                    .magnitude()
                    .to_u128()
                    .unwrap()
            });
            assert_eq!(norms, ctx.forms(a, b).map(i128::unsigned_abs));
            let mut smooth = ctx.admissible(a, b) && ctx.ordinary_norm(norms[1]);
            if a & 1 != 0 && b & 1 != 0 {
                assert_eq!(norms[0] % 4, 2);
                norms[0] /= 2;
            }
            for (side, n) in norms.iter_mut().enumerate() {
                for &(q, r) in &ctx.entries[side] {
                    if (i64::from(a) + i64::from(b) * i64::from(r)).rem_euclid(i64::from(q)) == 0 {
                        while *n != 0 && *n % u128::from(q) == 0 {
                            *n /= u128::from(q);
                        }
                    }
                }
                smooth &= *n == 1;
            }
            assert_eq!(positions.contains(&index), smooth, "{curve} ({a},{b})");
        }
        if curve == "ss-36" {
            assert!(found.len() > 10);
            assert!(found.iter().any(|r| r.quartic_two_exponent == 1));
        }
    }
}

#[test]
fn segmented_and_resumed_blocks_match_and_norms_cover_grid_extremes() {
    let small_job = job("ss-36", 10000);
    let ctx = Context::new(&small_job).unwrap();
    let lo = -5000;
    let width = 10001;
    let full = block(&ctx, lo, 1, width);
    for start in [0, 1777, 4096, 8192] {
        let len = BLOCK.min(width - start);
        let piece = block(&ctx, lo + start as i32, 1, len);
        for side in 0..2 {
            assert_eq!(
                piece[side].remaining,
                full[side].remaining[start..start + len]
            );
            for cell in 0..len {
                if piece[side].remaining[cell] == 1 {
                    assert_eq!(piece[side].powers(cell), full[side].powers(start + cell));
                }
            }
        }
    }
    for curve in ["ss-36", "ss-52", "ss-128"] {
        let job = job(curve, 17);
        let ctx = Context::new(&job).unwrap();
        for a in [-1_000_000, -999_999, -1, 0, 1, 999_999, 1_000_000] {
            for b in [1, 999_999, 1_000_000] {
                let input = [a.into(), b.into()];
                let forms = ctx.fields.each_ref().map(|poly| {
                    polynomial::resultant(poly, &input)
                        .unwrap()
                        .to_i128()
                        .unwrap()
                });
                assert_eq!(forms, ctx.forms(a, b));
            }
        }
    }
}
#[test]
fn rejects_forged_denominator_root_factors_and_maps() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let row = rows(&job, &ctx).remove(0);
    let mut bad = row.clone();
    bad.quadratic_denominator_exponent = 0;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.quartic_two_exponent ^= 1;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.forms[1] = "1".into();
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    bad.full_maps[0][0] = "0".repeat(1000);
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = row.clone();
    let side = usize::from(bad.powers[0].is_empty());
    bad.powers[side][0].root = bad.powers[side][0].prime;
    assert!(ctx.verify(&job, &bad).is_err());
    let mut bad = job.clone();
    bad.quadratic_denominator.norm = "1".into();
    assert!(Context::new(&bad).is_err());
}
struct Directory(PathBuf);
impl Directory {
    fn new() -> Self {
        let mut id = [0; 16];
        getrandom::getrandom(&mut id).unwrap();
        let path = std::env::temp_dir().join(format!("ecdlp-relations-{}", hex::encode(id)));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Directory {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
#[test]
fn journal_replays_repairs_only_torn_tail_and_rejects_corruption() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let rows = rows(&job, &ctx);
    let dir = Directory::new();
    let path = dir.0.join("relations.bin");
    let mut log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err()); // exclusive file lock
    let row = rows[0].clone();
    let to = row.index + 1;
    log.append(to, std::slice::from_ref(&row), 1 << 20).unwrap();
    let len = log.state.bytes;
    drop(log);
    let mut file = OpenOptions::new().append(true).open(&path).unwrap();
    file.write_all(&[100, 0, 0, 0, 1, 2, 3]).unwrap();
    drop(file);
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err());
    let log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert_eq!(log.state.bytes, len);
    assert_eq!(log.state.cursor, to);
    assert_eq!(log.state.rows, 1);
    drop(log);
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    let mut byte = [0];
    file.read_exact(&mut byte).unwrap();
    file.seek(SeekFrom::Start(len - 1)).unwrap();
    file.write_all(&[byte[0] ^ 1]).unwrap();
    drop(file);
    assert!(journal::Log::open(&path, &job, &ctx, true).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), len);
}

// Independent integer Hensel lifting (one base-p digit at a time), not the
// collector's root progressions or its norm-factorization verification.
fn lift(poly: &[i128], root: i128, p: i128, exponent: u32) -> (i128, i128) {
    let mut root = root;
    let mut modulus = p;
    for _ in 1..exponent {
        let next = modulus * p;
        root = (0..p)
            .map(|digit| root + digit * modulus)
            .find(|&r| {
                poly.iter()
                    .rev()
                    .fold(0, |acc, &c| (acc * r + c).rem_euclid(next))
                    == 0
            })
            .unwrap();
        modulus = next;
    }
    (root, modulus)
}
fn valuation(mut n: i128, p: i128, cap: u32) -> u32 {
    for e in 0..cap {
        if n % p != 0 {
            return e;
        }
        n /= p;
    }
    cap
}
#[test]
fn local_valuations_prove_ordinary_roots_denominator_and_ramified_two() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let found = rows(&job, &ctx);
    let mut leading = ctx.v;
    let mut leading_primes = Vec::new();
    for p in super::super::factor_base::primes(10000).unwrap() {
        if leading % i128::from(p) == 0 {
            let e = valuation(leading, i128::from(p), 32);
            leading /= i128::from(p).pow(e);
            leading_primes.push((i128::from(p), e));
        }
    }
    assert_eq!(leading, 1);
    for row in &found {
        let (a, b) = (i128::from(row.a), i128::from(row.b));
        for (side, powers) in row.powers.iter().enumerate() {
            let poly: Vec<_> = ctx.fields[side]
                .iter()
                .map(|x| x.to_i128().unwrap())
                .collect();
            for power in powers {
                let p = i128::from(power.prime);
                let e = power.exponent;
                // The fixture's largest repeated prime is small enough for this exhaustive digit lift.
                let (root, _) = lift(&poly, i128::from(power.root), p, e + 1);
                assert_eq!(valuation(a + b * root, p, e + 1), e);
            }
        }
        for &(p, e) in &leading_primes {
            let poly = [ctx.c * ctx.v * ctx.v, ctx.u, 1];
            let (finite, _) = lift(&poly, 0, p, e + 1);
            let (pole, _) = lift(&poly, (-ctx.u).rem_euclid(p), p, e + 1);
            // (a*v+b*theta)/(v) has valuation zero at the finite branch
            // and -e at the pole; J=(v,theta+u) has precisely (0,e).
            assert_eq!(valuation(a * ctx.v + b * finite, p, e + 1), e);
            assert_eq!(valuation(a * ctx.v + b * pole, p, e + 1), 0);
            assert_eq!(valuation(finite + ctx.u, p, e + 1).min(e), 0);
            assert_eq!(valuation(pole + ctx.u, p, e + 1).min(e), e);
        }
        assert_eq!(
            valuation(a.pow(4) + b.pow(4), 2, 4),
            row.quartic_two_exponent
        );
    }
    assert_eq!(
        polynomial::resultant(&ctx.fields[0], &[1.into(), (-1).into()]).unwrap(),
        2.into()
    );
    // Independently expand Phi8(1-T) and check Eisenstein at two.
    let mut translated = vec![BigInt::zero(); 5];
    let mut power = vec![BigInt::one()];
    for coefficient in &ctx.fields[0] {
        for (i, x) in power.iter().enumerate() {
            translated[i] += coefficient * x;
        }
        let mut next = vec![BigInt::zero(); power.len() + 1];
        for (i, x) in power.iter().enumerate() {
            next[i] += x;
            next[i + 1] -= x;
        }
        power = next;
    }
    assert_eq!(translated, [2, -4, 6, -4, 1].map(BigInt::from));
    assert!(translated[..4].iter().all(|x| x % 2u32 == BigInt::zero()));
    assert_ne!(&translated[0] % 4u32, BigInt::zero());
}
#[test]
fn journal_limits_partial_header_manifest_binding_and_mathematical_checks() {
    let job = job("ss-36", 10000);
    let ctx = Context::new(&job).unwrap();
    let rows = rows(&job, &ctx);
    let dir = Directory::new();
    let path = dir.0.join("relations.bin");
    fs::write(&path, b"ECDR").unwrap();
    assert!(journal::Log::open(&path, &job, &ctx, false).is_err());
    let mut log = journal::Log::open(&path, &job, &ctx, true).unwrap();
    assert!(log.append(job.total(), &rows[..1], 40).is_err());
    assert_eq!(log.state.bytes, 40);
    let mut bad = rows[0].clone();
    bad.forms[0] = "7".into();
    log.append(bad.index + 1, &[bad], 1 << 20).unwrap();
    drop(log);
    assert!(journal::Log::open(&path, &job, &ctx, true).is_err()); // valid checksum is not a proof
    let mut different = job.clone();
    different.b_max += 1;
    assert!(journal::Log::open(&path, &different, &ctx, false).is_err());
}
