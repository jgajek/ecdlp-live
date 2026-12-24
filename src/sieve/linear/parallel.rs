//! Output-owned sparse products on a private, bounded, reusable CPU pool.
//! Cache the transposed rows once: transpose products never scatter or lock.
use super::*;
use rayon::prelude::*;

pub(super) struct Transpose<const L: usize> {
    offsets: Vec<usize>,
    indices: Vec<usize>,
    values: Vec<Uint<L>>,
}
const ROWS_PER_TASK: usize = 32;
const MIN_PRODUCTS: usize = 4096;

impl<const L: usize> Matrix<L> {
    fn transposed(&self, control: &Control) -> Result<&Transpose<L>> {
        if let Some(matrix) = self.transpose.get() {
            return Ok(matrix);
        }
        control.check()?;
        let mut offsets = vec![0usize; self.columns + 1];
        for (entry, &column) in self.indices.iter().enumerate() {
            if entry % 4096 == 0 {
                control.check()?;
            }
            offsets[column + 1] += 1;
        }
        for column in 0..self.columns {
            if column % 4096 == 0 {
                control.check()?;
            }
            offsets[column + 1] += offsets[column];
        }
        let mut next = offsets[..self.columns].to_vec();
        let mut indices = vec![0; self.indices.len()];
        let mut values = vec![Uint::ZERO; self.values.len()];
        // Stable original-row order also preserves the serial accumulation order.
        for row in 0..self.rows() {
            if row % 256 == 0 {
                control.check()?;
            }
            for entry in self.offsets[row]..self.offsets[row + 1] {
                if entry % 4096 == 0 {
                    control.check()?;
                }
                let column = self.indices[entry];
                let slot = next[column];
                indices[slot] = row;
                values[slot] = self.values[entry];
                next[column] += 1;
            }
        }
        control.check()?;
        // An interrupted construction never publishes a partial cache.
        let _ = self.transpose.set(Transpose {
            offsets,
            indices,
            values,
        });
        Ok(self.transpose.get().expect("completed sparse transpose"))
    }

    pub(super) fn apply_parallel(
        &self,
        input: &[Uint<L>],
        out: &mut [Uint<L>],
        width: usize,
        transpose: bool,
        control: &Control,
    ) -> Result<bool> {
        // Callers validate dimensions and clear their reusable output buffers.
        debug_assert!((1..=16).contains(&width));
        debug_assert_eq!(
            input.len(),
            if transpose { self.rows() } else { self.columns } * width
        );
        debug_assert_eq!(
            out.len(),
            if transpose { self.columns } else { self.rows() } * width
        );
        let Some(pool) = &control.pool else {
            return Ok(false);
        };
        // Keep small passes on the calling thread. This is a work cutoff, not a
        // measured solve-time crossover or a claim of multicore speedup.
        if self.values.len().saturating_mul(width) < MIN_PRODUCTS {
            return Ok(false);
        }
        control.check()?;
        let (offsets, indices, values) = if transpose {
            let matrix = self.transposed(control)?;
            (&matrix.offsets, &matrix.indices, &matrix.values)
        } else {
            (&self.offsets, &self.indices, &self.values)
        };
        let negative_one = self.f.neg(self.f.one);
        let outcome = pool.install(|| {
            out.par_chunks_mut(ROWS_PER_TASK * width)
                .enumerate()
                .try_for_each(|(chunk, target)| -> std::result::Result<(), ()> {
                    #[cfg(test)]
                    if let Some(gate) = control.parallel_start_gate.as_ref().filter(|_| chunk == 0)
                    {
                        gate.wait();
                        gate.wait();
                    }
                    if control.cancelled() {
                        return Err(());
                    }
                    for (local, target) in target.chunks_mut(width).enumerate() {
                        let row = chunk * ROWS_PER_TASK + local;
                        for entry in offsets[row]..offsets[row + 1] {
                            if entry % 4096 == 0 && control.cancelled() {
                                return Err(());
                            }
                            let from = indices[entry] * width;
                            let source = &input[from..from + width];
                            let value = values[entry];
                            if value == self.f.one {
                                for (out, &input) in target.iter_mut().zip(source) {
                                    *out = self.f.add(*out, input);
                                }
                            } else if value == negative_one {
                                for (out, &input) in target.iter_mut().zip(source) {
                                    *out = self.f.sub(*out, input);
                                }
                            } else {
                                for (out, &input) in target.iter_mut().zip(source) {
                                    *out = self.f.add(*out, self.f.mul(value, input));
                                }
                            }
                        }
                    }
                    Ok(())
                })
        });
        if outcome.is_err() {
            return Err(
                "native sieve computation stopped before a verified result; no certificate written"
                    .into(),
            );
        }
        control.check()?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests;
