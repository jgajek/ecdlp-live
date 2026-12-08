//! Shared native collector boundary for persistent on-demand special-q jobs.
use super::*;
use crate::sieve::linear::Control;

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::sieve) struct Config {
    pub radius: u32,
    pub b_max: u32,
    pub large_prime_bound: u64,
    pub large_primes: u32,
    pub cofactor_work: u64,
}
pub(in crate::sieve) struct Collector {
    proof: VerifiedBase,
    template: Manifest,
    model: norms::Model,
}
pub(in crate::sieve) struct Progress {
    pub source: Snapshot,
    pub cursor: u64,
    pub total: u64,
}
impl Collector {
    #[cfg(test)]
    pub(in crate::sieve) fn seed_test_journal(
        &self,
        directory: &Path,
        job: &Manifest,
        rows: &[Row],
    ) -> Result<()> {
        let ctx = self.proof.context(job)?;
        for row in rows {
            ctx.verify(job, row)?;
        }
        runtime::atomic_json(&directory.join("manifest.json"), job)?;
        let mut log = journal::Log::open(&directory.join("relations.bin"), job, &ctx, true)?;
        log.append(job.total(), rows, 8_388_608)
    }
    pub fn new(base: Arc<FactorBase>, config: &Config) -> Result<Self> {
        let fields = base.polynomial().polynomials()?;
        let template = Manifest {
            schema: SCHEMA.into(),
            method: LARGE_METHOD.into(),
            factor_base: base.clone(),
            radius: config.radius,
            b_max: config.b_max,
            quadratic_denominator: denominator(&fields[1]),
            large_primes: Some(LargePrimePlan {
                bound: config.large_prime_bound,
                max_per_side: config.large_primes,
                cofactor_work: config.cofactor_work,
            }),
            special_q: None,
            cofactor_seed: Some(CofactorSeed::NormV1),
            quadratic_root: false,
            quadratic_exceptions: None,
            b_min: None,
        };
        let proof = VerifiedBase::new(base)?;
        let ctx = proof.context(&template)?;
        Ok(Self {
            proof,
            template,
            model: ctx.model,
        })
    }
    pub fn job(&self, side: usize, prime: u64, root: u64) -> Result<Option<Manifest>> {
        let mut job = self.template.clone();
        job.method = LATTICE_LARGE_METHOD.into();
        job.special_q = Some(lattice::Plan::new(side, prime, root)?);
        job.quadratic_root = true;
        let Some(end) = sampling::Plan::fit_b_max(&job, &self.model)? else {
            return Ok(None);
        };
        job.b_max = end;
        self.proof.context(&job)?;
        Ok(Some(job))
    }
    /// Read only after taking the child OS lock. Internal resume may repair an
    /// incomplete final write, but complete corruption still fails closed.
    pub fn progress(
        &self,
        directory: &Path,
        expected: &Manifest,
        control: &Control,
    ) -> Result<Progress> {
        control.check()?;
        let _lock = runtime::JobLock::acquire(&directory.join("collection.lock"))?;
        let manifest = directory.join("manifest.json");
        let journal = directory.join("relations.bin");
        let empty = || Progress {
            source: Snapshot {
                manifest: expected.clone(),
                rows: Vec::new(),
            },
            cursor: 0,
            total: expected.total(),
        };
        if !manifest.try_exists()? {
            if journal.try_exists()? {
                return Err("descent journal exists without its manifest".into());
            }
            return Ok(empty());
        }
        if load(directory)?.digest()? != expected.digest()? {
            return Err("descent child manifest differs from its saved plan".into());
        }
        if !journal.try_exists()? {
            return Ok(empty());
        }
        if fs::metadata(&journal)?.len() > 8_388_608 {
            return Err("descent child journal exceeds eight MiB".into());
        }
        let ctx = self.proof.context(expected)?;
        let mut source = empty().source;
        let log = journal::Log::visit_checked(
            &journal,
            expected,
            &ctx,
            true,
            &|| control.check(),
            &mut |row| {
                if source.rows.len() == 4096 {
                    return Err("descent child exceeds 4096 accepted rows".into());
                }
                source.rows.push(row.clone());
                Ok(())
            },
        )?;
        Ok(Progress {
            source,
            cursor: log.state.cursor,
            total: expected.total(),
        })
    }
    pub fn advance(
        &self,
        directory: &Path,
        expected: &Manifest,
        rows: u64,
        control: &Control,
    ) -> Result<Progress> {
        control.check()?;
        if !(1..=16).contains(&rows) {
            return Err("invalid descent collection chunk".into());
        }
        collect_with(
            Args {
                directory: directory.into(),
                factor_base: None,
                quadratic_only: false,
                quadratic_root: false,
                quadratic_exceptions: false,
                sieve_first: Some(
                    if expected.special_q.as_ref().ok_or("missing descent q")?.side == 0 {
                        FirstSide::Quartic
                    } else {
                        FirstSide::Quadratic
                    },
                ),
                special_q: None,
                special_q_root: None,
                special_q_side: None,
                radius: None,
                b_min: None,
                b_max: None,
                large_primes: None,
                large_prime_bound: None,
                cofactor_work: None,
                // Execution uses the exact shared deadline supplied below.
                seconds: 1,
                rows,
                max_bytes: 8_388_608,
            },
            control.stop_flag(),
            control.deadline(),
            Some((expected, &self.proof, None)),
        )?;
        self.progress(directory, expected, control)
    }
}

#[cfg(test)]
mod tests;
