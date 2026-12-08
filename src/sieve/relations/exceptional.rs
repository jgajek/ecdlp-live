//! Maximal-order quadratic valuations in the Frobenius anti-projection.
//! Norm exponents remain complete even when a fixed ideal contributes no log.
use super::*;
use std::{collections::BTreeMap, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(super) enum Version {
    MaximalOrderAntiV1,
}

enum Kind {
    Leading,
    Fixed,
    SplitOdd {
        scale: BigInt,
        twice_t: u32,
        root: u64,
    },
    SplitTwo,
}
pub(in crate::sieve) struct Rule {
    prime: u64,
    u: BigInt,
    v: BigInt,
    kind: Kind,
}
pub(in crate::sieve) struct Rules {
    u: BigInt,
    v: BigInt,
    discriminant: BigInt,
    cache: RefCell<BTreeMap<u64, Rc<Rule>>>,
}
fn residue(n: &BigInt, p: u64) -> u64 {
    let p = BigInt::from(p);
    ((n % &p + &p) % p).to_u64().unwrap()
}
impl Rules {
    pub fn new(g: &[BigInt]) -> Result<Self> {
        if g.len() != 3 || g[2] <= BigInt::zero() || g[0] != -&g[2] {
            return Err("exceptional anti-ideals require v*x^2+u*x-v with v positive".into());
        }
        Ok(Self {
            u: g[1].clone(),
            v: g[2].clone(),
            discriminant: &g[1] * &g[1] + 4 * &g[2] * &g[2],
            cache: RefCell::new(BTreeMap::new()),
        })
    }
    pub fn rule(&self, p: u64) -> Result<Option<Rc<Rule>>> {
        if !(2..=1_000_000_000_000).contains(&p) {
            return Err("exceptional prime outside supported bounds".into());
        }
        if residue(&self.v, p) != 0 && residue(&self.discriminant, p) != 0 {
            return Ok(None);
        }
        if let Some(rule) = self.cache.borrow().get(&p) {
            return Ok(Some(rule.clone()));
        }
        // Divisibility alone does not prove primality, even below the base bound.
        if !cofactor::prime64_reference(&BigUint::from(p)) {
            return Err("composite quadratic exceptional prime".into());
        }
        let kind = if residue(&self.v, p) == 0 {
            if residue(&self.u, p) == 0 {
                return Err("nonprimitive quadratic coefficients".into());
            }
            Kind::Leading
        } else if p == 2 {
            let m = &self.discriminant / 4;
            if residue(&m, 8) == 1 {
                Kind::SplitTwo
            } else {
                Kind::Fixed
            }
        } else {
            let mut m = self.discriminant.clone();
            let mut d = 0;
            while residue(&m, p) == 0 {
                m /= p;
                d += 1;
            }
            if d % 2 != 0 {
                Kind::Fixed
            } else {
                match batch::generate::square_root(residue(&m, p), p)? {
                    None => Kind::Fixed,
                    Some(root) => Kind::SplitOdd {
                        scale: BigInt::from(p).pow(d / 2),
                        twice_t: d,
                        root,
                    },
                }
            }
        };
        let rule = Rc::new(Rule {
            prime: p,
            u: self.u.clone(),
            v: self.v.clone(),
            kind,
        });
        let mut cache = self.cache.borrow_mut();
        if cache.len() >= 1024 {
            cache.pop_first();
        }
        cache.insert(p, rule.clone());
        Ok(Some(rule))
    }
}
impl Rule {
    /// Return the serialized local branch tag and signed canonical log exponent.
    /// Fixed ideals and rational scalars keep their norm power with contribution 0.
    pub fn contribution(&self, a: i32, b: u32, exponent: u32) -> Result<(u64, i32)> {
        if b == 0
            || gcd(u128::from(a.unsigned_abs()), u128::from(b)) != 1
            || !(1..=192).contains(&exponent)
        {
            return Err("invalid exceptional primitive pair or exponent".into());
        }
        self.contribution_primitive(BigInt::from(a), BigInt::from(b), exponent)
    }
    /// Target splitting uses lattice coefficients wider than collection rows.
    /// Keep the journal's 192-bit bound in contribution(), and check the exact
    /// valuation again here before any signed exponent enters a logarithm.
    pub fn contribution_big(&self, a: &BigInt, b: &BigInt, exponent: u32) -> Result<(u64, i32)> {
        let (mut x, mut y) = (a.magnitude().clone(), b.magnitude().clone());
        while !y.is_zero() {
            (x, y) = (y.clone(), x % y);
        }
        if b <= &BigInt::zero() || !x.is_one() || !(1..=i32::MAX as u32).contains(&exponent) {
            return Err("invalid exceptional primitive pair or exponent".into());
        }
        self.contribution_primitive(a.clone(), b.clone(), exponent)
    }
    fn contribution_primitive(&self, a: BigInt, b: BigInt, exponent: u32) -> Result<(u64, i32)> {
        let mut n = &self.v * (&a * &a - &b * &b) - &self.u * &a * &b;
        if n.is_zero() || u64::from(exponent) > n.bits() {
            return Err("zero exceptional norm or impossible exponent".into());
        }
        let mut actual = 0;
        while residue(&n, self.prime) == 0 {
            n /= self.prime;
            actual += 1;
        }
        if actual != exponent {
            return Err("incorrect exceptional norm exponent".into());
        }
        let p = self.prime;
        let e = exponent as i32;
        Ok(match &self.kind {
            Kind::Leading => {
                if residue(&a, p) == 0 {
                    (0, e)
                } else if residue(&b, p) == 0 {
                    (p, -e)
                } else {
                    return Err("leading prime divides neither primitive coordinate".into());
                }
            }
            Kind::Fixed => (0, 0),
            Kind::SplitOdd {
                scale,
                twice_t,
                root,
            } => {
                if exponent <= *twice_t {
                    if !exponent.is_multiple_of(2) {
                        return Err("odd rational-scalar valuation".into());
                    }
                    (p, 0)
                } else {
                    let aa = 2 * &self.v * &a - &self.u * &b;
                    if &aa % scale != BigInt::zero() || residue(&b, p) == 0 {
                        return Err("invalid split conductor cancellation".into());
                    }
                    let aa = aa / scale;
                    let plus = residue(&(&aa + &b * *root), p) == 0;
                    let minus = residue(&(&aa - &b * *root), p) == 0;
                    if plus == minus {
                        return Err("ambiguous split conductor branch".into());
                    }
                    let count = (exponent - twice_t) as i32;
                    if plus {
                        (*root, count)
                    } else {
                        (p - root, -count)
                    }
                }
            }
            Kind::SplitTwo => {
                let aa: BigInt = &self.v * &a - (&self.u / 2 + 1) * &b;
                if exponent < 3
                    || residue(&a, 2) != 1
                    || residue(&b, 2) != 1
                    || residue(&aa, 2) != 0
                {
                    return Err("invalid split-two valuation".into());
                }
                let tag = residue(&(aa / 2), 2);
                (tag, if tag == 0 { e - 2 } else { 2 - e })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_branches_match_independent_hensel_vectors() {
        let mut digest = Sha256::new();
        let mut count = 0u32;
        for v in 1u32..=24 {
            for u in -24i32..=24 {
                let d = u * u + 4 * (v * v) as i32;
                let square = (0..=60).any(|n| n * n == d);
                if gcd(u128::from(u.unsigned_abs()), u128::from(v)) != 1 || square {
                    continue;
                }
                let rules = Rules::new(&[-BigInt::from(v), u.into(), v.into()]).unwrap();
                for p in [2u64, 3, 5, 7, 11, 13, 17, 19] {
                    let Some(rule) = rules.rule(p).unwrap() else {
                        continue;
                    };
                    for a in -8i32..=8 {
                        for b in 1u32..=8 {
                            if gcd(u128::from(a.unsigned_abs()), u128::from(b)) != 1 {
                                continue;
                            }
                            let g = i64::from(v) * (i64::from(a).pow(2) - i64::from(b).pow(2))
                                - i64::from(u) * i64::from(a) * i64::from(b);
                            if g == 0 {
                                continue;
                            }
                            let mut n = g.unsigned_abs();
                            let mut exponent = 0u32;
                            while n.is_multiple_of(p) {
                                n /= p;
                                exponent += 1;
                            }
                            if exponent == 0 {
                                continue;
                            }
                            let (tag, signed) = rule.contribution(a, b, exponent).unwrap();
                            if a != 0 {
                                let rotated_a = if a > 0 { -(b as i32) } else { b as i32 };
                                let rotated = rule
                                    .contribution(rotated_a, a.unsigned_abs(), exponent)
                                    .unwrap();
                                assert_eq!(rotated.1, -signed);
                            }
                            digest.update(u.to_le_bytes());
                            digest.update(v.to_le_bytes());
                            digest.update(p.to_le_bytes());
                            digest.update(a.to_le_bytes());
                            digest.update(b.to_le_bytes());
                            digest.update(exponent.to_le_bytes());
                            digest.update(0u32.to_le_bytes());
                            digest.update(tag.to_le_bytes());
                            digest.update(signed.to_le_bytes());
                            count += 1;
                            assert!(rule.contribution(a, b, exponent + 1).is_err());
                        }
                    }
                }
            }
        }
        assert_eq!(count, 36920);
        assert_eq!(
            hex::encode(digest.finalize()),
            "1c043c036f0892ff01492d21551673ae5cab7313c11edd507d7936197eb91c32"
        );
    }
    #[test]
    fn composite_divisors_are_not_exceptional_primes() {
        let rules = Rules::new(&[BigInt::from(-543), 1.into(), 543.into()]).unwrap();
        assert!(rules.rule(543).is_err());
        assert!(rules.rule(3).unwrap().is_some());
        assert!(rules.rule(181).unwrap().is_some());
    }
    #[test]
    fn wide_targets_match_independent_hensel_branch_valuations() {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../../../fixtures/quadratic-target-vectors.json"
        ))
        .unwrap();
        let mut wide_exponents = 0;
        for row in fixture["vectors"].as_array().unwrap() {
            let integer =
                |key: &str| BigInt::parse_bytes(row[key].as_str().unwrap().as_bytes(), 10).unwrap();
            let (u, v, a, b) = (integer("u"), integer("v"), integer("a"), integer("b"));
            let rules = Rules::new(&[-&v, u, v]).unwrap();
            let rule = rules.rule(row["prime"].as_u64().unwrap()).unwrap().unwrap();
            let e = row["exponent"].as_u64().unwrap() as u32;
            let expected = (
                row["tag"].as_u64().unwrap(),
                row["signed"].as_i64().unwrap() as i32,
            );
            assert_eq!(rule.contribution_big(&a, &b, e).unwrap(), expected);
            assert!(rule.contribution_big(&a, &b, e + 1).is_err());
            assert!(rule.contribution_big(&a, &b, u32::MAX).is_err());
            assert!(rule.contribution_big(&(&a * 2), &(&b * 2), e).is_err());
            assert!(rule.contribution_big(&a, &(-&b), e).is_err());
            wide_exponents += usize::from(e > 192);
        }
        assert!(wide_exponents >= 12);
        assert!(fixture["vectors"].as_array().unwrap().len() >= 100);
    }
}
