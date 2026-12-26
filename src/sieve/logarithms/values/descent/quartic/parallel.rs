//! Disjoint Frobenius shift families, replayed with immutable certified data.
use super::*;
use crate::runtime;
use serde::{Deserialize, Serialize};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

const OLD_PROGRESS_SCHEMA: &str = "ecdlp-participant/field-shift-progress/v1";
const PROGRESS_SCHEMA: &str = "ecdlp-participant/field-shift-progress/v2";
const PROGRESS_BYTES: u64 = 32 * 1024 * 1024;
const SAVE_EVERY: u64 = 256;
// There are fewer than 40,000 quartic ideal orbits below the one-prime
// cofactor bound, so this cap accommodates the whole bounded search table.
const MAX_PARTIAL_COLUMNS: usize = 65_536;
const MAX_EQUATIONS_PER_COLUMN: usize = 4;

mod hex_biguint {
    use super::*;
    use serde::{Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer>(
        value: &BigUint,
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_str_radix(16))
    }
    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<BigUint, D::Error> {
        let value = String::deserialize(deserializer)?;
        if value.is_empty()
            || value.len() > 128
            || (value.len() > 1 && value.starts_with('0'))
            || !value
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err(serde::de::Error::custom(
                "invalid canonical partial-equation hexadecimal",
            ));
        }
        BigUint::parse_bytes(value.as_bytes(), 16)
            .ok_or_else(|| serde::de::Error::custom("invalid partial-equation hexadecimal"))
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PartialEquation {
    #[serde(with = "hex_biguint")]
    base: BigUint,
    #[serde(with = "hex_biguint")]
    coefficient: BigUint,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct SavedPartial {
    column: Column,
    equations: Vec<PartialEquation>,
}
// A quartic lift gives log(gamma) = known + signed_coefficient * L,
// where L is one uncertified ideal logarithm. Frobenius conjugation gives
// target = 2 * h^{-1} * log(gamma) - shift in the subgroup of order n.
fn partial_equation(
    known: &BigUint,
    signed_coefficient: i64,
    shift: &BigUint,
    h_inverse: &BigUint,
    order: &BigUint,
) -> PartialEquation {
    let base = (known * 2u32 * h_inverse + order - shift) % order;
    let magnitude = BigUint::from(signed_coefficient.unsigned_abs()) * 2u32 * h_inverse % order;
    let coefficient = if signed_coefficient < 0 && !magnitude.is_zero() {
        order - magnitude
    } else {
        magnitude
    };
    PartialEquation { base, coefficient }
}
// Two independent coefficients for the same ideal eliminate L. The caller
// still checks the resulting target against the exact field power.
fn pair_equations(
    left: &PartialEquation,
    right: &PartialEquation,
    order: &BigUint,
) -> Result<Option<BigUint>> {
    let denominator = (&left.coefficient + order - &right.coefficient) % order;
    if denominator.is_zero() {
        if left.base != right.base {
            return Err("inconsistent one-missing-ideal lift equations".into());
        }
        return Ok(None);
    }
    let numerator = (&right.base + order - &left.base) % order;
    let unknown = numerator
        * denominator
            .modinv(order)
            .ok_or("noninvertible one-missing-ideal coefficient")?
        % order;
    Ok(Some((&left.base + &left.coefficient * unknown) % order))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressRecord {
    schema: String,
    key: String,
    workers: usize,
    completed: Vec<u64>,
    #[serde(default)]
    partials: Vec<SavedPartial>,
    checksum: String,
}
impl ProgressRecord {
    fn new(
        key: String,
        workers: usize,
        completed: Vec<u64>,
        partials: Vec<SavedPartial>,
    ) -> Result<Self> {
        let mut record = Self {
            schema: PROGRESS_SCHEMA.into(),
            key,
            workers,
            completed,
            partials,
            checksum: String::new(),
        };
        record.checksum = record.digest()?;
        record.verify()?;
        Ok(record)
    }
    fn digest(&self) -> Result<String> {
        if self.schema == OLD_PROGRESS_SCHEMA {
            digest(&(&self.schema, &self.key, self.workers, &self.completed))
        } else {
            digest(&(
                &self.schema,
                &self.key,
                self.workers,
                &self.completed,
                &self.partials,
            ))
        }
    }
    fn verify(&self) -> Result<()> {
        if ![OLD_PROGRESS_SCHEMA, PROGRESS_SCHEMA].contains(&self.schema.as_str())
            || (self.schema == OLD_PROGRESS_SCHEMA && !self.partials.is_empty())
            || self.key.len() != 64
            || !self.key.bytes().all(|b| b.is_ascii_hexdigit())
            || !(1..=256).contains(&self.workers)
            || self.completed.len() != self.workers
            || self.partials.len() > MAX_PARTIAL_COLUMNS
            || self.partials.iter().any(|item| {
                item.equations.is_empty() || item.equations.len() > MAX_EQUATIONS_PER_COLUMN
            })
            || self.checksum != self.digest()?
        {
            return Err("invalid field-shift progress record".into());
        }
        Ok(())
    }
}
struct ProgressStore {
    path: PathBuf,
    key: String,
    workers: usize,
    writer: Mutex<()>,
}
impl ProgressStore {
    fn open(
        path: &Path,
        key: String,
        requested: usize,
        available: usize,
    ) -> Result<(Self, Vec<u64>, Vec<SavedPartial>)> {
        let previous = match fs::symlink_metadata(path) {
            Ok(meta) => {
                if !meta.is_file() || meta.file_type().is_symlink() || meta.len() > PROGRESS_BYTES {
                    return Err("nonregular or oversized field-shift progress record".into());
                }
                let record: ProgressRecord = crate::sieve::read(path)?;
                record.verify()?;
                Some(record)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let record = match previous {
            Some(record)
                if record.key == key
                    && (record.completed.iter().any(|&n| n != 0)
                        || !record.partials.is_empty()) =>
            {
                if record.workers > available {
                    return Err(
                        "field-shift resume requires at least the saved worker count".into(),
                    );
                }
                record
            }
            _ => {
                let record =
                    ProgressRecord::new(key.clone(), requested, vec![0; requested], Vec::new())?;
                runtime::atomic_json(path, &record)?;
                record
            }
        };
        let record = if record.schema == OLD_PROGRESS_SCHEMA {
            // Keep the verified old cursors. Earlier runs did not collect
            // partial equations, so the new table starts empty.
            let upgraded =
                ProgressRecord::new(record.key, record.workers, record.completed, Vec::new())?;
            runtime::atomic_json(path, &upgraded)?;
            upgraded
        } else {
            record
        };
        let completed = record.completed;
        let partials = record.partials;
        Ok((
            Self {
                path: path.into(),
                key,
                workers: record.workers,
                writer: Mutex::new(()),
            },
            completed,
            partials,
        ))
    }
    fn save(
        &self,
        cursors: &[AtomicU64],
        partials: &Mutex<BTreeMap<Column, Vec<PartialEquation>>>,
    ) -> Result<()> {
        let _guard = self
            .writer
            .lock()
            .map_err(|_| "field-shift checkpoint lock poisoned")?;
        let completed = cursors
            .iter()
            .map(|cursor| cursor.load(Ordering::Acquire))
            .collect();
        // Read cursors first. New partials captured after this point can be
        // duplicated on replay, but none can be skipped by the saved cursors.
        let partials = partials
            .lock()
            .map_err(|_| "quartic partial-lift lock poisoned")?
            .iter()
            .map(|(column, equations)| SavedPartial {
                column: column.clone(),
                equations: equations.clone(),
            })
            .collect();
        let record = ProgressRecord::new(self.key.clone(), self.workers, completed, partials)?;
        if serde_json::to_vec(&record)?.len() as u64 > PROGRESS_BYTES {
            return Err("field-shift progress exceeds the durable size limit".into());
        }
        runtime::atomic_json(&self.path, &record)
    }
}

fn progress_key(
    view: &ReadOnly<'_>,
    projected: &Fp2,
    shift: &BigUint,
    binding: &str,
    full_candidates: bool,
) -> Result<String> {
    let logs = digest(
        &view
            .logs
            .iter()
            .map(|(column, value)| (column, value.to_str_radix(16)))
            .collect::<Vec<_>>(),
    )?;
    let legacy_key = digest(&(
        binding,
        view.group.p.to_str_radix(16),
        view.group.n.to_str_radix(16),
        [
            view.alpha.re.to_str_radix(16),
            view.alpha.im.to_str_radix(16),
        ],
        [
            view.generator.re.to_str_radix(16),
            view.generator.im.to_str_radix(16),
        ],
        [projected.re.to_str_radix(16), projected.im.to_str_radix(16)],
        shift.to_str_radix(16),
        [
            view.kappa[0].to_str_radix(16),
            view.kappa[1].to_str_radix(16),
        ],
        logs,
    ))?;
    // The 16-vector roster retains its existing progress identity. A
    // 40-vector run must revisit saved families rather than silently skip
    // candidates that did not exist when an older checkpoint was written.
    if full_candidates {
        digest(&(legacy_key, "quartic-40-candidates"))
    } else {
        Ok(legacy_key)
    }
}
fn family_offset(worker: usize, completed: u64, workers: usize) -> BigUint {
    BigUint::from(worker) + BigUint::from(completed) * BigUint::from(workers)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search(
    runtime: &Runtime,
    setup: &Prepared,
    input: &Fp2,
    trials: u64,
    seed: u64,
    control: &linear::Control,
    purpose: cache::Purpose,
    h: &BigUint,
    h_inverse: &BigUint,
    inverse_im: &BigUint,
) -> Result<(BigUint, u64)> {
    control.check()?;
    let p = &runtime.group.p;
    let n = &runtime.group.n;
    let mut rng = SplitMix64::new(seed);
    let bytes: Vec<_> = (0..2).flat_map(|_| rng.next_u64().to_le_bytes()).collect();
    let shift = BigUint::from_bytes_le(&bytes) % n;
    let target = input.multiply(&runtime.generator.pow(&shift, p), p);
    let projected_input = input.pow(h, p);
    // Keep the first legacy attempt, including the one-trial behavior, before
    // allocating the remaining budget to independent degree-three candidates.
    if let Some(value) = setup.linear(runtime, &target, inverse_im, control)? {
        let result = (value + n - &shift) % n;
        if runtime.generator.pow(&(h * &result), p) != projected_input {
            return Err("linear lift failed exact field verification".into());
        }
        runtime.remember(input, &result, purpose, control)?;
        return Ok((result, 1));
    }
    if trials == 1 {
        return Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into());
    }
    let view = ReadOnly::from(runtime);
    let (result, count) = search_workers(
        &view,
        setup,
        &projected_input,
        &shift,
        trials,
        1,
        control,
        h,
        h_inverse,
        None,
    )?;
    runtime.remember(input, &result, purpose, control)?;
    Ok((result, count))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn search_workers(
    view: &ReadOnly<'_>,
    setup: &Prepared,
    projected_input: &Fp2,
    shift: &BigUint,
    trials: u64,
    consumed: u64,
    control: &linear::Control,
    h: &BigUint,
    h_inverse: &BigUint,
    progress: Option<(&Path, &str)>,
) -> Result<(BigUint, u64)> {
    if consumed >= trials {
        return Err("field-target trial budget exhausted before parallel search".into());
    }
    let p = &view.group.p;
    let n = &view.group.n;
    let full_candidates = expanded_candidates(p)?;
    // The signed SS-128 comparison favors a 16-norm batch. Other quartic
    // widths retain the released full-family product until measured. Batch
    // size changes neither candidate order nor durable family cursors.
    let cofactor_batch = match std::env::var("ECDLP_QUARTIC_COFACTOR_BATCH").as_deref() {
        Ok("8") => 8,
        Ok("16") => 16,
        Ok("40") => usize::MAX,
        Err(std::env::VarError::NotPresent) => {
            if p.bits() == 128 {
                16
            } else {
                usize::MAX
            }
        }
        _ => return Err("ECDLP_QUARTIC_COFACTOR_BATCH must be 8, 16 or 40".into()),
    };
    let powers = lattice::Powers::new(view.alpha, p);
    let step = view.generator.pow(h, p);
    let projected = projected_input.multiply(&step.pow(shift, p), p);
    let available = control.thread_limit();
    let requested = available.min((trials - consumed) as usize);
    let (checkpoint, initial, saved_partials) = match progress {
        Some((path, binding)) => {
            let (store, completed, partials) = ProgressStore::open(
                path,
                progress_key(view, projected_input, shift, binding, full_candidates)?,
                requested,
                available,
            )?;
            (Some(store), completed, partials)
        }
        None => (None, vec![0; requested], Vec::new()),
    };
    let workers = initial.len();
    let stride_shift = BigUint::from(workers);
    let stride = step.pow(&stride_shift, p);
    let counter = AtomicU64::new(consumed);
    let cursors: Vec<_> = initial.into_iter().map(AtomicU64::new).collect();
    let found = AtomicBool::new(false);
    let winner = Mutex::new(None::<BigUint>);
    // Opt-in, whole-solve diagnostics. The regular target search keeps only
    // the inexpensive false branch; no timings or shared counters are taken.
    let profile = std::env::var_os("ECDLP_PROFILE_QUARTIC").is_some();
    let phase_totals = Mutex::new([0u128; 5]);
    let cofactor_totals = Mutex::new([0u128; 7]);
    let mut restored = BTreeMap::<Column, Vec<PartialEquation>>::new();
    for item in saved_partials {
        if item.equations.iter().any(|equation| {
            &equation.base >= n || equation.coefficient.is_zero() || &equation.coefficient >= n
        }) || restored.insert(item.column, item.equations).is_some()
        {
            return Err("invalid saved one-missing-ideal equation".into());
        }
    }
    let partials = Mutex::new(restored);
    let outcome = control.run_workers(workers, |worker| {
        let attempt = || -> Result<()> {
            let mut phases = [0u128; 5];
            let mut cofactor_phases = [0u128; 7];
            let mut completed = cursors[worker].load(Ordering::Acquire);
            let offset = family_offset(worker, completed, workers);
            let mut family_shift = (shift + &offset) % n;
            let mut family_target = projected.multiply(&step.pow(&offset, p), p);
            'families: loop {
                control.check()?;
                if found.load(Ordering::Acquire) || counter.load(Ordering::Acquire) >= trials {
                    break;
                }
                let family_started = profile.then(Instant::now);
                let phase_started = profile.then(Instant::now);
                let basis = lattice::basis_precomputed(&powers, &family_target, p, control)?;
                if let Some(started) = phase_started {
                    phases[0] += started.elapsed().as_nanos();
                }
                let phase_started = profile.then(Instant::now);
                let candidates = candidates(basis, p, full_candidates);
                if let Some(started) = phase_started {
                    phases[1] += started.elapsed().as_nanos();
                }
                for group in candidates.chunks(cofactor_batch) {
                    if found.load(Ordering::Acquire) {
                        break 'families;
                    }
                    let phase_started = profile.then(Instant::now);
                    let cofactors = if profile {
                        setup.products[0].cofactors_with_profile(
                            group.iter().map(|(norm, _)| norm),
                            control,
                            Some(&mut cofactor_phases),
                        )?
                    } else {
                        setup.products[0].cofactors(group.iter().map(|(norm, _)| norm), control)?
                    };
                    if let Some(started) = phase_started {
                        phases[2] += started.elapsed().as_nanos();
                    }
                    for ((exact_norm, lift), cofactor) in group.iter().zip(cofactors) {
                        if found.load(Ordering::Acquire) {
                            break 'families;
                        }
                        loop {
                            let count = counter.load(Ordering::Relaxed);
                            if count >= trials {
                                break 'families;
                            }
                            if counter
                                .compare_exchange_weak(
                                    count,
                                    count + 1,
                                    Ordering::AcqRel,
                                    Ordering::Relaxed,
                                )
                                .is_ok()
                            {
                                break;
                            }
                        }
                        control.check()?;
                        if !cofactor.is_one()
                            && (checkpoint.is_none() || !cofactor_may_yield_leaf(&cofactor))
                        {
                            // With a checkpoint, one missing prime can contribute
                            // a partial equation. Reject every other unusable norm
                            // before its field image and congruence calculation.
                            continue;
                        }
                        let value = image(lift, view.alpha, p);
                        if value.re.is_zero() && value.im.is_zero() {
                            continue;
                        }
                        if value != family_target.multiply(&conjugate(&value, p), p) {
                            return Err(
                                "quartic lift failed its complete Frobenius congruence".into()
                            );
                        }
                        // Partial equations are useful only with a durable
                        // checkpoint. Keep the ordinary target-search hot path
                        // on the original fully-known-ideal test.
                        let candidate = if checkpoint.is_some() {
                            setup.leaf_candidate_screened(
                                view, lift, exact_norm, &cofactor, control,
                            )?
                        } else {
                            setup
                                .leaf_view(view, lift, exact_norm, control)?
                                .map(LiftLog::Complete)
                        };
                        let Some(candidate) = candidate else {
                            continue;
                        };
                        match candidate {
                            LiftLog::Complete(log) => {
                                let result = (log * 2u32 * h_inverse + n - &family_shift) % n;
                                if &view.generator.pow(&(h * &result), p) != projected_input {
                                    return Err(
                                        "Frobenius lift failed exact field verification".into()
                                    );
                                }
                                let mut slot = winner
                                    .lock()
                                    .map_err(|_| "quartic split winner lock poisoned")?;
                                if slot.is_none() {
                                    *slot = Some(result);
                                    found.store(true, Ordering::Release);
                                }
                                break 'families;
                            }
                            LiftLog::OneMissing {
                                known,
                                column,
                                coefficient,
                            } => {
                                let equation = partial_equation(
                                    &known,
                                    coefficient,
                                    &family_shift,
                                    h_inverse,
                                    n,
                                );
                                let candidate = {
                                    let mut partials = partials
                                        .lock()
                                        .map_err(|_| "quartic partial-lift lock poisoned")?;
                                    if !partials.contains_key(&column)
                                        && partials.len() >= MAX_PARTIAL_COLUMNS
                                    {
                                        None
                                    } else {
                                        let entries = partials.entry(column).or_default();
                                        let mut candidate = None;
                                        for previous in entries.iter() {
                                            candidate = pair_equations(previous, &equation, n)?;
                                            if candidate.is_some() {
                                                break;
                                            }
                                        }
                                        if candidate.is_none()
                                            && entries.len() < MAX_EQUATIONS_PER_COLUMN
                                            && entries
                                                .iter()
                                                .all(|e| e.coefficient != equation.coefficient)
                                        {
                                            entries.push(equation);
                                        }
                                        candidate
                                    }
                                };
                                if let Some(result) = candidate {
                                    if &view.generator.pow(&(h * &result), p) != projected_input {
                                        return Err(
                                        "paired Frobenius lifts failed exact field verification"
                                            .into(),
                                    );
                                    }
                                    let mut slot = winner
                                        .lock()
                                        .map_err(|_| "quartic split winner lock poisoned")?;
                                    if slot.is_none() {
                                        *slot = Some(result);
                                        found.store(true, Ordering::Release);
                                    }
                                    break 'families;
                                }
                            }
                        }
                    }
                }
                completed = completed
                    .checked_add(1)
                    .ok_or("field-shift cursor exhausted")?;
                cursors[worker].store(completed, Ordering::Release);
                if completed % SAVE_EVERY == 0 {
                    if let Some(store) = &checkpoint {
                        store.save(&cursors, &partials)?;
                    }
                }
                family_shift = (family_shift + &stride_shift) % n;
                family_target = family_target.multiply(&stride, p);
                if let Some(started) = family_started {
                    phases[3] += started.elapsed().as_nanos();
                    phases[4] += 1;
                }
            }
            if profile {
                let mut totals = phase_totals
                    .lock()
                    .map_err(|_| "quartic profile lock poisoned")?;
                for (total, local) in totals.iter_mut().zip(phases) {
                    *total += local;
                }
                let mut totals = cofactor_totals
                    .lock()
                    .map_err(|_| "quartic cofactor profile lock poisoned")?;
                for (total, local) in totals.iter_mut().zip(cofactor_phases) {
                    *total += local;
                }
            }
            Ok(())
        };
        attempt().map_err(|error| error.to_string())
    });
    if let Some(store) = &checkpoint {
        store.save(&cursors, &partials)?;
    }
    let count = counter.load(Ordering::Acquire);
    if profile {
        let totals = phase_totals
            .lock()
            .map_err(|_| "quartic profile lock poisoned")?;
        eprintln!(
            "Quartic phase profile: {}",
            serde_json::json!({"basis_ns":totals[0], "candidates_ns":totals[1],
                "cofactors_ns":totals[2], "families_ns":totals[3],
                "completed_families":totals[4]})
        );
        let totals = cofactor_totals
            .lock()
            .map_err(|_| "quartic cofactor profile lock poisoned")?;
        eprintln!(
            "Quartic cofactor profile: {}",
            serde_json::json!({"calls":totals[0], "candidate_norms":totals[1],
                "combined_bits":totals[2], "multiply_ns":totals[3],
                "product_mod_ns":totals[4], "gcd_ns":totals[5],
                "strip_ns":totals[6]})
        );
    }
    let result = winner
        .lock()
        .map_err(|_| "quartic split winner lock poisoned")?
        .take();
    if let Some(result) = result {
        // A worker may verify the answer just as the deadline fires. The
        // pool's final cancellation check must not discard that proof.
        if &view.generator.pow(&(h * &result), p) != projected_input {
            return Err("parallel Frobenius winner failed exact field verification".into());
        }
        return Ok((result, count));
    }
    outcome?;
    Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "ecdlp-shift-progress-{}-{nonce}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let path = fs::canonicalize(&self.0).unwrap();
            let root = fs::canonicalize(std::env::temp_dir()).unwrap();
            assert_eq!(path.parent(), Some(root.as_path()));
            assert!(path
                .file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("ecdlp-shift-progress-"));
            fs::remove_dir_all(path).unwrap();
        }
    }

    #[test]
    fn opposite_missing_ideal_coefficients_recover_a_unique_target_log() {
        let order = super::super::super::tests::runtime().group.n;
        let target = BigUint::from(12_345u32);
        let unknown = BigUint::from(19u32);
        let left = PartialEquation {
            base: (&target + &order - &unknown) % &order,
            coefficient: BigUint::one(),
        };
        let right = PartialEquation {
            base: (&target + &unknown) % &order,
            coefficient: &order - 1u32,
        };
        assert_eq!(pair_equations(&left, &right, &order).unwrap(), Some(target));
        assert_eq!(pair_equations(&left, &left, &order).unwrap(), None);
        let inconsistent = PartialEquation {
            base: (&left.base + 1u32) % &order,
            coefficient: BigUint::one(),
        };
        assert!(pair_equations(&left, &inconsistent, &order).is_err());
    }

    #[test]
    fn saved_partial_numbers_use_bounded_canonical_hexadecimal() {
        let equation = PartialEquation {
            base: 255u32.into(),
            coefficient: 1u32.into(),
        };
        let encoded = serde_json::to_value(&equation).unwrap();
        assert_eq!(encoded["base"], "ff");
        assert_eq!(encoded["coefficient"], "1");
        let too_long = "f".repeat(129);
        for invalid in ["00", "FF", "-1", "g", "", too_long.as_str()] {
            let mut changed = encoded.clone();
            changed["base"] = invalid.into();
            assert!(serde_json::from_value::<PartialEquation>(changed).is_err());
        }
    }

    #[test]
    fn two_real_quartic_lifts_pair_to_an_exact_field_logarithm() {
        let mut runtime = super::super::super::tests::runtime();
        let control = linear::Control::new(
            Instant::now() + Duration::from_secs(120),
            Arc::new(AtomicBool::new(false)),
        );
        let left = [-2, 1, 0, 0].map(BigInt::from);
        let right = [-2, 0, 0, 1].map(BigInt::from);
        assert_eq!(norm(&left), 17u32.into());
        assert_eq!(norm(&right), 17u32.into());
        let prepared = Prepared::new(&runtime, &control).unwrap();
        let full = [left.clone(), right.clone()]
            .map(|lift| prepared.leaf(&runtime, &lift, &control).unwrap().unwrap());
        let terms = factored_terms(&left, &[(17, 1)], &control)
            .unwrap()
            .unwrap();
        let column = terms[0].0.clone();
        let missing_value = runtime.logs.remove(&column).unwrap();
        let partial = Prepared::new(&runtime, &control).unwrap();
        let n = &runtime.group.n;
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / n;
        let h_inverse = (&h % n).modinv(n).unwrap();
        let target = BigUint::from(12_345u32);
        let projected_target = runtime.generator.pow(&(&h * &target), &runtime.group.p);
        let step = runtime.generator.pow(&h, &runtime.group.p);
        let mut equations = Vec::new();
        for (lift, complete) in [left, right].iter().zip(full.iter()) {
            let shift = (complete * 2u32 * &h_inverse + n - &target) % n;
            let value = image(lift, &runtime.alpha, &runtime.group.p);
            let shifted =
                projected_target.multiply(&step.pow(&shift, &runtime.group.p), &runtime.group.p);
            // The chosen shift is constructed from the certified projected
            // logarithm. It need only match the ratio after projection;
            // production lattice candidates additionally enforce equality
            // before projection.
            let projected_value = value.pow(&h, &runtime.group.p);
            assert_eq!(
                projected_value,
                shifted.pow(&h, &runtime.group.p).multiply(
                    &conjugate(&projected_value, &runtime.group.p),
                    &runtime.group.p
                )
            );
            let Some(LiftLog::OneMissing {
                known,
                column: actual_column,
                coefficient,
            }) = partial
                .leaf_candidate(&ReadOnly::from(&runtime), lift, &norm(lift), &control)
                .unwrap()
            else {
                panic!("a quartic lift should retain its missing ideal equation")
            };
            assert_eq!(actual_column, column);
            let reconstructed = if coefficient < 0 {
                (&known + n - &missing_value) % n
            } else {
                (&known + &missing_value) % n
            };
            assert_eq!(&reconstructed, complete);
            equations.push(partial_equation(&known, coefficient, &shift, &h_inverse, n));
        }
        assert_ne!(equations[0].coefficient, equations[1].coefficient);
        let recovered = pair_equations(&equations[0], &equations[1], n)
            .unwrap()
            .unwrap();
        assert_eq!(recovered, target);
        assert_eq!(
            runtime.generator.pow(&(&h * &recovered), &runtime.group.p),
            projected_target,
        );
    }

    #[test]
    fn candidate_roster_uses_distinct_durable_progress_identity() {
        let runtime = super::super::super::tests::runtime();
        let view = ReadOnly::from(&runtime);
        let projected = Fp2::one();
        let shift = BigUint::zero();
        let baseline = progress_key(&view, &projected, &shift, "record", false).unwrap();
        let expanded = progress_key(&view, &projected, &shift, "record", true).unwrap();
        assert_eq!(baseline.len(), 64);
        assert_eq!(expanded.len(), 64);
        assert_ne!(baseline, expanded);
    }

    #[test]
    fn completed_family_cursors_resume_without_gaps_and_reject_changed_identity() {
        let temp = Temp::new();
        let path = temp.0.join("progress.json");
        let key = "a".repeat(64);
        let (store, initial, initial_partials) =
            ProgressStore::open(&path, key.clone(), 4, 4).unwrap();
        assert_eq!(initial, vec![0; 4]);
        assert!(initial_partials.is_empty());
        let cursors: Vec<_> = [3, 1, 0, 4].into_iter().map(AtomicU64::new).collect();
        let column = Column::Ideal {
            side: 0,
            prime: 17,
            root: 2,
        };
        let partials = Mutex::new(BTreeMap::from([(
            column.clone(),
            vec![PartialEquation {
                base: 3u32.into(),
                coefficient: 5u32.into(),
            }],
        )]));
        store.save(&cursors, &partials).unwrap();
        let (_, resumed, restored_partials) =
            ProgressStore::open(&path, key.clone(), 4, 4).unwrap();
        assert_eq!(resumed, vec![3, 1, 0, 4]);
        assert_eq!(restored_partials.len(), 1);
        assert_eq!(restored_partials[0].column, column);
        assert_eq!(restored_partials[0].equations[0].base, 3u32.into());
        assert_eq!(restored_partials[0].equations[0].coefficient, 5u32.into());
        let later = PartialEquation {
            base: 1u32.into(),
            coefficient: 7u32.into(),
        };
        let order = super::super::super::tests::runtime().group.n;
        assert_eq!(
            pair_equations(&restored_partials[0].equations[0], &later, &order).unwrap(),
            Some(8u32.into())
        );
        let zero_cursors: Vec<_> = [0, 0, 0, 0].into_iter().map(AtomicU64::new).collect();
        store.save(&zero_cursors, &partials).unwrap();
        let (_, zero_resumed, zero_partials) =
            ProgressStore::open(&path, key.clone(), 4, 4).unwrap();
        assert_eq!(zero_resumed, vec![0; 4]);
        assert_eq!(zero_partials.len(), 1);
        store.save(&cursors, &partials).unwrap();
        let (wider_pool, unchanged, _) = ProgressStore::open(&path, key.clone(), 8, 8).unwrap();
        assert_eq!(wider_pool.workers, 4);
        assert_eq!(unchanged, resumed);
        assert!(ProgressStore::open(&path, key.clone(), 2, 2).is_err());
        let searched: std::collections::BTreeSet<_> = resumed
            .iter()
            .enumerate()
            .flat_map(|(worker, &count)| (0..count).map(move |k| family_offset(worker, k, 4)))
            .collect();
        let continued: std::collections::BTreeSet<_> = resumed
            .iter()
            .enumerate()
            .flat_map(|(worker, &count)| {
                (count..count + 3).map(move |k| family_offset(worker, k, 4))
            })
            .collect();
        assert!(searched.is_disjoint(&continued));
        assert_eq!(searched.len() + continued.len(), 20);
        assert_eq!(searched.union(&continued).next().unwrap(), &BigUint::zero());

        let mut record: ProgressRecord = crate::sieve::read(&path).unwrap();
        record.completed[0] += 1;
        runtime::atomic_json(&path, &record).unwrap();
        assert!(ProgressStore::open(&path, key.clone(), 4, 4).is_err());
        record.completed[0] -= 1;
        runtime::atomic_json(&path, &record).unwrap();
        let (_, reset, _) = ProgressStore::open(&path, "b".repeat(64), 2, 4).unwrap();
        assert_eq!(reset, vec![0; 2]);
    }

    #[test]
    fn old_shift_cursors_migrate_without_discarding_completed_families() {
        let temp = Temp::new();
        let path = temp.0.join("progress.json");
        let key = "c".repeat(64);
        let mut old = ProgressRecord {
            schema: OLD_PROGRESS_SCHEMA.into(),
            key: key.clone(),
            workers: 2,
            completed: vec![19, 23],
            partials: Vec::new(),
            checksum: String::new(),
        };
        old.checksum = old.digest().unwrap();
        let mut legacy = serde_json::to_value(&old).unwrap();
        legacy.as_object_mut().unwrap().remove("partials");
        runtime::atomic_json(&path, &legacy).unwrap();
        let (_, completed, partials) = ProgressStore::open(&path, key, 4, 4).unwrap();
        assert_eq!(completed, vec![19, 23]);
        assert!(partials.is_empty());
        let migrated: ProgressRecord = crate::sieve::read(&path).unwrap();
        assert_eq!(migrated.schema, PROGRESS_SCHEMA);
        migrated.verify().unwrap();
    }

    #[test]
    fn independent_shift_workers_accept_only_a_verified_field_answer_within_the_trial_cap() {
        let runtime = super::super::super::tests::runtime();
        let mut control = linear::Control::new(
            Instant::now() + Duration::from_secs(120),
            Arc::new(AtomicBool::new(false)),
        );
        control.set_threads(4).unwrap();
        let prepared = Prepared::new(&runtime, &control).unwrap();
        let h = (&runtime.group.p * &runtime.group.p - 1u32) / &runtime.group.n;
        let inverse = (&h % &runtime.group.n).modinv(&runtime.group.n).unwrap();
        let input = Fp2::one();
        let (log, count) = search_workers(
            &ReadOnly::from(&runtime),
            &prepared,
            &input,
            &BigUint::zero(),
            1_000_000,
            1,
            &control,
            &h,
            &inverse,
            None,
        )
        .unwrap();
        assert!((2..=1_000_000).contains(&count));
        assert_eq!(log, BigUint::zero());
        assert_eq!(runtime.generator.pow(&(&h * &log), &runtime.group.p), input);
        let certified_logs = runtime.logs.clone();
        let closed = Prepared::with_logs(&runtime, &certified_logs, &control).unwrap();
        let view = ReadOnly {
            logs: &certified_logs,
            ..ReadOnly::from(&runtime)
        };
        // The number of shifts before a smooth lift is not bounded by 100.
        // Give the resumed search the same full trial budget as the first
        // search while checking that its counter starts at the saved offset.
        let (resumed, count) = search_workers(
            &view,
            &closed,
            &input,
            &BigUint::zero(),
            2_000_000,
            1_000_000,
            &control,
            &h,
            &inverse,
            None,
        )
        .unwrap();
        assert_eq!(resumed, BigUint::zero());
        assert!((1_000_001..=2_000_000).contains(&count));
    }
}
