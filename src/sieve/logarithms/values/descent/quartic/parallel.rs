//! Disjoint Frobenius shift families, replayed with immutable certified data.
use super::*;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};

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
) -> Result<(BigUint, u64)> {
    if consumed >= trials {
        return Err("field-target trial budget exhausted before parallel search".into());
    }
    let p = &view.group.p;
    let n = &view.group.n;
    let step = view.generator.pow(h, p);
    let projected = projected_input.multiply(&step.pow(shift, p), p);
    let workers = control.thread_limit().min((trials - consumed) as usize);
    let stride_shift = BigUint::from(workers);
    let stride = step.pow(&stride_shift, p);
    let counter = AtomicU64::new(consumed);
    let found = AtomicBool::new(false);
    let winner = Mutex::new(None::<BigUint>);
    control.run_workers(workers, |worker| {
        let attempt = || -> Result<()> {
            let offset = BigUint::from(worker);
            let mut family_shift = (shift + &offset) % n;
            let mut family_target = projected.multiply(&step.pow(&offset, p), p);
            'families: loop {
                control.check()?;
                if found.load(Ordering::Acquire) || counter.load(Ordering::Acquire) >= trials {
                    break;
                }
                let basis = lattice::basis(view.alpha, &family_target, p, control)?;
                for (exact_norm, lift) in candidates(basis, p) {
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
                    let value = image(&lift, view.alpha, p);
                    if value.re.is_zero() && value.im.is_zero() {
                        continue;
                    }
                    if value != family_target.multiply(&conjugate(&value, p), p) {
                        return Err("quartic lift failed its complete Frobenius congruence".into());
                    }
                    if let Some(log) = setup.leaf_view(view, &lift, &exact_norm, control)? {
                        let result = (log * 2u32 * h_inverse + n - &family_shift) % n;
                        if &view.generator.pow(&(h * &result), p) != projected_input {
                            return Err("Frobenius lift failed exact field verification".into());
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
                family_shift = (family_shift + &stride_shift) % n;
                family_target = family_target.multiply(&stride, p);
            }
            Ok(())
        };
        attempt().map_err(|error| error.to_string())
    })?;
    let count = counter.load(Ordering::Acquire);
    let result = winner
        .lock()
        .map_err(|_| "quartic split winner lock poisoned")?
        .take();
    if let Some(result) = result {
        return Ok((result, count));
    }
    Err("field-target trials exhausted without a verified result; wider splitting or descent is required".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };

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
        let (resumed, count) = search_workers(
            &view,
            &closed,
            &input,
            &BigUint::zero(),
            1_000_000,
            999_900,
            &control,
            &h,
            &inverse,
        )
        .unwrap();
        assert_eq!(resumed, BigUint::zero());
        assert!((999_901..=1_000_000).contains(&count));
    }
}
