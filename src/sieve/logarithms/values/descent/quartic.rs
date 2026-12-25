//! Exact rank-four Frobenius lifts in Q(zeta_8), with ordinary ideal replay.
//! A candidate is accepted only after the existing exact field-power check.
mod lattice;
mod parallel;
use super::*;
use num_traits::Signed;
use std::sync::OnceLock;
use std::time::Instant;

type Vector = [BigInt; 4];
const MAX_SINGLE_MISSING_PRIME: u64 = 1_000_000;

fn cofactor_may_yield_leaf(cofactor: &BigUint) -> bool {
    if cofactor.is_one() {
        return true;
    }
    cofactor
        .to_u64()
        .is_some_and(|q| q <= MAX_SINGLE_MISSING_PRIME && q % 8 == 1)
}

fn gcd(mut a: BigUint, mut b: BigUint) -> BigUint {
    while !b.is_zero() {
        (a, b) = (b.clone(), a % b);
    }
    a
}

fn gcd_binary(mut a: BigUint, mut b: BigUint) -> BigUint {
    if a.is_zero() {
        return b;
    }
    if b.is_zero() {
        return a;
    }
    let common = a.trailing_zeros().unwrap().min(b.trailing_zeros().unwrap());
    a >>= a.trailing_zeros().unwrap();
    b >>= b.trailing_zeros().unwrap();
    loop {
        if a > b {
            std::mem::swap(&mut a, &mut b);
        }
        b -= &a;
        if b.is_zero() {
            return a << common;
        }
        b >>= b.trailing_zeros().unwrap();
    }
}

fn balanced_norm_product(norms: &[&BigUint]) -> BigUint {
    match norms.len() {
        0 => BigUint::one(),
        1 => (*norms[0]).clone(),
        len => {
            let middle = len / 2;
            balanced_norm_product(&norms[..middle]) * balanced_norm_product(&norms[middle..])
        }
    }
}

fn norm(v: &Vector) -> BigUint {
    if let Some(value) = norm_i128(v) {
        return value;
    }
    norm_bigint(v)
}

fn norm_i128(v: &Vector) -> Option<BigUint> {
    let [a, b, c, d] = v;
    let (a, b, c, d) = (a.to_i128()?, b.to_i128()?, c.to_i128()?, d.to_i128()?);
    let re = a
        .checked_mul(a)?
        .checked_sub(c.checked_mul(c)?)?
        .checked_add(b.checked_mul(d)?.checked_mul(2)?)?;
    let im = a
        .checked_mul(c)?
        .checked_mul(2)?
        .checked_sub(b.checked_mul(b)?)?
        .checked_add(d.checked_mul(d)?)?;
    let re = BigUint::from(re.unsigned_abs());
    let im = BigUint::from(im.unsigned_abs());
    Some(&re * &re + &im * &im)
}

fn norm_bigint(v: &Vector) -> BigUint {
    // Norm_{Q(i)/Q}((a+c*i)^2-i*(b+d*i)^2).
    let [a, b, c, d] = v;
    let re = a * a - c * c + BigInt::from(2u32) * b * d;
    let im = BigInt::from(2u32) * a * c - b * b + d * d;
    (re.pow(2) + im.pow(2)).to_biguint().unwrap()
}
fn image(v: &Vector, alpha: &Fp2, p: &BigUint) -> Fp2 {
    v.iter().rev().fold(
        Fp2 {
            re: 0u32.into(),
            im: 0u32.into(),
        },
        |value, coefficient| {
            let mut value = value.multiply(alpha, p);
            value.re = (value.re + residue(coefficient, p)) % p;
            value
        },
    )
}
fn conjugate(v: &Fp2, p: &BigUint) -> Fp2 {
    Fp2 {
        re: v.re.clone(),
        im: (p - &v.im) % p,
    }
}
fn primitive(v: Vector, p: &BigUint) -> Option<Vector> {
    let divisor = v
        .iter()
        .fold(BigUint::zero(), |a, b| gcd(a, b.magnitude().clone()));
    if divisor.is_zero() || (&divisor % p).is_zero() {
        return None;
    }
    let divisor = BigInt::from(divisor);
    let mut v = v.map(|x| x / &divisor);
    if v.iter().find(|x| !x.is_zero())?.is_negative() {
        v = v.map(|x| -x);
    }
    Some(v)
}

struct Product(BigUint);
impl Product {
    fn new(primes: &[u64], include_two: bool, control: &linear::Control) -> Result<Self> {
        control.check()?;
        let mut primes = primes.to_vec();
        if include_two {
            primes.push(2);
        }
        primes.sort_unstable();
        primes.dedup();
        let mut layer: Vec<BigUint> = primes.into_iter().map(BigUint::from).collect();
        while layer.len() > 1 {
            control.check()?;
            let mut next = Vec::with_capacity(layer.len().div_ceil(2));
            for pair in layer.chunks(2) {
                control.check()?;
                next.push(if pair.len() == 2 {
                    &pair[0] * &pair[1]
                } else {
                    pair[0].clone()
                });
            }
            layer = next;
        }
        control.check()?;
        Ok(Self(layer.pop().unwrap_or_else(BigUint::one)))
    }
    fn cofactor(&self, norm: &BigUint, control: &linear::Control) -> Result<BigUint> {
        control.check()?;
        if norm.is_zero() {
            return Ok(BigUint::zero());
        }
        // The prime product is squarefree. Its first GCD with the norm contains
        // every allowed prime divisor exactly once, so later power stripping
        // only needs this small divisor instead of reducing the whole product
        // modulo a different remaining cofactor on each pass.
        let allowed = gcd(norm.clone(), &self.0 % norm);
        let mut remaining = norm / &allowed;
        while !remaining.is_one() {
            control.check()?;
            let factor = gcd(remaining.clone(), allowed.clone());
            if factor.is_one() {
                break;
            }
            remaining /= factor;
        }
        control.check()?;
        Ok(remaining)
    }
    fn smooth(&self, norm: &BigUint, control: &linear::Control) -> Result<bool> {
        control.check()?;
        Ok(!norm.is_zero() && self.cofactor(norm, control)?.is_one())
    }
    fn cofactors<'a>(
        &self,
        norms: impl Iterator<Item = &'a BigUint> + Clone,
        control: &linear::Control,
    ) -> Result<Vec<BigUint>> {
        self.cofactors_with_profile(norms, control, None)
    }
    // Optional per-worker diagnostics: calls, candidate norms, combined bits,
    // multiplication, large-product reduction, combined GCD, per-norm strips.
    // No shared synchronization or timers are used on the regular path.
    fn cofactors_with_profile<'a>(
        &self,
        norms: impl Iterator<Item = &'a BigUint> + Clone,
        control: &linear::Control,
        profile: Option<&mut [u128; 7]>,
    ) -> Result<Vec<BigUint>> {
        // Balanced multiplication shortens the repeated growing-operand
        // products on the signed SS-128 workload. Keep a process-local opt-out
        // for recovery if a different field-log geometry regresses.
        static BALANCED: OnceLock<bool> = OnceLock::new();
        let balanced = *BALANCED.get_or_init(|| {
            std::env::var("ECDLP_QUARTIC_BALANCED_NORM_PRODUCT").as_deref() != Ok("0")
        });
        self.cofactors_with_profile_mode(norms, control, profile, balanced)
    }
    fn cofactors_with_profile_mode<'a>(
        &self,
        norms: impl Iterator<Item = &'a BigUint> + Clone,
        control: &linear::Control,
        mut profile: Option<&mut [u128; 7]>,
        balanced: bool,
    ) -> Result<Vec<BigUint>> {
        control.check()?;
        let count = norms.clone().count();
        if let Some(metrics) = profile.as_mut() {
            metrics[0] += 1;
            metrics[1] += count as u128;
        }
        if count <= 1 {
            return norms.map(|norm| self.cofactor(norm, control)).collect();
        }
        // P is a squarefree product of allowed primes. One gcd with the
        // product of this shift's norms finds every allowed prime needed by
        // any candidate. Each norm then strips just its own small divisor.
        let started = profile.is_some().then(Instant::now);
        let mut combined = BigUint::one();
        let mut previous = None;
        let mut unique = balanced.then(|| Vec::with_capacity(count));
        for norm in norms.clone().filter(|norm| !norm.is_zero()) {
            control.check()?;
            // Candidate norms arrive sorted. Repeating an equal norm only
            // enlarges the product; it cannot add an allowed prime divisor.
            if previous == Some(norm) {
                continue;
            }
            if let Some(values) = unique.as_mut() {
                values.push(norm);
            } else {
                combined *= norm;
            }
            previous = Some(norm);
        }
        if let Some(values) = unique {
            combined = balanced_norm_product(&values);
        }
        if let Some(started) = started {
            let metrics = profile.as_mut().unwrap();
            metrics[2] += u128::from(combined.bits());
            metrics[3] += started.elapsed().as_nanos();
        }
        let started = profile.is_some().then(Instant::now);
        let remainder = &self.0 % &combined;
        if let Some(started) = started {
            profile.as_mut().unwrap()[4] += started.elapsed().as_nanos();
        }
        let started = profile.is_some().then(Instant::now);
        let allowed = gcd_binary(combined, remainder);
        if let Some(started) = started {
            profile.as_mut().unwrap()[5] += started.elapsed().as_nanos();
        }
        let started = profile.is_some().then(Instant::now);
        let result = norms
            .map(|norm| {
                control.check()?;
                if norm.is_zero() {
                    return Ok(BigUint::zero());
                }
                let divisors = gcd_binary(norm.clone(), allowed.clone());
                let mut remaining = norm / &divisors;
                while !remaining.is_one() {
                    control.check()?;
                    let factor = gcd_binary(remaining.clone(), divisors.clone());
                    if factor.is_one() {
                        break;
                    }
                    remaining /= factor;
                }
                Ok(remaining)
            })
            .collect();
        if let Some(started) = started {
            profile.as_mut().unwrap()[6] += started.elapsed().as_nanos();
        }
        result
    }
}
enum LiftLog {
    Complete(BigUint),
    OneMissing {
        known: BigUint,
        column: Column,
        coefficient: i64,
    },
}
struct Prime {
    prime: u64,
    roots: Vec<(u64, Column, i32)>,
}
struct Prepared {
    products: [Product; 2],
    quartic: Vec<Prime>,
    closed_product: OnceLock<Product>,
}
struct ReadOnly<'a> {
    group: &'a Supersingular,
    alpha: &'a Fp2,
    generator: &'a Fp2,
    units: &'a units::AntiUnits,
    evaluator: &'a Evaluator,
    logs: &'a BTreeMap<Column, BigUint>,
    kappa: &'a [BigUint; 2],
}
impl<'a> From<&'a Runtime> for ReadOnly<'a> {
    fn from(runtime: &'a Runtime) -> Self {
        Self {
            group: &runtime.group,
            alpha: &runtime.alpha,
            generator: &runtime.generator,
            units: &runtime.units,
            evaluator: &runtime.evaluator,
            logs: &runtime.logs,
            kappa: &runtime.kappa,
        }
    }
}
fn accumulate_term(
    runtime: &ReadOnly<'_>,
    logarithm: &mut BigUint,
    missing: &mut BTreeMap<Column, i64>,
    column: &Column,
    valuation: u32,
    sign: i32,
) -> Result<()> {
    if let Some(value) = runtime.logs.get(column) {
        let term = value * valuation % &runtime.group.n;
        *logarithm = if sign < 0 {
            (&*logarithm + &runtime.group.n - term) % &runtime.group.n
        } else {
            (&*logarithm + term) % &runtime.group.n
        };
    } else {
        let signed = i64::from(valuation) * i64::from(sign);
        let entry = missing.entry(column.clone()).or_default();
        *entry = entry
            .checked_add(signed)
            .ok_or("missing ideal exponent overflow")?;
    }
    Ok(())
}
impl Prepared {
    fn new(runtime: &Runtime, control: &linear::Control) -> Result<Self> {
        Self::for_logs(&runtime.logs, &runtime.primes, control)
    }
    fn with_logs(
        runtime: &Runtime,
        logs: &BTreeMap<Column, BigUint>,
        control: &linear::Control,
    ) -> Result<Self> {
        let mut primes = runtime.primes.clone();
        for column in logs.keys() {
            control.check()?;
            Runtime::register(&mut primes, column);
        }
        for side in &mut primes {
            side.sort_unstable();
            side.dedup();
        }
        Self::for_logs(logs, &primes, control)
    }
    fn for_logs(
        logs: &BTreeMap<Column, BigUint>,
        primes: &[Vec<u64>; 2],
        control: &linear::Control,
    ) -> Result<Self> {
        let products = [
            Product::new(&primes[0], true, control)?,
            Product::new(&primes[1], false, control)?,
        ];
        let mut roots = BTreeMap::new();
        for column in logs.keys() {
            control.check()?;
            if let Column::Ideal {
                side: 0,
                prime,
                root,
            } = column
            {
                roots.entry(*prime).or_insert(*root);
            }
        }
        let mut quartic = Vec::with_capacity(roots.len());
        for (q, r) in roots {
            control.check()?;
            if q < 3 || q % 8 != 1 || r == 0 || r >= q {
                return Err("invalid quartic ideal root".into());
            }
            let mul = |a: u64, b: u64| (u128::from(a) * u128::from(b) % u128::from(q)) as u64;
            let r2 = mul(r, r);
            if mul(r2, r2) != q - 1 {
                return Err("quartic ideal root does not satisfy Phi8".into());
            }
            let r3 = mul(r2, r);
            let mut all = vec![r, r3, q - r, q - r3];
            all.sort_unstable();
            all.dedup();
            if all.len() != 4 {
                return Err("quartic splitting is not simple".into());
            }
            let roots = all
                .into_iter()
                .map(|root| {
                    let (column, sign) = orbit(0, q, root)?;
                    Ok((root, column, sign))
                })
                .collect::<Result<Vec<_>>>()?;
            quartic.push(Prime { prime: q, roots });
        }
        Ok(Self {
            products,
            quartic,
            closed_product: OnceLock::new(),
        })
    }
    #[cfg(test)]
    fn leaf(
        &self,
        runtime: &Runtime,
        lift: &Vector,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        self.leaf_with_norm(runtime, lift, &norm(lift), control)
    }
    fn leaf_with_norm(
        &self,
        runtime: &Runtime,
        lift: &Vector,
        exact_norm: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        self.leaf_view(&ReadOnly::from(runtime), lift, exact_norm, control)
    }
    fn leaf_view(
        &self,
        runtime: &ReadOnly<'_>,
        lift: &Vector,
        exact_norm: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        control.check()?;
        debug_assert_eq!(*exact_norm, norm(lift));
        let mut remaining = exact_norm.clone();
        if !self.products[0].smooth(&remaining, control)? {
            return Ok(None);
        }
        while !remaining.bit(0) {
            remaining >>= 1usize;
        }
        let mut logarithm = BigUint::zero();
        for entry in &self.quartic {
            control.check()?;
            if remaining.is_one() {
                break;
            }
            let q = entry.prime;
            let mut exponent = 0u32;
            while (&remaining % q).is_zero() {
                remaining /= q;
                exponent += 1;
            }
            if exponent == 0 {
                continue;
            }
            let mut accounted = 0;
            for (root, column, sign) in &entry.roots {
                let valuation = valuation(lift, q, *root, exponent, control)?;
                accounted += valuation;
                if valuation == 0 {
                    continue;
                }
                let Some(value) = runtime.logs.get(column) else {
                    return Ok(None);
                };
                let term = value * valuation % &runtime.group.n;
                logarithm = if *sign < 0 {
                    (logarithm + &runtime.group.n - term) % &runtime.group.n
                } else {
                    (logarithm + term) % &runtime.group.n
                };
            }
            if accounted != exponent {
                return Err("quartic ideal valuations do not reconstruct the norm".into());
            }
        }
        if !remaining.is_one() {
            return Ok(None);
        }
        let full = runtime.evaluator.side_vector(0, lift)?;
        let lambda = runtime.units.project_side(0, &full)?;
        let value = (logarithm + &runtime.kappa[0] * lambda) % &runtime.group.n;
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
        let actual = image(lift, runtime.alpha, &runtime.group.p);
        if runtime.generator.pow(&(&h * &value), &runtime.group.p)
            != actual.pow(&h, &runtime.group.p)
        {
            return Err("quartic lift logarithm failed exact field verification".into());
        }
        control.check()?;
        Ok(Some(value))
    }
    #[cfg(test)]
    fn leaf_candidate(
        &self,
        runtime: &ReadOnly<'_>,
        lift: &Vector,
        exact_norm: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<LiftLog>> {
        control.check()?;
        debug_assert_eq!(*exact_norm, norm(lift));
        let cofactor = self.products[0].cofactor(exact_norm, control)?;
        self.leaf_candidate_screened(runtime, lift, exact_norm, &cofactor, control)
    }
    fn leaf_candidate_screened(
        &self,
        runtime: &ReadOnly<'_>,
        lift: &Vector,
        exact_norm: &BigUint,
        cofactor: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<LiftLog>> {
        control.check()?;
        debug_assert_eq!(*exact_norm, norm(lift));
        if !cofactor_may_yield_leaf(cofactor)
            || (!cofactor.is_one() && !crate::sieve::cofactor::prime64_reference(cofactor))
        {
            return Ok(None);
        }
        let mut remaining = exact_norm.clone();
        while !remaining.bit(0) {
            remaining >>= 1usize;
        }
        let mut logarithm = BigUint::zero();
        let mut missing = BTreeMap::new();
        for entry in &self.quartic {
            control.check()?;
            if remaining.is_one() {
                break;
            }
            let q = entry.prime;
            let mut exponent = 0u32;
            while (&remaining % q).is_zero() {
                remaining /= q;
                exponent += 1;
            }
            if exponent == 0 {
                continue;
            }
            let mut accounted = 0;
            for (root, column, sign) in &entry.roots {
                let valuation = valuation(lift, q, *root, exponent, control)?;
                accounted += valuation;
                if valuation == 0 {
                    continue;
                }
                accumulate_term(
                    runtime,
                    &mut logarithm,
                    &mut missing,
                    column,
                    valuation,
                    *sign,
                )?;
            }
            if accounted != exponent {
                return Err("quartic ideal valuations do not reconstruct the norm".into());
            }
        }
        if !remaining.is_one() {
            let Some(q) = remaining.to_u64() else {
                return Ok(None);
            };
            // The product may also contain certified forest primes that are
            // not present in this runtime's direct logarithm table. Check
            // the actual leftover after stripping known quartic ideals.
            if q > MAX_SINGLE_MISSING_PRIME
                || q % 8 != 1
                || !crate::sieve::cofactor::prime64_reference(&remaining)
            {
                return Ok(None);
            }
            let Some(terms) = factored_terms(lift, &[(q, 1)], control)? else {
                return Ok(None);
            };
            for (column, exponent, sign) in terms {
                accumulate_term(
                    runtime,
                    &mut logarithm,
                    &mut missing,
                    &column,
                    exponent,
                    sign,
                )?;
            }
        }
        missing.retain(|_, exponent| *exponent != 0);
        if missing.len() > 1 {
            return Ok(None);
        }
        let full = runtime.evaluator.side_vector(0, lift)?;
        let lambda = runtime.units.project_side(0, &full)?;
        let value = (logarithm + &runtime.kappa[0] * lambda) % &runtime.group.n;
        if let Some((column, coefficient)) = missing.into_iter().next() {
            return Ok(Some(LiftLog::OneMissing {
                known: value,
                column,
                coefficient,
            }));
        }
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
        let actual = image(lift, runtime.alpha, &runtime.group.p);
        if runtime.generator.pow(&(&h * &value), &runtime.group.p)
            != actual.pow(&h, &runtime.group.p)
        {
            return Err("quartic lift logarithm failed exact field verification".into());
        }
        control.check()?;
        Ok(Some(LiftLog::Complete(value)))
    }
    fn leaf_recursive(
        &self,
        runtime: &Runtime,
        lift: &Vector,
        exact_norm: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        control.check()?;
        let Some(workspace) = &runtime.forest else {
            return Ok(None);
        };
        let mut forest = workspace
            .try_borrow_mut()
            .map_err(|_| "recursive workspace is already in use")?;
        forest.check()?;
        // The cofactorizer supplies deterministic 64-bit prime proofs and
        // checks their complete product before any descent job is published.
        debug_assert_eq!(*exact_norm, norm(lift));
        if !forest.has_capacity() {
            // Once the roster is full, no new ideal prime can be registered.
            // All registered primes remain eligible even if their logarithms
            // are resolved later, so this product stays valid for the rest of
            // the search and rejects impossible norms before cofactorization.
            if self.closed_product.get().is_none() {
                let mut primes = runtime.primes[0].clone();
                primes.extend(forest.registered_primes(0));
                let product = Product::new(&primes, true, control)?;
                let _ = self.closed_product.set(product);
            }
            if !self
                .closed_product
                .get()
                .ok_or("closed descent product was not initialized")?
                .smooth(exact_norm, control)?
            {
                return Ok(None);
            }
        }
        let Some(factors) = forest.factor(exact_norm, control)? else {
            return Ok(None);
        };
        let Some(terms) = factored_terms(lift, &factors, control)? else {
            return Ok(None);
        };
        let lookup = |column: &Column| {
            runtime
                .logs
                .get(column)
                .or_else(|| forest.logs().get(column))
                .cloned()
        };
        let mut missing = terms
            .iter()
            .filter(|(column, _, _)| lookup(column).is_none())
            .map(|(column, _, _)| column.clone())
            .collect::<Vec<_>>();
        missing.sort_by(|a, b| b.prime().cmp(&a.prime()).then(a.cmp(b)));
        missing.dedup();
        if missing
            .iter()
            .any(|column| !column.prime().is_some_and(|q| q <= forest.bound()))
        {
            return Ok(None);
        }
        if !missing.is_empty() && !forest.resolve(&missing, control)? {
            return Ok(None);
        }
        let mut logarithm = BigUint::zero();
        for (column, exponent, sign) in terms {
            let value = runtime
                .logs
                .get(&column)
                .or_else(|| forest.logs().get(&column))
                .ok_or("missing certified recursive quartic ideal")?;
            let term = value * exponent % &runtime.group.n;
            logarithm = if sign < 0 {
                (logarithm + &runtime.group.n - term) % &runtime.group.n
            } else {
                (logarithm + term) % &runtime.group.n
            };
        }
        let full = runtime.evaluator.side_vector(0, lift)?;
        let lambda = runtime.units.project_side(0, &full)?;
        let value = (logarithm + &runtime.kappa[0] * lambda) % &runtime.group.n;
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
        let actual = image(lift, &runtime.alpha, &runtime.group.p);
        if runtime.generator.pow(&(&h * &value), &runtime.group.p)
            != actual.pow(&h, &runtime.group.p)
        {
            return Err("recursive quartic lift failed exact field verification".into());
        }
        control.check()?;
        Ok(Some(value))
    }
    fn linear(
        &self,
        runtime: &Runtime,
        target: &Fp2,
        inverse_im: &BigUint,
        control: &linear::Control,
    ) -> Result<Option<BigUint>> {
        if target.im.is_zero() {
            return Ok(Some(BigUint::zero()));
        }
        let p = &runtime.group.p;
        let b = &target.im * inverse_im % p;
        let a = (&target.re + p - (&b * &runtime.alpha.re % p)) % p;
        let ratio = a * b.modinv(p).ok_or("zero projective denominator")? % p;
        let [lift, _] = polynomial::gauss(p, &ratio)?;
        if !residue(&(&lift[0] - BigInt::from(ratio) * &lift[1]), p).is_zero() {
            return Err("individual-log lift failed its projective congruence".into());
        }
        if runtime.forest.is_none() {
            let Some(v) = primitive([lift[0].clone(), lift[1].clone(), 0.into(), 0.into()], p)
            else {
                return Ok(None);
            };
            let pair = [v[0].clone(), v[1].clone()];
            let norms = runtime.norms(&pair);
            if !self.products[0].smooth(&norms[0], control)?
                && !self.products[1].smooth(&norms[1], control)?
            {
                return Ok(None);
            }
        }
        runtime.leaf(&lift, control)
    }
}

fn valuation(v: &Vector, q: u64, root: u64, limit: u32, control: &linear::Control) -> Result<u32> {
    control.check()?;
    if !(1..=4096).contains(&limit) || q < 3 || root >= q {
        return Err("invalid bounded quartic valuation input".into());
    }
    let prime = BigUint::from(q);
    let root_mod = BigUint::from(root);
    if (root_mod.pow(4) + 1u32) % &prime != BigUint::zero() {
        return Err("invalid initial quartic Hensel root".into());
    }
    let derivative = (BigUint::from(4u32) * root_mod.pow(3)) % &prime;
    let inverse = derivative.modinv(&prime).ok_or("ramified quartic root")?;
    let mut root = root_mod;
    let mut modulus = prime.clone();
    for level in 1..=limit + 1 {
        control.check()?;
        let m = BigInt::from(modulus.clone());
        let r = BigInt::from(root.clone());
        let value = v
            .iter()
            .rev()
            .fold(BigInt::zero(), |a, b| (a * &r + b) % &m);
        if !value.is_zero() {
            return Ok(level - 1);
        }
        if level > limit {
            return Err("quartic valuation exceeds its exact norm exponent".into());
        }
        let f = root.pow(4) + 1u32;
        if (&f % &modulus) != BigUint::zero() {
            return Err("invalid Hensel root prefix".into());
        }
        let quotient = f / &modulus % &prime;
        let digit = (&prime - quotient * &inverse % &prime) % &prime;
        root += &digit * &modulus;
        modulus *= &prime;
    }
    unreachable!()
}

// A proved prime q splits completely in Q(zeta_8) exactly when q = 1 mod 8.
// A quadratic nonresidue raised to (q-1)/8 yields a root of x^4 + 1.
fn ordinary_roots(q: u64) -> Result<Option<Vec<(u64, Column, i32)>>> {
    if q % 8 != 1 {
        return Ok(None);
    }
    let mul = |a: u64, b: u64| (u128::from(a) * u128::from(b) % u128::from(q)) as u64;
    let power = |mut base: u64, mut exponent: u64| {
        let mut result = 1u64;
        while exponent != 0 {
            if exponent & 1 != 0 {
                result = mul(result, base);
            }
            base = mul(base, base);
            exponent >>= 1;
        }
        result
    };
    let nonresidue = (2..q.min(4098))
        .find(|&candidate| power(candidate, (q - 1) / 2) == q - 1)
        .ok_or("bounded quartic nonresidue search exhausted")?;
    let r = power(nonresidue, (q - 1) / 8);
    let r3 = mul(mul(r, r), r);
    let mut roots = vec![r, q - r, r3, q - r3];
    roots.sort_unstable();
    roots.dedup();
    if roots.len() != 4 || roots.iter().any(|&x| mul(mul(x, x), mul(x, x)) != q - 1) {
        return Err("recursive quartic roots failed exact membership".into());
    }
    roots
        .into_iter()
        .map(|root| orbit(0, q, root).map(|(column, sign)| (root, column, sign)))
        .collect::<Result<Vec<_>>>()
        .map(Some)
}

fn factored_terms(
    lift: &Vector,
    factors: &[(u64, u32)],
    control: &linear::Control,
) -> Result<Option<Vec<(Column, u32, i32)>>> {
    let mut terms = Vec::new();
    for &(q, exponent) in factors {
        control.check()?;
        // Two is totally ramified and has zero anti-invariant logarithm.
        if q == 2 {
            continue;
        }
        let Some(roots) = ordinary_roots(q)? else {
            return Ok(None);
        };
        let mut accounted = 0u32;
        for (root, column, sign) in roots {
            let value = valuation(lift, q, root, exponent, control)?;
            accounted += value;
            if value != 0 {
                terms.push((column, value, sign));
            }
        }
        if accounted != exponent {
            return Err("recursive quartic valuations do not reconstruct the norm".into());
        }
    }
    Ok(Some(terms))
}

fn candidates(basis: [Vector; 4], p: &BigUint, full: bool) -> Vec<(BigUint, Vector)> {
    let mut unique = std::collections::BTreeSet::new();
    for vector in &basis {
        if let Some(v) = primitive(vector.clone(), p) {
            unique.insert(v);
        }
    }
    for i in 0..4 {
        for j in i + 1..4 {
            for sign in [-1i32, 1] {
                let v = std::array::from_fn(|k| &basis[i][k] + BigInt::from(sign) * &basis[j][k]);
                if let Some(v) = primitive(v, p) {
                    unique.insert(v);
                }
            }
        }
    }
    if full {
        // One representative of every ternary coefficient vector up to sign.
        // The existing singles and pairs remain, while triples and quadruples
        // amortize the expensive exact LLL basis over more smoothness tests.
        for mask in 0..81u32 {
            let mut digits = mask;
            let coefficients: [i32; 4] = std::array::from_fn(|_| {
                let digit = (digits % 3) as i32 - 1;
                digits /= 3;
                digit
            });
            if coefficients.iter().filter(|&&x| x != 0).count() < 3
                || coefficients.iter().find(|&&x| x != 0) != Some(&1)
            {
                continue;
            }
            let v = std::array::from_fn(|k| {
                basis
                    .iter()
                    .zip(coefficients)
                    .fold(BigInt::zero(), |sum, (row, c)| sum + &row[k] * c)
            });
            if let Some(v) = primitive(v, p) {
                unique.insert(v);
            }
        }
    }
    let mut values: Vec<_> = unique.into_iter().map(|v| (norm(&v), v)).collect();
    values.sort();
    values
}

fn expanded_candidates(p: &BigUint) -> Result<bool> {
    // The five-target signed SS-128 comparison favors all 40 ternary vectors.
    // Other field sizes retain the measured 16-vector path until their own
    // complete signed solves justify changing the default.
    match std::env::var("ECDLP_QUARTIC_CANDIDATES").as_deref() {
        Ok("16") => Ok(false),
        Ok("40") => Ok(true),
        Err(std::env::VarError::NotPresent) => Ok(p.bits() == 128),
        _ => Err("ECDLP_QUARTIC_CANDIDATES must be 16 or 40".into()),
    }
}

pub(super) fn search(
    runtime: &Runtime,
    input: &Fp2,
    trials: u64,
    seed: u64,
    control: &linear::Control,
    purpose: cache::Purpose,
) -> Result<(BigUint, u64)> {
    let setup = Prepared::new(runtime, control)?;
    let p = &runtime.group.p;
    let n = &runtime.group.n;
    let h = (p * p - 1u32) / n;
    let h_inverse = (&h % n).modinv(n).ok_or("singular field-log projection")?;
    let inverse_im = runtime
        .alpha
        .im
        .modinv(p)
        .ok_or("degenerate common field root")?;
    if runtime.forest.is_none() && p.bits() >= 128 && control.thread_limit() > 1 {
        return parallel::search(
            runtime,
            &setup,
            input,
            trials,
            seed,
            control,
            purpose,
            &h,
            &h_inverse,
            &inverse_im,
        );
    }
    let mut rng = SplitMix64::new(seed);
    let bytes: Vec<_> = (0..2).flat_map(|_| rng.next_u64().to_le_bytes()).collect();
    let mut shift = BigUint::from_bytes_le(&bytes) % n;
    let mut target = input.multiply(&runtime.generator.pow(&shift, p), p);
    let projected_input = input.pow(&h, p);
    let step = runtime.generator.pow(&h, p);
    let mut projected = projected_input.multiply(&step.pow(&shift, p), p);
    let mut count = 0;
    let full_candidates = expanded_candidates(p)?;
    while count < trials {
        control.check()?;
        // The two-coefficient norm is about p squared; on large fields keep
        // its useful first attempt without repeating it at every shift.
        if p.bits() < 128 || count == 0 {
            count += 1;
            if let Some(value) = setup.linear(runtime, &target, &inverse_im, control)? {
                let result = (value + n - &shift) % n;
                if runtime.generator.pow(&(&h * &result), p) != projected_input {
                    return Err("linear lift failed exact field verification".into());
                }
                runtime.remember(input, &result, purpose, control)?;
                return Ok((result, count));
            }
        }
        if count == trials {
            break;
        }
        if p.bits() >= 128 && control.thread_limit() > 1 {
            if let Some(workspace) = &runtime.forest {
                let forest = workspace
                    .try_borrow()
                    .map_err(|_| "recursive workspace is already in use")?;
                if !forest.has_capacity() {
                    // The roster cannot admit another ideal. Screen remaining
                    // Frobenius shifts on several cores using only certified
                    // logs, including those exported during this forest run.
                    let mut logs = runtime.logs.clone();
                    for (column, value) in forest.logs() {
                        if let Some(previous) = logs.get(column) {
                            if previous != value {
                                return Err(
                                    "recursive workspace and base logarithms disagree".into()
                                );
                            }
                        } else {
                            logs.insert(column.clone(), value.clone());
                        }
                    }
                    let (progress_path, base_record_sha256) = forest.shift_progress();
                    let base_record_sha256 = base_record_sha256.to_owned();
                    drop(forest);
                    let closed = Prepared::with_logs(runtime, &logs, control)?;
                    let view = ReadOnly {
                        logs: &logs,
                        ..ReadOnly::from(runtime)
                    };
                    let (result, used) = parallel::search_workers(
                        &view,
                        &closed,
                        &projected_input,
                        &shift,
                        trials,
                        count,
                        control,
                        &h,
                        &h_inverse,
                        Some((&progress_path, &base_record_sha256)),
                    )?;
                    runtime.remember(input, &result, purpose, control)?;
                    return Ok((result, used));
                }
            }
        }
        let basis = lattice::basis(&runtime.alpha, &projected, p, control)?;
        for (index, (exact_norm, lift)) in candidates(basis, p, full_candidates)
            .into_iter()
            .enumerate()
        {
            if count == trials {
                break;
            }
            count += 1;
            control.check()?;
            let value = image(&lift, &runtime.alpha, p);
            if value.re.is_zero() && value.im.is_zero() {
                continue;
            }
            if value != projected.multiply(&conjugate(&value, p), p) {
                return Err("quartic lift failed its complete Frobenius congruence".into());
            }
            let mut log = setup.leaf_with_norm(runtime, &lift, &exact_norm, control)?;
            // One best-norm lift per shift may enter the durable special-q
            // descent forest. All other candidates keep the cheap known-log
            // screen, preserving the bounded trial and workspace budgets.
            if log.is_none() && index == 0 {
                log = setup.leaf_recursive(runtime, &lift, &exact_norm, control)?;
            }
            if let Some(log) = log {
                let result = (log * 2u32 * &h_inverse + n - &shift) % n;
                if runtime.generator.pow(&(&h * &result), p) != projected_input {
                    return Err("Frobenius lift failed exact field verification".into());
                }
                runtime.remember(input, &result, purpose, control)?;
                return Ok((result, count));
            }
        }
        shift = (shift + 1u32) % n;
        target = target.multiply(&runtime.generator, p);
        projected = projected.multiply(&step, p);
    }
    Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into())
}

#[cfg(test)]
mod tests;
