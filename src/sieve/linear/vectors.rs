//! Exact bounded vector passes on the command's private algebra pool.
use super::*;
use rayon::prelude::*;

const CHUNK: usize = 1024;
const PARALLEL_WORK: usize = 4096;
type Pass<T> = std::result::Result<T, ()>;

fn finish<T>(result: Pass<T>, control: &Control) -> Result<T> {
    let value = result.map_err(|()| {
        "native sieve computation stopped before a verified result; no certificate written"
    })?;
    control.check()?;
    Ok(value)
}

/// The callback receives a row offset and exclusive complete output rows.
/// No input copies, per-element locks or global Rayon pool are used.
pub(super) fn update<const L: usize>(
    out: &mut [Uint<L>],
    width: usize,
    work_per_row: usize,
    control: &Control,
    operation: impl Fn(usize, &mut [Uint<L>]) + Sync,
) -> Result<()> {
    if !(1..=16).contains(&width) || !out.len().is_multiple_of(width) {
        return Err("invalid vector row dimensions".into());
    }
    control.check()?;
    let rows_per_chunk = CHUNK / width;
    let chunk_len = rows_per_chunk * width;
    let apply = |(index, part): (usize, &mut [Uint<L>])| -> Pass<()> {
        if control.cancelled() {
            return Err(());
        }
        operation(index * rows_per_chunk, part);
        if control.cancelled() {
            Err(())
        } else {
            Ok(())
        }
    };
    let result = if let Some(pool) = control
        .pool
        .as_ref()
        .filter(|_| (out.len() / width).saturating_mul(work_per_row) >= PARALLEL_WORK)
    {
        pool.install(|| {
            out.par_chunks_mut(chunk_len)
                .enumerate()
                .try_for_each(apply)
        })
    } else {
        out.chunks_mut(chunk_len).enumerate().try_for_each(apply)
    };
    finish(result, control)
}

/// Fused updates keep corresponding entries of two vectors in the same task.
pub(super) fn update_pair<const L: usize>(
    a: &mut [Uint<L>],
    b: &mut [Uint<L>],
    work_per_entry: usize,
    control: &Control,
    operation: impl Fn(usize, &mut [Uint<L>], &mut [Uint<L>]) + Sync,
) -> Result<()> {
    if a.len() != b.len() {
        return Err("paired vector dimensions differ".into());
    }
    control.check()?;
    let apply = |(index, (left, right)): (usize, (&mut [Uint<L>], &mut [Uint<L>]))| -> Pass<()> {
        if control.cancelled() {
            return Err(());
        }
        operation(index * CHUNK, left, right);
        if control.cancelled() {
            Err(())
        } else {
            Ok(())
        }
    };
    let result = if let Some(pool) = control
        .pool
        .as_ref()
        .filter(|_| a.len().saturating_mul(work_per_entry) >= PARALLEL_WORK)
    {
        pool.install(|| {
            a.par_chunks_mut(CHUNK)
                .zip(b.par_chunks_mut(CHUNK))
                .enumerate()
                .try_for_each(apply)
        })
    } else {
        a.chunks_mut(CHUNK)
            .zip(b.chunks_mut(CHUNK))
            .enumerate()
            .try_for_each(apply)
    };
    finish(result, control)
}

pub(super) fn dot<const L: usize>(
    f: &Field<L>,
    a: &[Uint<L>],
    b: &[Uint<L>],
    control: &Control,
) -> Result<Uint<L>> {
    product(f, a, b, false, control)
}

pub(super) fn dot_reverse<const L: usize>(
    f: &Field<L>,
    a: &[Uint<L>],
    b: &[Uint<L>],
    control: &Control,
) -> Result<Uint<L>> {
    product(f, a, b, true, control)
}

fn product<const L: usize>(
    f: &Field<L>,
    a: &[Uint<L>],
    b: &[Uint<L>],
    reverse: bool,
    control: &Control,
) -> Result<Uint<L>> {
    if a.len() != b.len() {
        return Err("dot product dimensions differ".into());
    }
    control.check()?;
    let fold = |chunk: usize| -> Pass<Uint<L>> {
        if control.cancelled() {
            return Err(());
        }
        let mut sum = Uint::ZERO;
        let start = chunk * CHUNK;
        let end = ((chunk + 1) * CHUNK).min(a.len());
        for (offset, &x) in a[start..end].iter().enumerate() {
            let i = start + offset;
            let j = if reverse { b.len() - 1 - i } else { i };
            sum = f.add(sum, f.mul(x, b[j]));
        }
        if control.cancelled() {
            return Err(());
        }
        Ok(sum)
    };
    let count = a.len().div_ceil(CHUNK);
    let result = if let Some(pool) = control.pool.as_ref().filter(|_| a.len() >= PARALLEL_WORK) {
        pool.install(|| {
            (0..count)
                .into_par_iter()
                .map(fold)
                .try_reduce(|| Uint::ZERO, |a, b| Ok(f.add(a, b)))
        })
    } else {
        (0..count).try_fold(Uint::ZERO, |sum, chunk| -> Pass<_> {
            Ok(f.add(sum, fold(chunk)?))
        })
    };
    finish(result, control)
}

#[cfg(test)]
mod tests;
