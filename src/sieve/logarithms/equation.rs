//! Canonical named equations, independent of any finite matrix column table.
use super::*;
use std::collections::btree_map::Entry;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Key {
    pub terms: Vec<(Column, String)>,
    pub right: String,
}
pub(super) struct Normalizer {
    pub units: units::AntiUnits,
    pub field_generator: [String; 2],
    polynomial: String,
    alpha_half: BigUint,
    inverse_eight: BigUint,
    exceptions: relations::exceptional::Rules,
}
impl Normalizer {
    pub fn new(proof: units::Witness) -> Result<Self> {
        let units = proof.into_anti(None)?;
        Self::from_units(units)
    }
    pub fn new_controlled(
        proof: units::Witness,
        control: &crate::sieve::linear::Control,
    ) -> Result<Self> {
        control.check()?;
        let result = Self::from_units(proof.into_anti(Some(control))?)?;
        control.check()?;
        Ok(result)
    }
    fn from_units(units: units::AntiUnits) -> Result<Self> {
        let p = &units.order;
        let polynomial = units.proof.polynomial().digest()?;
        let field_generator = generator(units.proof.polynomial(), p)?;
        let inverse_two = BigUint::from(2u32).modinv(p).ok_or("even subgroup order")?;
        let inverse_eight = BigUint::from(8u32)
            .modinv(p)
            .ok_or("invalid logarithm scale")?;
        let alpha_half = &units.alpha * inverse_two % p;
        let exceptions =
            relations::exceptional::Rules::new(&units.proof.polynomial().polynomials()?[1])?;
        Ok(Self {
            units,
            field_generator,
            polynomial,
            alpha_half,
            inverse_eight,
            exceptions,
        })
    }
    pub fn check(&self, manifest: &relations::Manifest) -> Result<()> {
        manifest.require_two_sided()?;
        if manifest.polynomial().digest()? != self.polynomial {
            return Err("unit witness and relation polynomials differ".into());
        }
        Ok(())
    }
    pub fn equation(&self, relation: &relations::Row) -> Result<Option<Key>> {
        let p = &self.units.order;
        let mut row: BTreeMap<Column, BigUint> = BTreeMap::new();
        for (side, powers) in relation.powers.iter().enumerate() {
            for exponent in powers {
                let Some((column, signed)) = self.contribution(side, exponent, relation)? else {
                    continue;
                };
                let value = BigUint::from(signed.unsigned_abs()) % p;
                let negative = (signed < 0) ^ (side == 1);
                let value = if negative && !value.is_zero() {
                    p - value
                } else {
                    value
                };
                match row.entry(column) {
                    Entry::Occupied(mut entry) => {
                        let current = entry.get_mut();
                        *current += value;
                        *current %= p;
                        if current.is_zero() {
                            entry.remove();
                        }
                    }
                    Entry::Vacant(entry) => {
                        if !value.is_zero() {
                            entry.insert(value);
                        }
                    }
                }
            }
        }
        let projected = self.units.project(&relation.full_maps)?;
        // L(J)=kappa_g*lambda_g(alpha)/2; the quartic unit sets scale eight.
        let correction = (&projected[1] + p - &self.alpha_half) % p;
        if !correction.is_zero() {
            row.insert(Column::QuadraticUnit {}, p - correction);
        }
        let right = (p - (&projected[0] * &self.inverse_eight % p)) % p;
        let Some(first) = row.values().next() else {
            if !right.is_zero() {
                return Err(
                    "a proved relation produced a contradictory zero logarithm equation".into(),
                );
            }
            return Ok(None);
        };
        let scale = if first.is_one() {
            BigUint::one()
        } else {
            first.modinv(p).ok_or("noninvertible logarithm row pivot")?
        };
        Ok(Some(Key {
            terms: row
                .into_iter()
                .map(|(c, v)| (c, (v * &scale % p).to_str_radix(16)))
                .collect(),
            right: (right * scale % p).to_str_radix(16),
        }))
    }
    pub fn contribution(
        &self,
        side: usize,
        power: &relations::Power,
        relation: &relations::Row,
    ) -> Result<Option<(Column, i32)>> {
        if side == 1 {
            if let Some(rule) = self.exceptions.rule(power.prime)? {
                let (tag, exponent) = rule.contribution(relation.a, relation.b, power.exponent)?;
                if power.root != tag {
                    return Err("incorrect exceptional log branch".into());
                }
                return Ok((exponent != 0).then_some((
                    Column::QuadraticExceptional { prime: power.prime },
                    exponent,
                )));
            }
        }
        let (column, sign) = orbit(side, power.prime, power.root)?;
        let exponent =
            i32::try_from(power.exponent).map_err(|_| "log exponent exceeds signed range")?;
        Ok(Some((column, sign * exponent)))
    }
}
