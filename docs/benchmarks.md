# Current actual-curve benchmarks

The [SS-128 cofactor-batch comparison](benchmarks/ss128-cofactor-batch-2026-12-26/README.md)
completed fourteen original signed CPU solves on the i9-14900K workstation
while the RTX 4090 built the separate ECDLP-96 public table. Keeping 40 exact
lift candidates per family but sending norms to the exact cofactor GCD in
groups of 16 won all five matched proof compute times against full-family
batches and raised aggregate target-trial rate from 339,552 to 403,687
trials/s (+18.9%). Three eight-norm controls were slower. A separate
no-override proof confirmed the new 128-bit default. All proofs pass native
and independent audits; certified-log setup and preload are excluded from
the proof timer.

A [four-proof follow-up](benchmarks/ss128-individual-remainder-2026-12-26/README.md)
tested reducing the fixed prime product separately modulo each SS-128 norm.
On two matched signed targets, that exact path delivered **50.8%** and
**61.4%** fewer target trials per second than the 16-norm batch. The released
batch default remains the faster measured CPU method on this workstation.

A [nearby SS-128 batch-size comparison](benchmarks/ss128-batch-near-2026-12-26/README.md)
adds six complete signed solves on two original targets. Twelve norms per
cofactor batch lost 1.99% aggregate target-trial rate to the released 16;
twenty improved it by only 0.06% and lost the shorter target's proof time.
All six proofs pass native and independent audits. This is too small and
inconsistent a gain to change the 16-norm default.

The [nine-proof Char3-163 thread sweep](benchmarks/char3-163-thread-sweep-2026-12-26/README.md)
used one original December 26 signed target on the i9-14900K workstation.
Median complete CPU compute fell from 16.230 seconds with 16 threads to
13.431 seconds with 32 threads. A separate signed rehearsal of the sprint
runner verified Char3-163 first at 15.158 seconds with 32 threads and
Char3-97 second at 3.644 seconds with 16 threads. The live task is now
armed for this order; fresh-target site arrival remains unmeasured. A separate
[nine-proof redundant-solver comparison](benchmarks/char3-163-race-2026-12-26/README.md)
measured the first complete proof at a 14.520-second median from one 32-thread
solver versus 23.777 seconds from two concurrent 16-thread solvers. Those
processes use identical search seeds, so this is a duplicate-process test.
The duplicate race lost all three rotated same-target trials, so the live task
retains the single 32-thread solver.

A [twelve-proof Layer 1 counter comparison](benchmarks/char3-l1-counter-2026-12-26/README.md)
tested replacing every trial's contended atomic counter update with a
worker-local count and one final update. On the same signed Char3-163 target,
the patched solver's median compute was 14.670 versus 13.981 seconds against
the published binary, and 15.967 versus 15.824 seconds against an unmodified
same-source, same-toolchain control. All proofs verify; the candidate showed no
end-to-end gain and was not adopted.

A [three-proof signed descent profile](benchmarks/char3-phase-profile-2026-12-26/README.md)
then enabled the QPA backend's existing verbose timings without changing its
arithmetic. On the same original Char3-163 target, median full compute was
15.424 seconds: Layer 1 took 1.53, Layer 2 took 4.48, and Layer 3 took 9.15
seconds. The backend counted a median 473,135 degree-two calls and more than
212,000 successful `q27` routes per solve. All three proofs and raw logs are
hash-audited. Layer 3 is the measured next optimization target; these
same-target diagnostics do not predict future solve times.

Two December 26 [CPU-affinity](benchmarks/char3-affinity-2026-12-26/README.md)
and [thread-allocation](benchmarks/char3-thread-split-2026-12-26/README.md)
comparisons add twenty complete, same-target signed Char3 proofs on the
i9-14900K / RTX 4090 workstation while P96 precomputation ran. Pinning only
Char3-97 to logical CPUs 0–15 shortened its median compute from 5.601 to
4.405 seconds but lengthened Char3-163 from 16.691 to 17.797 seconds.
Changing the unpinned parallel allocation from 16+16 to 8+24 threads
lengthened both medians, from 5.665 to 13.716 seconds for Char3-97 and from
16.386 to 16.583 seconds for Char3-163. Both comparisons reuse one official
signed day and report no site
arrival measurements; neither predicts the next target's solve time.

A [twelve-proof closed-form quadratic-remainder comparison](benchmarks/char3-h6-remainder-2026-12-26/README.md)
tested an exact replacement for the general polynomial division inside
Char3-163's `q27` degree-two fallback. The formula matched 20,025 independent
reference divisions, and every signed proof verified against the accepted
original target. Median complete compute improved 15.744→15.536 seconds on
December 26 but worsened 19.289→20.026 seconds on December 25. The result is
mixed, so the candidate was archived without changing the released solver.

A [fixed-width Montgomery Frobenius projection](benchmarks/ss128-fixed-projection-2026-12-25/README.md)
replaces arbitrary-precision field products in SS-128's quartic lattice setup.
Seven same-binary, switch-only pairs completed 14 signed solves on six original
targets, including a reversed-order replay. Every pair favored the candidate
in post-preload target trials per second; the aggregate changed from 357,135
to 360,181 trials/s (+0.85%). Five of seven proof compute times fell. Native
and independent audits pass all proofs. The path is the 128-bit quartic
default, with `ECDLP_QUARTIC_FIXED_PROJECTION=0` as an opt-out; wider fields
retain arbitrary-precision arithmetic.

An exact [balanced norm product](benchmarks/ss128-balanced-product-2026-12-25/README.md)
improved SS-128 CPU target-trial throughput in four matched signed-target
pairs against the published release on the i9-14900K workstation: +1.37% to
+4.49%, or +2.48% across those eight complete proofs. Two additional
same-binary, switch-only pairs gained +1.33% and +1.39%, or +1.36% across
their four proofs; each cohort reversed run order. The candidate won five of
six proof compute times. Certified-log replay was separate and no historical
proof was resubmitted. The path is now the default for quartic cofactor
screening, with a process-level opt-out.

An opt-in [128-thread cooperative CUDA inversion](benchmarks/cuda-block-inv-2026-12-24/README.md)
completed six signed ECDLP-64 proofs on the RTX 4090 across two fixed walk
nonces. Three same-walk pairs used exactly the same group operations and
reduced CUDA compute time by 13.4–14.7% relative to the published v0.7.94
binary. A separate [matched signed ECDLP-80 pair](benchmarks/cuda-block-inv-2026-12-24/README.md)
used exactly the same 2,350,873,313,280 operations and reduced reported CUDA
compute from 364.124 to 284.035 seconds (22.0%). The released verifier and
independent ECDSA audit passed all eight proofs. The ordinary kernel remains
the default; complete ECDLP-96 and BN-96 comparisons have not measured this
variant at 48-bit effective security.

The [December 24 live-round snapshot](benchmarks/daily-2026-12-24/README.md)
contains eight initially accepted, independently audited workstation solves.
Two later [native characteristic-three QPA solves](validation-char3-qpa-2026-12-24/README.md)
were also accepted as daily first blood: char3-97 took 3.422 s and char3-163
took 14.499 s of CPU compute after separately measured reusable public setup.
ECDLP-80 needed 541.883 seconds of native CUDA compute on its target, and
preloaded SS-128 needed 8.513 seconds of native CPU compute. These are
individual stochastic targets, not matched algorithm comparisons. ECDLP-96
stopped at its 16-hour budget without a proof. The accepted sprint and QPA
proofs and public compute fields are checked separately from duplicate runs.
The [Char3-163 prearm sweep](benchmarks/char3-qpa-prearm-2026-12-24/README.md)
completed five additional verified solves of one archived signed target using
12–32 CPU threads. Sixteen and 24 threads were within 3 ms of each other at
13.207 and 13.210 s of client compute; live network timing remains unmeasured.
The [Char3-97 thread sweep](benchmarks/char3-97-thread-2026-12-25/README.md)
completed five more signed solves of one December 25 target at 8–24 CPU threads.
Sixteen threads was fastest in this sample at 2.730 s of reported compute;
these historical runs were not resubmitted.

The [December 25 characteristic-three signed results](benchmarks/daily-2026-12-25/README.md)
add two site-accepted daily first-blood proofs with archived receipts and
offline bundles. Char3-97 completed in 2.805 s of local CPU compute but its
site clock was 28.542 s because Char3-163 ran first. Char3-163 completed in
24.156 s locally and arrived at 24.819 s. The next prearmed sprint places
Char3-97 first; no live result for that new order is claimed yet.

The published v0.7.92 Windows CUDA executable passed RTX 4090 hardware checks
for all nine GPU curves and completed a separate [signed ECDLP-64 release
check](benchmarks/v92-ecdlp64-2026-12-24/README.md) on the original December 24
target. Its proof reports 2.772 seconds of CUDA compute and passes native and
independent signature verification. ECDLP-96 shared the GPU during this one
randomized walk, so it does not change the matched algorithm rankings below.

A [same-target SS-128 CPU diagnostic](benchmarks/ss128-thread-profile-2026-12-24/README.md)
replayed the December 24 signed target with 16 and 32 workers using isolated
certified caches. The complete post-preload proofs took 8.475 s after 2.298
million trials and 4.172 s after 1.159 million trials. Trials per proof second
were similar, so the single pair does not support a daily thread-count change.
Opt-in traces identify lattice-basis construction and cofactor products as the
largest measured CPU costs; both proofs pass native and independent audits.

A [five-target signed SS-128 candidate comparison](benchmarks/ss128-full-candidates-2026-12-24/README.md)
tested 16 versus 40 exact lattice lifts per basis on the same workstation,
executable, certified precomputation and signed targets. The 40-candidate arm
won four of five solve times; aggregate candidate throughput rose 25.5%.
All ten proofs pass native and independent audits. SS-128's 128-bit quartic
field now uses 40 candidates by default; other widths keep 16 until measured.
The historical solve-time distribution is stochastic, and preload is excluded.

A [ten-target follow-up](benchmarks/ss128-80-candidates-2026-12-24/README.md)
tested 40 against 80 exact lifts with twenty further complete signed proofs on
the same workstation and executable. The 80-vector arm processed 6.0% more
target trials per second in aggregate, but it won only the December 20 solve;
40 vectors won the other nine. Native and independent audits passed. The
additional cofactor work and mixed stochastic results do not justify changing
the 40-vector default; the experimental source patch and full evidence are
archived for reproduction.

A [second ECDLP-80 signed-target comparison](benchmarks/ecdlp80-precomp-second-target-2026-12-24/README.md)
found a 195.739-second prepared-table solve against the 541.883-second daily
rho solve on December 24. On December 23 the order reversed: rho took 40.369
seconds and the prepared table took 108.092 seconds. Both pairs use complete
signed proofs; public table construction and per-run reload are reported
separately. Two targets do not justify switching the daily method.

**Reference machine:** Windows 11 x64, Intel Core i9-14900K (32 logical CPUs), one NVIDIA RTX 4090 (24 GiB). The original five-curve CPU and baseline CUDA rho comparisons use the exact published [v0.7.9 executable](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.9); SS-68 single-target CPU uses published v0.7.18; the newer matched ECDLP-64 and repeated SS-68 CPU comparisons use [v0.7.20](https://github.com/jgajek/ecdlp-live/releases/tag/v0.7.20). L2 CUDA rho, BSGS, earlier fixed-generator preprocessing, SS-68 CUDA rho and CPU word-negation, word-seeded and word-seeded-negation use explicitly identified development binaries. The 48-bit ECDLP-96 result uses tagged v0.7.13; the latest ECDLP-64 table-size comparison uses tagged v0.7.64. Every timed case is a complete signed beacon-derived solve, checked by the native verifier and an independent curve/subgroup/signature audit. SS-68 examples before the site’s December 13 launch are retrospective, as noted below. Fresh-process timers include startup, beacon verification, target derivation, setup, search, signing and proof output. Prepared and checkpointed times are identified separately. The December 12 ECDLP-80 word-seeded proof was submitted as [site proof #3215](https://ecdlp.live/proof/3215), and the December 13 SS-68 proof as [#3251](https://ecdlp.live/proof/3251); other historical benchmark proofs were saved locally.

For matched CUDA rho comparisons, the development `solve --cuda-walk-nonce N` option fixes the initial walk coordinates for a **fresh offline signed target**. Use the same `--curve`, `--date`, `--beacon`, GPU geometry, orbit, distinguished-point spacing and nonce for both binaries, with separate `--out` paths. The option requires `--backend cuda` and forbids checkpoints, because a checkpoint stores distinguished points but not the live GPU walks; normal resumed solves deliberately choose a new nonce. [Two complete signed ECDLP-36 validations](validation/cuda-fixed-nonce-2026-12-17/README.md) used identical walks and passed native and independent audits. Compare only complete proofs, and report device work and wall time separately. The fixed nonce is an experiment control, not a claim that a particular collision length is representative.

The [dedicated CUDA-stream comparison](benchmarks/cuda-bsgs-streams-2026-12-20/README.md) completed 144 independently audited signed proofs across four small curves on the original December 20 target. The final seven rotating-order trials put the slowest four-curve post-beacon proof at a 51.436 ms median for v0.7.67, 51.195 ms for dedicated streams, and 50.934 ms with SS-36 stream priority. Per-curve timings were mixed and the earlier seven trials disagreed; the result does not justify replacing the released shared-stream path. The archived manifest and compressed proofs give exact binary and result hashes. Full six-curve midnight co-residency remains unmeasured for these candidates.

The [December 23 workstation run](benchmarks/daily-2026-12-23/README.md) submitted eight original signed proofs by 00:02 UTC. The captured public overview credits `jgajek` with first blood on six curves: ECDLP-52/64, SS-36/52/68 and SS-128; the archived SS-52 receipt does not itself mark first blood. The six-curve CUDA sprint used released v0.7.77, the ECDLP-80 CUDA walk used v0.7.65, and the preloaded SS-128 CPU route used v0.7.81. Native solve times ranged from 13 ms on SS-36 to 40.369 s on ECDLP-80; SS-128 completed in 1.676 s after its reusable field-log precomputation. Site clocks include delivery and submission. The saved proofs, receipts and public bundles pass the generic native and independent audit. ECDLP-96 later stopped at its 16-hour limit without a collision after 389,603,260,366,848 operations; its checkpoint was preserved, and no solve time is reported.

A [four-target SS-128 signed comparison](benchmarks/ss128-qthird-extension-2026-12-23/README.md) used 10,611 additional certified ideal logs recovered from existing special-q relations. On the same workstation, executable and archived signed targets, the extended route took 9.216 versus 10.963 s (December 20), 1.575 versus 8.820 s (December 21), 18.713 versus 18.753 s (December 22), and 1.669 versus 1.603 s (December 23), after certificate replay. All eight full proofs passed native and independent audits. This is a retrospective CPU comparison; construction and preload are excluded and no new site-clock record is implied.

A [follow-up four-target SS-128 signed comparison](benchmarks/ss128-qfourth-extension-2026-12-23/README.md) used 2,048 further special-q jobs to raise certified ideal-log coverage from 10,611 to 14,346. The same released v0.7.88 binary solved each archived signed target with both extensions: q3→q4 post-preload times were 9.273→9.345 s, 1.649→1.623 s, 18.917→19.019 s, and 1.657→1.657 s. All eight proofs passed native and independent audits. The mixed timings show no clear speed advantage in this sample. An independently audited 16.3 MB certificate preserving all new logs is staged for a live preloader trial; construction and replay are outside these proof timers.

An [additional four-target SS-128 signed screen](benchmarks/ss128-qfifth-screen-2026-12-23/README.md) extended certified coverage to 16,846 ideal logs using a fifth 2,048-job special-q batch. On the same released v0.7.88 executable and paired original signed targets, q4→q5 post-preload times were 9.297→9.454 s, 1.653→1.660 s, 18.920→19.110 s, and 1.685→1.703 s. All eight proofs passed native and independent audits, and both q5 certificate forms passed native and independent replay. The four-target screen shows no speed gain; the next live preloader remains on the smaller q4 compact certificate. Construction and replay are excluded from the proof timers.

The [SS-128 P-core affinity comparison](benchmarks/ss128-pcore-affinity-2026-12-20/README.md) completed four original signed preloaded solves over two dates, reversing run order between dates. On the workstation's i9-14900K, 16 workers pinned to logical CPUs 0–15 delivered 14.050% and 14.975% more post-beacon target trials per second than eight workers pinned to one logical CPU per P-core. All proofs passed independent and native checks; the certified log campaign is reused, and replay happens before the proof timer. This supports retaining the current 16-worker daily setting for these two tested placements, without claiming a universal optimum.

The [symmetric Gram construction comparison](benchmarks/ss128-symmetric-gram-2026-12-21/README.md) completed four original signed SS-128 solves over two dates, reversing candidate order on the second. Computing ten unique Gram dots instead of sixteen changed effective target-trial throughput by +0.131% and −0.607%, with similarly mixed basis cost per trial. All four proofs passed independent and native audits. The candidate remains archived rather than replacing the released construction.

The [fixed-width quartic-inverse comparison](benchmarks/ss128-u128-inverse-2026-12-21/README.md) completed four original signed SS-128 solves over the same two dates, also reversing order. The native 128-bit binary inverse improved effective trial rate by 0.973% and 1.961%, and reduced aggregate lattice-basis cost per trial by 1.833% and 2.814%. The same exact executable, certified logs and fresh generator-only forest were used for each pair. All proofs passed independent and native audits. The 128-bit path is now the default for quartic lifts; wider moduli keep arbitrary-precision inversion.

The [bounded-integer quartic norm comparison](benchmarks/ss128-fixed-norm-2026-12-21/README.md) completed four original signed SS-128 solves, reversing the order on the second date. Checked `i128` intermediates with an arbitrary-precision fallback raised post-preload trial rate by 1.861% and 0.260% versus v0.7.70; aggregate candidate-generation cost per trial fell 25.422% and 22.591%. All proofs passed native and independent checks. The gain is modest and confined to two retrospective targets; no historical proof was resubmitted.

The [exact Gram quotient-and-remainder comparison](benchmarks/ss128-divrem-2026-12-21/README.md) completed four more original signed SS-128 solves against released v0.7.71, reversing order on December 21. A single `BigInt::div_rem` replaces quotient computation followed by a full-width multiply for the exactness check. Post-preload target-trial rate rose 5.160% and 5.634%; aggregate lattice-basis CPU cost per trial fell 5.921% and 6.633%. All proofs passed native and independent audits on the same signed targets; no historical proof was resubmitted.

The [exact lattice-rounding quotient-and-remainder comparison](benchmarks/ss128-round-divrem-2026-12-21/README.md) completed four original signed SS-128 solves against released v0.7.72 on the same two dates, reversing order on December 21. Obtaining both integers in one `BigInt::div_rem` operation raised post-preload target-trial rate by 2.366% and 1.470%; aggregate lattice-basis CPU cost per trial fell 2.099% and 0.951%. All four proofs passed native and independent checks. These retrospective targets were not resubmitted.

The [sparse initial Gram comparison](benchmarks/ss128-sparse-initial-gram-2026-12-21/README.md) completed four more original signed SS-128 solves against released v0.7.73, reversing run order on December 21. Constructing the initial rank-four integer Gram matrix directly from its pivot coefficients raised post-preload target-trial rate by 1.066% and 0.903%; basis CPU cost per trial fell 0.886% and 1.262%. All proofs passed native and independent audits, with exact all-pivot and all-width lattice tests. The small gain is adopted without claiming a future solve-time distribution.

The [bounded quotient comparison](benchmarks/ss128-bounded-quotient-2026-12-21/README.md) completed four original signed SS-128 solves against released v0.7.75, reversing run order on December 21. Estimating a small Gram-Schmidt quotient from high bits and checking its full-integer product raised post-preload target-trial rate by 2.220% and 1.664%; basis cost per trial fell 2.203% and 1.505%. Out-of-range estimates still use the exact division path. The two-target gain is adopted after native and independent proof checks, without claiming a future solve-time distribution.

The [borrowed LLL row comparison](benchmarks/ss128-row-borrow-2026-12-21/README.md) completed four original signed SS-128 solves against released v0.7.76, reversing run order on December 21. Borrowing disjoint source and destination rows removes four `BigInt` clones per size reduction. Post-preload target-trial rate rose 1.024% and 2.362%; aggregate lattice-basis cost per trial fell 0.341% and 2.275%. All four proofs passed native and independent checks. This modest two-target gain is adopted without claiming a solve-time distribution.

The [LLL stop-check comparison](benchmarks/ss128-lll-check-throttle-2026-12-22/README.md) completed six original signed SS-128 solves against published v0.7.77 on three matched targets. Checking the deadline and cancellation flag once per bounded rank-four LLL iteration raised post-preload target-trial rate by 2.25%, 0.22% and 1.85%; basis cost per trial also fell in each pair. All proofs passed native and independent audits. The small consistent gain is adopted; field-log construction and preload replay are excluded.

The [full Gram determinant reuse comparison](benchmarks/ss128-preserve-gram-det-2026-12-22/README.md) completed six original signed SS-128 solves across three matched targets, including a pair against the exact published v0.7.78 Windows CPU binary. Adjacent LLL row swaps preserve the full Gram determinant, so rebuilding only its first three fraction-free pivots raised post-preload target-trial rate by 14.849%, 16.709% and 16.945%. Measured lattice-basis time per trial fell 19.284%, 21.302% and 21.511%. All six proofs passed native and independent audits, with exact all-width lattice tests. Field-log construction and preload replay are excluded; collision lengths varied.

The [exact adjacent-swap comparison](benchmarks/ss128-swap-recurrence-2026-12-22/README.md) completed six more original signed SS-128 solves against the published v0.7.79 Windows CPU executable on three matched targets. Exact integer interchange formulas replace three fraction-free pivot rebuilds after a row swap and certify every division. Post-preload target-trial rate rose 4.318%, 1.702% and 4.970%; basis time per trial fell on two targets and rose 0.441% on one. All proofs passed native and independent audits, and a direct all-width recurrence test matched full reconstruction at every adjacent swap position. Field-log construction and preload replay are excluded; random collision lengths varied.

The [reusable Frobenius-power comparison](benchmarks/ss128-precomputed-powers-2026-12-22/README.md) completed six original signed SS-128 solves against published v0.7.80 on three matched targets. Precomputing fixed generator powers and conjugates once per parallel search changed post-preload target-trial rate by +0.045%, +1.718% and +0.725%. Basis time per trial moved in both directions. All proofs passed the native verifier and independent ECDSA audit. The change removes redundant arithmetic, but these small rate differences do not establish a reliable future solve-time gain. Certified log construction and preload replay are excluded.

Two [real-coordinate](benchmarks/ss128-real-projection-2026-12-22/README.md) and [reduced real-coordinate](benchmarks/ss128-reduced-projection-2026-12-22/README.md) Frobenius-projection candidates each completed six signed SS-128 solves against exact published v0.7.81 controls on the same three targets. The first candidate changed post-preload trial rate by −0.741%, −0.864% and −0.981%. Removing avoidable modular reductions in the second candidate changed it by −1.305%, −0.050% and +1.132%. All twelve candidate and control proofs passed native and independent ECDSA audits. The revised arithmetic is exact, but neither series demonstrates a repeatable speed gain, so v0.7.81 remains the default. Certified log construction and preload replay are excluded.

A [four-target bit-length rounding trial](benchmarks/ss128-bit-rounding-2026-12-22/README.md) completed eight more original signed SS-128 solves against published v0.7.77. The three longer matched targets changed post-preload throughput by +1.47%, −0.30% and +0.02%; a fourth target finished in under half a second. All proofs passed native and independent audits. The mixed result leaves the released exact rounding path unchanged.

An [exact unit-quotient lattice trial](benchmarks/ss128-unit-reduction-2026-12-22/README.md) completed eight original signed SS-128 solves on four matched targets. Replacing full `BigInt` multiplies by additions or subtractions for LLL quotients of `+1` or `-1` changed post-preload throughput on the three longer targets by +2.11%, −0.08% and +0.51%; basis cost per trial was also mixed. A fourth target took under half a second. Every proof passed native and independent audits. The released reducer remains the default because the measured gain is not consistent.

The [exact Gram-suffix comparison](benchmarks/ss128-gram-suffix-2026-12-21/README.md) completed four original signed SS-128 solves with reversed order on the second date. Reusing the unchanged Gram-Schmidt prefix after adjacent LLL row swaps raised post-preload trial rate by 4.024% and 2.953%; aggregate basis cost per trial fell 7.083% and 5.451%. All four proofs passed native and independent audits, and exact replay tests covered all supported supersingular widths. The suffix update is adopted; no historical proof was resubmitted.

The [squared missing-prime quartic comparison](benchmarks/ss128-prime-power-2026-12-21/README.md) completed eight more original signed SS-128 solves over two dates with reversed candidate order. The exact `q²` ideal equation passed focused tests and independent proof checks, but the initial screen reduced trial throughput by 0.328% and 0.477%. A cheaper screen still reduced it by 0.388% and 0.859%. The candidate is archived rather than added to the released search path; no practical increase in solve success was demonstrated.

The [SS-128 family-batching comparison](benchmarks/ss128-family-batch-2026-12-20/README.md) completed two more original signed same-target solves. Combining four families reduced target-trial throughput by 8.32% and raised aggregate cofactor CPU time by 40.05% compared with one family. Keep the released one-family setting; the archived proofs and phase counters document the rejected candidate.

The [ECDLP-80 CUDA field-specialization comparison](benchmarks/cuda-p80-special-2026-12-20/README.md) completed three signed solves of one original target with a verified reused public table. The special kernel's 92.744-second online solve was only 0.08–0.30% faster than two generic repeats, too little evidence to change the default. The exact executable, proofs and separate cache-load times are archived.

The follow-up [all-core affinity comparison](benchmarks/ss128-allcore-affinity-2026-12-20/README.md) completed six more original signed solves on the same two dates, with 16 P-core logical workers, 24 workers spanning one thread per P-core plus all E-cores, and 32 workers across every logical CPU. The 16-worker profile delivered the highest target-trial rate on both dates. The 24-worker profile was 7.293% and 6.323% slower, while the 32-worker profile was 6.313% and 4.747% slower. Although the broader placements found shorter collisions and thus finished these particular targets sooner, their measured throughput was lower. The daily profile remains 16 workers; all six proofs and process records passed independent and native checks.

The [ECDLP-64 compact-table comparison](benchmarks/cuda64-compact-2026-12-20/README.md) completed seven same-target signed pairs on the RTX 4090 while BN-96 shared the GPU. Storing each verified 64-bit scalar in two words reduced the 2²⁸-endpoint table's keys and values from 8 to 6 GiB. Complete online-proof medians were 160 ms for the released 96-bit-row baseline and 157 ms for the compact candidate; this small difference does not establish a reliable speed gain. A further seven signed solves at 75% fill were slower on six paired targets but sharply faster on one, so 50% remains the default pending a larger sample. All 21 series proofs passed native and independent audits. Old ECDLP-64 public-table cache files have a different identity and must be rebuilt with the compact format.

A [v0.7.65 ECDLP-64 orbit-mode comparison](benchmarks/cuda64-orbit-mode-2026-12-20/README.md) completed one original signed target in both full-point and negation CUDA modes while BN-96 shared the RTX 4090. The negation walk used 34.8% fewer operations but had 35.4% lower proof-normalized operation rate, leaving complete wall times effectively equal at 35.693 and 35.687 seconds. Both proofs passed native and independent audits. This one pair does not establish expected-time superiority or measure ECDLP-96; the full-point 96-bit profile remains unchanged.

The subsequent [v0.7.64 ECDLP-64 table-size comparison](benchmarks/cuda64-table29-2026-12-20/README.md) used seven matched original signed targets and the same RTX 4090 CUDA executable for both compact tables. Doubling prepared endpoints from 2²⁸ to 2²⁹ raised GPU table storage from 6 to 12 GiB and preparation from 68.346 to 125.779 seconds. Median complete online proof time fell from 160.189 to 116.752 ms in this sample; six of seven pairs were faster, with three changes around one millisecond. All 14 proofs passed native and independent audits. Randomized collision lengths and the small sample limit any expected-speed claim. The [co-resident memory rehearsal](validation/cuda-sprint-memory-2026-12-20/README.md) found only 335 MiB free with the previous 2²⁸ SS-68 table, so that pairing is too tight for a reliable live sprint.

An [eight-target SS-68 comparison](benchmarks/ss68-table27-2026-12-20/README.md) reduced its public table from 2²⁸ to 2²⁷ endpoints. Median complete online proof time rose from 40.552 to 57.642 ms, while table memory fell from 6 to 3 GiB and fresh preparation from 41.936 to 26.384 seconds. Six paired solves were slower. All 16 proofs passed native and independent audits. With ECDLP-64 at 2²⁹ and the four small curves armed simultaneously, the lower-memory SS-68 setting left 3,407 MiB free on the RTX 4090 even while BN-96 ran. It is a sprint-level memory allocation, not a faster SS-68 method in isolation.

A [seven-target small-curve sprint comparison](benchmarks/small-sprint-modes-2026-12-20/README.md) ran both native mixed CPU/CUDA and all-CUDA modes with the published v0.7.64 executable. Each mode completed the same signed December 14–20 targets for ECDLP-36, SS-36, ECDLP-52 and SS-52. All 56 proofs passed native and independent audits. Mixed mode uses CPU rho for the two 36-bit curves and CUDA BSGS for the two 52-bit curves; all-CUDA uses BSGS for all four. Median post-beacon proof time was 14.891 versus 5.408 ms for ECDLP-36, 16.917 versus 22.878 ms for SS-36, 42.589 versus 47.724 ms for ECDLP-52, and 46.639 versus 43.305 ms for SS-52, respectively. The mixed mode does not release the dominant 52-bit GPU tables, and it loses substantially on ECDLP-36 in this sample. We therefore retain all-CUDA prearming for the next live sprint; seven targets do not establish a stable expected-speed ranking.

A [256-step ECDLP-80 CPU batch](benchmarks/cpu80-batch256-2026-12-18/README.md) completed the same original signed December 17 target as the compact-history 128-step version. Proof-normalized rate rose from 146.609 to 153.491 million group operations per second, a 4.694% gain in this one pair; the 256-step solve took longer because its random walk required more operations. The proof, hashes, raw logs and repeatable independent audit are archived. Automatic backend selection is unchanged. The measured rate gain applies only to this ECDLP-80 seeded-negation comparison.

A [64-step ECDLP-80 CPU batch](benchmarks/cpu80-batch64-2026-12-18/README.md) subsequently completed that same signed target at 133.749 million operations per second, 12.862% below the 256-step result. Both full proofs passed native and independent audits. The 64-step walk required more than twice as many operations to collide, so its 17,760.585-second wall time is not by itself a throughput comparison.

The [512-step ECDLP-80 CPU batch](benchmarks/cpu80-batch512-2026-12-18/README.md) completed the same signed target at 159.284 million operations per second, 3.774% above 256 steps. Its 2,621.251-second wall time reflects a much shorter collision walk as well as its higher operation rate. Native and independent audits passed. The operation rate increased monotonically across the completed 64-, 128-, 256- and 512-step runs, supporting 512 as the new word-mode default; ECDLP-96 and other modes remain unmeasured for this change.

The [two-fold ECDLP-80 field reduction](benchmarks/cpu80-twofold-2026-12-18/README.md) completed a further same-target signed CPU solve with a 256-step batch. It removed one redundant field-reduction fold and reached 169.663 million operations per second, 10.536% above the earlier 256-step build's 153.491 million. This isolates the arithmetic change in the production solver source. The shorter complete wall time also reflects a different collision length.

The [combined two-fold/512-step ECDLP-80 CPU build](benchmarks/cpu80-twofold-batch512-2026-12-18/README.md) then completed the same original signed target at 176.173 million operations per wall second. That is 10.603% above the prior 512-step build and 3.837% above the two-fold 256-step build. Its 6,215.013-second wall time was longer because its random collision path used more operations. The exact executable, source archive, proof and collector hashes are pinned, and native and independent ECDSA audits passed. ECDLP-96 has not yet completed a signed CPU comparison.

A [1024-step compact-history candidate](benchmarks/cpu80-batch1024-2026-12-17/README.md) then completed that same original signed target at 180.233 million operations per wall second, 2.305% above the two-fold/512-step control. It took 8,689.218 seconds because its collision path used more operations. The proof passed native and independent audits; source, executable and evidence hashes are pinned. This one signed solve supports a small ECDLP-80 throughput gain, not a future solve-time prediction. ECDLP-96 remains unmeasured.

A [four-product field-multiplication candidate](benchmarks/cpu80-four-product-2026-12-17/README.md) kept the 512-step batch and completed the same original signed target at 181.170 million operations per wall second, 2.836% above the released two-fold/512-step control. Its 5,648.614-second wall time also reflects a shorter randomized collision path. The separate same-target 1024-step candidate measured 180.233 million/s. Native and independent audits passed, and exact source, executable, proof and collector hashes are pinned. This supports adopting four-product multiplication for the 80-bit CPU word mode; ECDLP-96 throughput remains unmeasured.

The [combined four-product/1024-step build](benchmarks/cpu80-four-product-batch1024-2026-12-17/README.md) subsequently completed the same signed ECDLP-80 target at **186.614 million operations per wall second**, 3.005% above four-product/512 and 3.540% above two-fold/1024. It needed 1.669 trillion operations and 8,941.847 seconds before collision, so its longer wall time does not negate the throughput gain. Source, executable, proof and raw-log hashes are pinned; native and independent audits passed. This one signed comparison supports adopting the combined CPU word path, with ECDLP-96 still unmeasured.

An [adjacent-build proof-verification comparison](benchmarks/onepass-verify-2026-12-18/README.md) completed 36 original signed December 17 and 18 CPU/CUDA small-curve solves on the workstation. The candidate reuses the public key and canonical message returned by the signature verifier, avoiding a duplicate derivation. All proofs and exact outputs are archived and independently audited. Two CPU signed targets per curve showed less than a millisecond median difference; CUDA complete-solve variation was much larger and did not demonstrate a speed gain. This change does not alter the choice of curve-solving algorithm or the site-clock records below.

A [CIOS CUDA Montgomery multiplication trial](benchmarks/cuda96-cios-2026-12-19/README.md) completed four original signed ECDLP-64 solves in two same-nonce, equal-operation pairs while BN-96 shared the GPU. The draft's proof-normalized operation rate was 12.254% and 2.620% lower than the released v0.7.53 L2 baseline. All four proofs passed native and independent audits. This does not support replacing the ECDLP-64 default; ECDLP-96 and BN-96 complete-solve speed remain unmeasured for the draft.

## SS-128 descent runtime prepared before the signed beacon

On the same original signed December 20 SS-128 target, the published v0.7.60 binary spent 1,628 ms after reading the beacon, while a candidate that constructs the certified descent runtime during `--preload-field-logs` spent 52 ms. Both produced independently audited complete proofs with identical solutions. This was a **cached target**: neither run performed new descent trials. Complete process intervals were 168.908 and 166.943 seconds, so the result primarily moves setup outside the online timer; it does not establish a faster fresh-target solve or a live site-clock improvement. The [matched proofs, hashes, logs and audit](benchmarks/ss128-runtime-preload-2026-12-20/README.md) are archived.

## December 22 live solves: nine site-accepted proofs

The RTX 4090 workstation submitted ECDLP-36/52/64/80 and SS-36/52/68/128 on the new signed round by 00:02 UTC, then completed and submitted ECDLP-96 at 20:34:28 UTC. [All nine original proofs, site receipts, public bundles and independent audit](benchmarks/daily-2026-12-22/README.md) are archived. The first seven GPU site clocks span 1.233–129.559 s; the preloaded v0.7.77 CPU SS-128 proof took 22.172 s of native target compute and arrived at 30.321 s. The ECDLP-96 CUDA proof took 73,934.816 s (20.537 h) of native compute and 74,068.493 s on the site's midnight clock. It was the day's first ECDLP-96 submission, without beating the all-time record. BN-96 was running at the updated capture. These are distinct targets, with public precomputation excluded from native compute times, not matched algorithm comparisons.

## December 21 live solves: nine site-accepted proofs

The RTX 4090 workstation directly submitted nine original signed December 21 UTC targets: ECDLP-36/52/64/80, SS-36/52/68/128 and BN-96. [All nine proofs, site receipts, official bundles and the independent audit](benchmarks/daily-2026-12-21/README.md) are archived. The six shortest site clocks were 294–691 ms; ECDLP-80 arrived at 111.431 s, SS-128 at 30.354 s, and BN-96 at 16,608.478 s with first blood. ECDLP-96 was still running when the archive was captured. Compute intervals exclude prior public-table and field-log preparation; these are distinct targets, not matched comparisons.

## December 20 live solves: nine site-accepted proofs

The RTX 4090 workstation directly submitted six prepared CUDA sprint proofs, then ECDLP-80, SS-128 and [BN-96 #3710](https://ecdlp.live/proof/3710) from its daily runners. [All nine original signed proofs, site receipts, official bundles, raw logs and an independent audit](benchmarks/daily-2026-12-20/README.md) are archived. The sprint's local beacon-to-proof intervals were 244–339 ms; the site clocks were 279–579 ms. ECDLP-64 and BN-96 each earned first blood for their curves. ECDLP-80 took 92.941 s after loading its public table and reached the site at 146.004 s; SS-128 took 15.643 s of native target compute and reached the site at 30.495 s. BN-96 took 70,641.937 s of cubic-orbit CUDA compute and reached the site at 70,925.690 s. Neither public table preparation nor the SS-128 field-log campaign is included in the shorter target intervals. None beat a standing all-time record. These are distinct daily targets, not matched algorithm comparisons.

## December 19 live solves: eight site-accepted proofs

The RTX 4090 workstation directly submitted six original signed December 19 UTC targets from its prearmed v0.7.54 CUDA sprint: ECDLP-36/52/64 and SS-36/52/68. The persistent CUDA runner later submitted ECDLP-80 [#3617](https://ecdlp.live/proof/3617) after 50.130 s of online target work, and the CPU runner submitted SS-128 [#3621](https://ecdlp.live/proof/3621) after a 413.008 s native run. [All eight proofs, site receipts, public proof bundles, raw logs and independent audit](benchmarks/daily-2026-12-19/README.md) are archived. The sprint's local signed-beacon-to-proof times were 244–271 ms; site midnight-to-arrival clocks ranged from 276 ms (ECDLP-64, [#3578](https://ecdlp.live/proof/3578)) to 618 ms (ECDLP-36, [#3581](https://ecdlp.live/proof/3581)). The signed-beacon fetch itself took about 220 ms. One submission was reconciled against its published site proof bundle after an uncertain response. None beat the standing site record. Public table preparation preceded each local online interval and is excluded from those intervals; ECDLP-96 shared the GPU during the sprint. These are eight distinct live targets, not matched algorithm comparisons.

## December 18 live solves: eight site-accepted proofs

The RTX 4090 workstation directly submitted eight original signed December 18 targets: ECDLP-36/52/64/80 and SS-36/52/68/128. [Their proofs, site receipts, exact executable hashes and CI audit](benchmarks/daily-2026-12-18/README.md) are archived. Six prearmed CUDA sprint proofs were ready 262–301 ms after beacon read, with separate site midnight-to-arrival clocks of 295–559 ms. The verified 75%-filled ECDLP-80 CUDA generator table took 74.782 s of native target compute on this round; its site clock was 119.809 s. The SS-128 CPU run took 15.762 s of native target compute including certified-log replay; its site clock was 30.428 s. Earlier public table construction and SS-128 field-log construction are excluded. These are single-target outcomes with different methods, not matched algorithm medians. None beat the all-time site record.

## CUDA negation-orbit parity: two signed targets

The RTX 4090 first compared released full-point L2 and released negation-orbit
CUDA walks in two same-target signed ECDLP-64 pairs. Negation retained
71.775–72.825% of the full-point operation rate, near the theoretical
break-even point for a two-point quotient. A candidate that selects the
canonical sign from the Montgomery y-coordinate's low bit then completed
eight more signed solves over two original targets, alternating with the
released negation mode. Three pairs with periodic samples logged 0.894–0.979%
higher on-device operation rate for parity. Proof-normalized rates varied
substantially with search length and startup. The [twelve proofs, raw logs,
fixed-nonce runners, hashes and independent audit](benchmarks/cuda-negation-parity-2026-12-19/README.md)
are archived. The candidate remains opt-in; ECDLP-80 and 96-bit signed
parity solves have not been benchmarked, and the active ECDLP-96 search
continues on the full-point kernel.

## CUDA negation-orbit prefix writes: matched signed solve

The [ECDLP-64 matched experiment](benchmarks/cuda-orbit-prefix64-2026-12-17/README.md) used the same original signed December 17 target, walk nonce, GPU geometry and 16-bit distinguished-point spacing for three complete solves. The baseline took 14.995 and 14.975 s of CUDA compute; omitting two final prefix stores took 15.018 s. Each proof recorded the same 20,467,154,944 group operations and passed native and independent audits. The 23–43 ms difference provides no evidence of a gain, so the prefix-store change stays out of the default CUDA kernel. ECDLP-96 shared the GPU during these runs.

## December 17 live solves: nine site-accepted proofs

The RTX 4090 workstation initially completed and directly submitted original signed ECDLP-36/52/64/80 and SS-36/52/68/128 targets. [Those eight proofs, exact site receipts, hashes and a CI audit](benchmarks/daily-2026-12-17/README.md) are archived. ECDLP-80 took 2.258 s of native compute with a previously verified 75%-filled CUDA generator table; its site midnight-to-arrival clock was 55.912 s. The preloaded SS-128 CPU search took 74.457 s after the beacon and reached the site at 91.467 s. These are single target outcomes, not method medians; public table construction and SS-128 field-log construction/replay are excluded from the native timers. The two 36-bit CUDA attempts stopped on distinguished-point buffer overflow; released CPU `auto` solved and submitted those targets, with site clocks of 136.065 s and 137.043 s that include the recovery delay. Later [complete signed CUDA replays](benchmarks/daily-2026-12-17/README.md) solved both 36-bit targets without overflow using either 5-bit spacing, a capacity-adjusted development build, or the checksum-verified tagged v0.7.50 CUDA release at the original 4-bit spacing; none were resubmitted or used as a speed ranking. The runner later completed a ninth signed target, [BN-96 #3511](benchmarks/bn96-2026-12-17/README.md), after 45,570.486 s of cubic-orbit CUDA compute and then started ECDLP-96. The BN-96 proof and site receipt are independently audited; its 45,629.541 s site clock includes earlier daily work and submission.

An opt-in [ECDLP-80 prearmed sprint rehearsal](benchmarks/sprint80-2026-12-17/README.md) loaded and validated the same public table in 29.385 s **before** reading the signed December 17 beacon. It then completed that original target and saved a verified proof in 6.170 s from beacon read, with ECDLP-96 sharing the GPU. Its deterministic signature matches the previously accepted daily proof, so the rehearsal made no submission. This one randomized search was slower than the 2.258 s daily solve on the same target and remains far from the 385 ms site record; it validates pre-beacon residency, not a speedup.

A [released v0.7.85 table rebuild and signed December 23 control](benchmarks/v85-precomp80-2026-12-23/README.md) constructed a fresh 75%-filled ECDLP-80 cache in 1,567.153 s, reloaded it in a separate process, and solved the original signed target in 108.101 s online. The same target's daily CUDA rho solve took 40.369 s of native compute. Both proofs passed native and independent audits. The prepared route was slower in this pair, so the daily rho default stays in place; this one stochastic target does not settle expected performance.

## CUDA batch-16 kernel: signed solve comparison

Two sets of eight complete signed ECDLP-64 and SS-68 solves compared the published v0.7.45 L2 CUDA kernel with an experimental 16-way affine batch kernel on the RTX 4090. [All sixteen proofs, raw measurements, exact binary hashes and scripts](benchmarks/cuda-batch16-2026-12-16/README.md) are archived and independently checked in CI. Batch-16 had lower proof-normalized operation throughput in seven of eight pairs, including all four warm-GPU pairs. Random collision lengths made full wall times vary in both directions. This evidence does not justify replacing the default L2 kernel; larger curves remain unmeasured for this candidate.

## CUDA batch-four kernel: signed solve comparison

Four pairs of complete original signed ECDLP-64 and SS-68 solves compared an experimental four-way affine batch kernel with the published v0.7.45 L2 CUDA kernel on the RTX 4090. The same BN-96 CUDA search ran in the background for every case. [All eight proofs, raw timings, exact executable hashes and guarded run script](benchmarks/cuda-batch4-2026-12-17/README.md) passed independent and native audits. The candidate's proof-normalized operation rate was 34.9–37.1% lower in all four pairs (median 36.2% lower). Random collision lengths made wall times mixed. This concurrent-workload evidence supports retaining the published L2 default for these curves; other curves and an uncontended GPU are unmeasured.

## Warp-cooperative CUDA kernel: signed solve screen

An earlier warp-cooperative candidate and the matching published v0.7.13 CUDA executable each solved two original signed ECDLP-64 targets on the RTX 4090 while BN-96 also used the GPU. [All four proofs, exact binary hashes, guarded script, hardware check and raw timings](benchmarks/cuda-warp-2026-12-17/README.md) pass native and independent audits. The warp candidate's proof-normalized operation rate was 45.7% and 46.6% lower in the two matched pairs. One warp wall time was shorter due to a shorter random collision path. This result does not justify porting the older prototype for ECDLP-64; ECDLP-80/96 and BN-96 remain unmeasured for that kernel.

## December 16 live solves: eight site-accepted proofs

The workstation completed and directly submitted the original signed December 16 UTC targets for ECDLP-36/52/64/80 and SS-36/52/68/128. All eight [proofs and site receipts](benchmarks/daily-2026-12-16/README.md) pass the released native verifier and an independent ECDSA/curve audit in CI. The six prearmed CUDA sprint proofs were ready 281–359 ms after the signed beacon; their separate site midnight-to-arrival times were 303–575 ms. The later SS-128 CPU target run took 1,052.099 s of native compute and the CUDA L2 ECDLP-80 solve took 1,340.507 s and 3.312 trillion group operations. Their site arrival clocks were 1,385.600 s and 4,004.653 s respectively. The ECDLP-80 site clock also includes unsuccessful fixed-generator attempts and daily-runner recovery; neither unsuccessful attempt is counted as a benchmark solve. These are individual completed targets with different methods and clocks, not matched algorithm medians.

The released v0.7.45 CUDA client also [built a verified 75%-filled ECDLP-80 table and completed the same signed target](benchmarks/daily-2026-12-16/ecdlp-80-precomputed-fill75-v0.7.45.json): 1,614.586 s public preparation, 40.790 s cache load and 310.151 s online solve. Its proof matches the earlier accepted signature and passed native and independent checks. It was not resubmitted. The earlier development high-fill solve took 310.295 s on this same target; neither this near match nor the 943.019 s default-fill result constitutes a representative method ranking.

On the **different original signed December 15 target**, the same released v0.7.45 CUDA binary loaded both verified tables separately and completed both proofs. [Archived proofs, exact task outputs, hashes and the guarded run script](benchmarks/ecdlp80-fill-pair-2026-12-16/audited-results.json) are checked in CI. The 75%-fill run took 64.301 s to reload and 215.450 s online; the 50%-fill run took 44.610 s to reload and 188.554 s online. Both match the earlier accepted signed target and were not resubmitted. The December 16 target favored 75% fill while December 15 favored 50%, with only one random collision per setting and target. More distinct signed solves are required before changing the default fill level. Public table construction is excluded from the online times.

## December 14 live solves: six sprint proofs and ECDLP-80

The tagged v0.7.20 Windows CUDA executable prepared ECDLP-64, SS-68 and four BSGS tables before the signed midnight beacon. It completed and directly submitted all six original daily challenges from the RTX 4090 workstation. Each saved proof passed the same release verifier and an independent ECDSA/curve audit. The [proofs, site receipts, executable hash and audited result](benchmarks/record-sprint-2026-12-14/audited-results.json) are archived. Public preparation is separate from the local beacon-to-proof interval; the official site clock measures midnight-to-submission arrival. One solve per curve is an observation, not an algorithm median.

| Curve | CUDA method | Public setup | Local proof ready | Site accepted | All-time record at snapshot |
| --- | --- | ---: | ---: | ---: | ---: |
| `ecdlp-36` | BSGS | 0.790 s | 301 ms | [589 ms, #3274](https://ecdlp.live/proof/3274) | [205 ms, gunnar](https://ecdlp.live/proof/3102) |
| `ecdlp-52` | BSGS | 0.790 s | 306 ms | [491 ms, #3288](https://ecdlp.live/proof/3288) | [187 ms, gunnar](https://ecdlp.live/proof/3085) |
| `ecdlp-64` | Fixed generator | 39.012 s | 345 ms | [380 ms, #3286](https://ecdlp.live/proof/3286) | [208 ms, rossng](https://ecdlp.live/proof/3068) |
| `ss-36` | BSGS | 0.790 s | 300 ms | [566 ms, #3272](https://ecdlp.live/proof/3272) | [184 ms, gunnar](https://ecdlp.live/proof/3227) |
| `ss-52` | BSGS | 0.790 s | 307 ms | [597 ms, #3277](https://ecdlp.live/proof/3277) | [193 ms, gunnar](https://ecdlp.live/proof/3228) |
| `ss-68` | Fixed generator | 10.991 s | 301 ms | [328 ms, #3278](https://ecdlp.live/proof/3278) | [322 ms, grittygrease](https://ecdlp.live/proof/3230) |

The SS-68 site result was 6 ms outside the standing all-time record. Receipt-time daily ranks and first-blood flags can change as earlier submissions are verified, so this record uses accepted proof IDs and the archived all-time leaderboard snapshot rather than claiming a lasting daily rank.

After the sprint, tagged v0.7.22 prepared a 2²⁹-endpoint ECDLP-80 generator table on the same RTX 4090 and solved the original signed daily target. Public preparation took 344.075 s; the complete signed-beacon-read-to-saved-proof interval after preparation took 56.979 s. The site accepted [proof #3304](https://ecdlp.live/proof/3304) at 1,302.529 s after midnight. The [proof, receipt and timing record](benchmarks/record-sprint-2026-12-14/audited-results.json) passed the released verifier and independent ECDSA audit. It is one complete solve, not a median, and the public table was built after midnight; its online interval must not be mistaken for the full session or the site clock. The standing [0.385 s ECDLP-80 record](https://ecdlp.live/proof/2914) remains credited to rossng.

The experimental native NFS path also solved the original signed December 14 SS-128 target on the workstation CPU with eight threads. Certified factor-base logs came from 73,626 filtered equations and a full-rank 52,067-column system; the native target search then found a smooth lift. The saved proof passed the development binary, tagged v0.7.31 and an independent curve/ECDSA audit, and the site accepted [proof #3314](https://ecdlp.live/proof/3314). Its 287.416-second native target-run timer includes precomputation replay but excludes the earlier relation campaign, linear algebra and log construction. The site reported 79,448.464 seconds from midnight UTC to arrival. The [proof, receipt and exact binary hash](benchmarks/ss128-nfs-2026-12-14/audited-result.json) are retained. This is one successful target solve using bounded smooth-lift search, not a measured general descent method or a claim to the standing [0.254-second record](https://ecdlp.live/proof/3276).

## December 15 live sprint: five accepted CUDA proofs

The tagged v0.7.31 CUDA executable prepared four small-curve BSGS tables and an SS-68 fixed-generator table before the signed midnight beacon. It solved and directly submitted five original daily targets on the RTX 4090 workstation. Every archived proof passed the released native verifier and an independent curve/ECDSA audit; each matches its site receipt. The [proofs, outcomes, executable hash and audited result](benchmarks/record-sprint-2026-12-15/audited-results.json) are archived. The site clock includes submission arrival, while local proof-ready time starts at the signed beacon. These are five same-round observations, not method medians.

| Curve | CUDA method | Local proof ready | Site accepted |
| --- | --- | ---: | ---: |
| `ecdlp-36` | BSGS | 315 ms | [329 ms, #3330](https://ecdlp.live/proof/3330) |
| `ss-36` | BSGS | 303 ms | [323 ms, #3317](https://ecdlp.live/proof/3317) |
| `ecdlp-52` | BSGS | 317 ms | [622 ms, #3322](https://ecdlp.live/proof/3322) |
| `ss-52` | BSGS | 316 ms | [494 ms, #3315](https://ecdlp.live/proof/3315) |
| `ss-68` | Fixed generator | 320 ms | [626 ms, #3325](https://ecdlp.live/proof/3325) |

The verified-beacon-to-durable-proof interval was 9.9–26.9 ms. Beacon acquisition took 293.8 ms, the main measured local delay. The additional signed site feed in v0.7.34 is an unmeasured attempt to shorten it.

The persistent CUDA daily runner then completed two more original signed December 15 targets on the same workstation, using tagged v0.7.26 CUDA rho. Both [proofs and accepted site receipts](benchmarks/daily-extra-2026-12-15/audited-results.json) passed the native verifier and an independent ECDSA/curve audit. These later site times include the delay after midnight and are distinct from native solve timers. Neither set an all-time record.

| Additional curve | Native solve timer | Site accepted |
| --- | ---: | ---: |
| `ecdlp-64` | 2.849 s | [172.540 s, #3351](https://ecdlp.live/proof/3351) |
| `ecdlp-80` | 189.413 s | [456.696 s, #3353](https://ecdlp.live/proof/3353) |

The same certified SS-128 factor-base logs supported a second original signed target on December 15. A bounded eight-thread native CPU smooth-lift search found a proof in 2740.482 s of target-run time, including log replay; the earlier relation and linear-algebra campaign is excluded. The site accepted [proof #3357](https://ecdlp.live/proof/3357) at 3643.381 s after midnight. The [proof, receipt, binary hash and independent audit record](benchmarks/ss128-nfs-2026-12-15/audited-result.json) are retained.

The tagged v0.7.35 executable recovered a third original signed SS-128 target, from December 13, in 1824.639 s of native target-run time with eight CPU threads. The released verifier and an independent ECDSA audit passed. The site accepted the later submission as [proof #3367](https://ecdlp.live/proof/3367), 202580.596 s after the round's midnight anchor. The [proof, site receipt, exact binary hash and trial counts](benchmarks/ss128-nfs-2026-12-13/audited-result.json) are archived. All three target runs reuse the same earlier field-log campaign, whose cost is excluded. They show repeatable recovery from certified logs, but do not establish a general descent method or a representative solve-time distribution.

### SS-128 CPU generator-cache comparison

The development zero-node workspace saved exact, independently checked field answers while preserving the parallel large-field search. Two original signed targets were solved again with the same certified log bundle and eight CPU threads. Both new proofs passed the tagged verifier and independent ECDSA audit; the generator certificate passed native and independent field audits. These are repeated historical targets, so the new proofs were not submitted again. [Proofs, generator certificate, plan and telemetry](benchmarks/ss128-cache-only-2026-12-15/audited-result.json) bind the observations to the exact development executable.

| Signed target | Uncached native target run | Cache-only native target run | Generator trials, old → new | Target trials, old → new |
| --- | ---: | ---: | ---: | ---: |
| December 14 | 287.416 s | 286.130 s | 1,682 → 1,698 | 145,559 → 145,639 |
| December 13 | 1824.639 s | 876.439 s | 1,634,541 → 0 | 1,162,770 → 1,164,641 |

The December 14 run populated the cache; its timing was effectively unchanged. On the December 13 target, the generator answer was a verified cache hit and the native target run saved 948.200 s in this one paired observation. An offline daily run then reproduced the signed December 14 proof with both field answers cached, using zero search trials but still taking 200.483 s for certified-log replay and proof creation. Every target-run timer excludes the earlier factor-base-log campaign and the one-time zero-node workspace preparation. Different executable builds and randomized parallel scheduling limit any general speed claim.

An opt-in [pre-beacon SS-128 validation](benchmarks/ss128-preload-2026-12-15/audited-result.json) replayed the exact certified logs before reading the archived signed December 14 beacon. The same fully cached target and signature then produced a verified proof in 1.647 s of post-beacon native compute time. Its complete wall time was 198.417 s, including 195.858 s of prior certificate replay; rank replay accounted for 185.977 s. The published v0.7.36 verifier and independent ECDSA audit passed. This repeated historical target was not submitted and does not measure a live midnight result or reduce the total CPU work.

### SS-128 CPU thread count with full signed solves

The published v0.7.37 Windows CPU executable solved that **same archived, signed December 14 target** six more times, with both field answers already certified in the reusable cache. Each fresh child process replayed the full field-log certificate, read and verified the signed beacon, recovered the curve scalar, and wrote a handle-bound proof. All six proofs passed the released native verifier and independent ECDSA audit. The RTX 4090 continued a BN-96 search during these CPU runs. [Proofs, logs, hashes and exact timings](benchmarks/ss128-threads-2026-12-15/audited-results.json) are archived.

| CPU threads | Complete child-process wall | Native compute after preload |
| ---: | ---: | ---: |
| 8 | 199.007 s | 1.706 s |
| 12 | 177.974 s | 1.651 s |
| 16 | 164.012 s | 1.645 s |
| 20 | 166.007 s | 1.652 s |
| 24 | 172.023 s | 1.651 s |
| 32 | 178.105 s | 1.634 s |

Sixteen threads was fastest in this one-target sweep and cut 34.995 s from the eight-thread complete wall time. The 20-thread result was only 1.995 s slower, so this sample does not distinguish those settings reliably. The certified-log construction happened earlier and is excluded from every row. Repeated deterministic answers and signatures make this a replay/thread-tuning comparison, not six independent daily targets or a representative speedup distribution. The December 16 SS-128 preloader and its daily fallback profile now use 16 threads; a live midnight result remains unmeasured.

### SS-128 logical-CPU affinity with a live signed target

On the original signed December 19 target, the live 16-worker daily solve took 413.008 s for 1,524,035 target trials. A fresh 16-worker process restricted to logical CPUs 0–15 (`0x0000ffff`) took 369.320 s for 1,465,107 trials with the same published v0.7.48 CPU executable and a separate generator-only forest. That is **7.505% more effective trials per second** and 10.578% less complete time in this one pair. An eight-worker run with the same mask took 409.876 s for 1,461,267 trials, 3.386% fewer trials per second than the unpinned 16-worker baseline. All three complete signed proofs passed native and independent audits; only the live baseline was submitted. [Proofs, exact binary/cache hashes, logs and audit](benchmarks/ss128-affinity-2026-12-19/README.md) retain the evidence. The one-target result supports an optional workstation-specific affinity setting, not a portable default or a future solve-time guarantee.

### SS-128 exact fraction-free lattice reduction on two signed targets

The published v0.7.56 rational-LLL method spent 98.4% of measured CPU target-search time constructing rank-four lattice bases on two original signed SS-128 targets. An exact fraction-free Gram–Schmidt recurrence eliminated repeated rational normalization. With the same diagnostic timing overhead, certified field logs, 16-worker affinity mask and separate generator-only forests, the candidate completed the December 19 target in 10.993 s versus 252.102 s and the December 15 target in 7.457 s versus 163.439 s. Effective target-trial rates rose **22.60× and 21.75×**; trial counts changed slightly with parallel winner timing. The proof timers are post-preload online solves and exclude the earlier field-log campaign and pre-beacon replay. All four complete proofs passed native and independent ECDSA checks. The final uninstrumented production build also solved a third signed target, December 17, in 2.498 s post-preload and 118.632 s complete fresh-process wall; it is a validation, not another matched comparison. Tests compare the exact arithmetic with an independent rational oracle on five SS widths and check kernel and LLL invariants across all ten. [Proofs, timings, binary hashes, phase data and runners](benchmarks/ss128-lattice-profile-2026-12-19/README.md) retain the evidence. These retrospective solves were not resubmitted; the ratio does not predict every future target.

### SS-128 exact scalar-Gram recurrence on two signed targets

The scalar-Gram candidate and tagged v0.7.45 baseline each completed the original signed December 14 and 15 targets, using separate generator-only forests with the same certified field logs and 16 CPU threads. The candidate changes the exact Gram recurrence used to screen quartic lifts; the field logs, target answer, proof format and verification are unchanged. All four proofs pass native and independent audits and reproduce the already accepted signed targets, so they were not resubmitted. [The four proofs, run script, logs, binary hashes and audit](benchmarks/ss128-gram-scalar-2026-12-16/audited-results.json) are archived.

| Signed target | Baseline complete wall | Candidate complete wall | Baseline target compute | Candidate target compute | Target lift trials, baseline → candidate |
| --- | ---: | ---: | ---: | ---: | ---: |
| December 14 | 211.954 s | 195.169 s | 44.778 s | 29.272 s | 146,215 → 151,591 |
| December 15 | 448.159 s | 335.368 s | 279.838 s | 164.910 s | 944,016 → 980,928 |

The candidate completed both full solves faster, by 7.9% and 25.2%; target compute fell 34.6% and 41.1% with similar lift counts. The pair order was reversed on the second target. These are two retrospective paired observations, not a throughput median. One-time field-log construction and forest preparation are excluded from each row, while fresh-process replay is included in wall time.

### SS-128 incremental exact Gram updates on two signed targets

The [December 17 paired comparison](benchmarks/ss128-gram-incremental-2026-12-17/README.md) kept the certified field logs, separate fresh forests and 16-thread workstation setup fixed while updating the integer Gram matrix after each exact LLL row operation. Both the scalar-Gram baseline and the candidate completed the original signed December 14 and 15 targets. All four proofs passed independent and released-client audits and were not resubmitted. The candidate raised target-search trial rate by 1.581% and 2.340%; complete solve wall times fell from 188.928 to 185.835 seconds and from 327.224 to 322.161 seconds. The two historical pairs support a small observed gain but do not estimate future solve-time variance.

### SS-128 early quartic leaf screening on two signed targets

The [current-version comparison](benchmarks/ss128-leaf-screen-2026-12-17/README.md) used the published v0.7.47 CPU executable as baseline and a candidate that rejects impossible quartic leaves before evaluating their field image. The original signed December 17 and 15 targets each received a fresh generator-only forest, the same certified field logs and 16 CPU threads. All four complete proofs passed native and independent audits and reproduced the already submitted targets. With pair order reversed, the candidate raised target-search trial rate by 3.345% and 3.692%; complete wall times fell from 200.769 to 196.508 seconds and from 312.034 to 307.332 seconds. The earlier field-log construction is excluded, while fresh-process replay is included in each wall time. These two retrospective targets support a measured small speed gain, not an expected future latency.

### SS-128 shortest ternary quartic lifts on two signed targets

A later [v0.7.48 matched comparison](benchmarks/ss128-ternary-2026-12-17/README.md) tried enumerating short ternary lattice combinations before selecting the 16 lowest exact norms per shift. The same workstation, certified logs, separate generator-only forests and 16-thread setup produced four complete signed proofs; all passed independent and native checks. Target trial throughput changed only +0.129% and +1.437%. The December 17 candidate finished 2.023 s sooner, while the December 15 candidate took 241.756 s longer because its changed lift path needed 2,383,331 rather than 882,912 trials. The published lift selection remains the default. These two retrospective targets do not measure expected solve-time variance, and prior field-log construction is excluded.

### SS-128 CPU thread count with a fresh target search

For a different signed December 15 target, each v0.7.37 solve started with its **own** certified generator-only forest: the same field-log bundle, forest plan and generator answer, but no saved target answer or shift-progress state. The archived run script creates those forests separately. Both processes replayed the complete rank certificate before reading the archived beacon and then found the curve scalar through nonzero smooth-lift search. Both proofs reproduce the accepted target and signature of [site proof #3357](https://ecdlp.live/proof/3357), passed the released verifier and independent ECDSA audit, and were saved without duplicate submission. The [run script, proofs, search progress, logs and byte hashes](benchmarks/ss128-fresh-target-2026-12-15/audited-results.json) are retained.

| CPU threads | Complete child-process wall | Native compute after preload | Target lift trials |
| ---: | ---: | ---: | ---: |
| 16 | 472.251 s | 309.803 s | 980,480 |
| 20 | 529.533 s | 364.411 s | 1,176,144 |

Sixteen threads finished 57.282 s earlier on this one target, but its walk also needed 195,664 fewer trials. The different search paths prevent attributing that wall-time gap to CPU throughput. An earlier sequential attempt reused the first run's target-answer cache and is excluded. These retrospective solves exclude the earlier field-log campaign, network delivery and site submission; they are not live midnight or population-wide performance estimates.

### SS-128 bounded recursive descent comparison

A separate v0.7.37 CPU run solved that same signed December 15 target with a fresh **eight-node recursive-descent forest** and the same certified generator answer. The forest registered all eight allowed ideal jobs, published no new certified log extension, and fell back to parallel smooth-lift search. The proof passed the native verifier and independent ECDSA audit; its target signature matches the zero-node baseline. [Proof, forest plan, node roster, search checkpoint, timings and hashes](benchmarks/ss128-recursive-pilot-2026-12-15/audited-result.json) are archived.

| Same signed target, 16 CPU threads | Complete solve wall | Target lift trials |
| --- | ---: | ---: |
| Zero-node closed-roster baseline | 472.251 s | 980,480 |
| Eight-node recursive-descent pilot | 546.802 s | 981,872 |

The pilot took 74.551 s longer in this one pair and used 1,392 more target trials. Its separate forest preparation took 162.968 s and is excluded from both solve rows, as is the earlier field-log construction. This bounded setting did not improve this target, so the daily configuration remains the zero-node parallel search. Other forest sizes or targets could behave differently; this is a completed-solve comparison, not a general throughput measurement.

### SS-128 batched smoothness screening on three signed targets

The same 16-thread generator-only search was run with the released v0.7.37 baseline and a development binary that batches the norm smoothness screen for each shift. All six runs began from separate forests with the same certified logs and no saved target answer. Each proof passed native verification and an independent ECDSA audit, and each pair reproduces the corresponding accepted site signature. [Exact scripts, proofs, search checkpoints, telemetry, binary and file hashes](benchmarks/ss128-batch-smoothness-2026-12-15/audited-results.json) are archived.

| Signed target | Baseline complete wall | Batch complete wall | Baseline trials/s | Batch trials/s |
| --- | ---: | ---: | ---: | ---: |
| 2026-12-13 | 545.789 s | 499.357 s | 3,174.9 | 3,240.3 |
| 2026-12-14 | 207.370 s | 211.171 s | 3,059.9 | 3,134.9 |
| 2026-12-15 | 472.251 s | 435.645 s | 3,164.8 | 3,239.9 |

Candidate throughput rose by 2.06%, 2.45% and 2.37% on the three targets, respectively. Complete wall time improved on December 13 and 15 but regressed slightly on December 14. The different parallel search paths needed different trial counts, so complete wall time cannot isolate the screening cost. These are retrospective completed solves, excluding earlier certified-log construction and network submission; no duplicate proof was submitted.

A later [SS-128 candidate-screening comparison](benchmarks/ss128-deferred-identity-2026-12-16/README.md) rejected unusable norms before the exact Frobenius identity check. The final revision preserved the original zero-lift handling and completed a signed December 14 target with a 0.59% higher trials-per-compute-second rate than a fresh baseline, though its complete wall time was 1.075 s slower. An earlier prototype completed three signed December 13–15 pairs with 0.31–0.68% higher trial rates; those timings do not measure the exact final binary. All eight proofs passed native and independent checks. These small samples do not establish a dependable future solve-time gain.

The [v0.7.44 borrowed-norm comparison](benchmarks/ss128-norm-dedup-2026-12-16/README.md) removes per-family norm clones and repeated equal norms from the batched product. Against the published v0.7.44 CPU binary, complete signed December 14 and 15 pairs raised post-preload trial rates by 0.50% and 0.10%. Their wall times improved by 4.061 s and 1.070 s, but this is too little evidence for a dependable latency claim. All four proofs and the exact archived scripts/results pass native and independent audits. The concurrent BN-96 CUDA search experienced lower throughput during these CPU comparisons; no further workstation CPU pair was run while it remained active.

## CPU algorithm versus CUDA comparison

A [December 15 RTX 4090 kernel-layout experiment](benchmarks/cuda-kernel-layout-2026-12-15/README.md) completed four more signed ECDLP-64 solves. The warp-per-lane and shared-memory-prefix CUDA prototypes both passed hardware correctness checks, but each processed about half as many walk operations per second as the L2 default in its matched pair. The faster wall-time shared-memory solve encountered a much earlier random collision. Neither prototype replaced the released default.

A later [six-solve ECDLP-80 prefix-layout comparison](benchmarks/cuda-prefix7-2026-12-15/README.md) used the signed December 15 target and the published v0.7.39 CUDA executable as its baseline. Skipping an unused final prefix write with a loop condition did not help. Computing the final product outside the prefix loop improved proof-normalized work rate by 0.8% and 1.5% in two opposite-order pairs, while collision luck dominated complete wall time. All six proof files passed native and independent audits; the BN-96 daily search shared the GPU.

CPU and CUDA L2 cells are **median complete wall times across the same three daily targets, December 9–11 UTC**, except the marked CPU ECDLP-80 result, which is one complete December 11 solve. The published CUDA rho and development BSGS columns are **one complete December 11 UTC solve per curve** at 32,768 GPU threads. All fresh CUDA paths include process startup; BSGS also includes its public-table preparation. Client versions, sample sizes, caches and random-walk luck differ; these are observed comparisons, not a future solve-time guarantee.

| Curve | CPU `auto` | CPU `native` | CPU `crandall` | CPU `mov` | CUDA rho v0.7.9 | CUDA rho L2 (dev) | CUDA BSGS (dev) | CPU threads |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `ecdlp-36` | 0.033 s | 0.289 s | 0.351 s | — | 7.283 s | 0.293 s | 0.709 s | 4 |
| `ecdlp-52` | 0.368 s | 1.392 s | 2.234 s | — | 19.235 s | 0.621 s | 0.451 s | 16 |
| `ecdlp-64` | 15.802 s | 12.578 s | 86.372 s | — | 17.431 s | 3.708 s | — | 12 |
| `ecdlp-80` | — | — | 4777.611 s† | — | 301.138 s | 250.569 s | — | 20 |
| `ss-36` | 0.033 s | 0.468 s | 0.335 s | 0.293 s | 7.095 s | 0.254 s | 0.256 s | 4 |
| `ss-52` | 0.357 s | 1.549 s | 3.952 s | 2.505 s | 9.585 s | 0.495 s | 0.444 s | 12 |

`auto` is the existing specialized CPU route on these small curves; `native` is batched fixed-width curve rho; `crandall` uses specialized small-prime arithmetic; `mov` maps the supersingular problem into an extension field and runs rho there. †The ECDLP-80 CPU word-negation result is [one audited original signed solve](benchmarks/cpu80-negation-2026-12-11/audited-result.json), not a three-day median. A dash means **no published full workstation solve for that method**, not zero work. `auto` has the lowest observed CPU median on four curves; `native` leads ECDLP-64 only in this older three-target sample. The newer matched seven-target ECDLP-64 comparison below favors `auto`. The CPU completed the 36- and 52-bit cases faster than the fresh CUDA processes in this sample.

The [CPU thread sweep](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md) retains 99 complete proofs and all worker counts. The [CPU method record](benchmarks-2026-12-11-v0.7.9-workstation-methods.md) retains 36 additional complete proofs. The [published CUDA record](benchmarks-2026-12-11-v0.7.9-cuda.md) retains six proofs. The [L2 CUDA record](benchmarks/cuda-l2-2026-12-11/audited-results.json) retains eighteen independently audited original signed proofs and exact executable/source hashes. All CUDA L2 cases were fresh processes with the waiting record client and its idle tables resident on the same workstation.

### Matched ECDLP-64 CPU comparison, v0.7.20

The same seven original signed daily targets from December 6–11 and 13 were each solved with the tagged v0.7.20 Windows CUDA executable on the CPU at 12 threads. The methods ran serially in fresh processes, alternating which ran first; a BN-96 CUDA search continued concurrently. These wall times include process startup, target derivation, solving, signing and proof output. All fourteen proofs passed the release verifier and an independent Python curve/ECDSA audit. The [individual proofs, process records and audited summary](benchmarks/cpu64-matched-2026-12-13/results.json) bind each time to the signed target and executable hash. Archived PowerShell run records use LF line endings for portable checkout; each row also retains its original workstation byte hash.

| CPU method | Median complete wall, seven targets | Fastest | Slowest | Paired wins |
| --- | ---: | ---: | ---: | ---: |
| `auto` | 17.042 s | 10.366 s | 21.701 s | 6/7 |
| `native` | 32.675 s | 11.035 s | 41.557 s | 1/7 |

This sample favors the existing `auto` default on ECDLP-64. Random collision times can vary greatly, so it does not prove a fixed speed ratio. The earlier three-target v0.7.9 row above used different dates and a different binary; it remains useful historical evidence rather than a current route choice.

The opt-in [ECDLP-80 CUDA negation-quotient result](benchmarks/cuda-negation-2026-12-13/audited-result.json) is one complete original signed December 13 solve on the same RTX 4090. It took 3,849.593 s of cumulative full-process wall time across three checkpointed attempts, with a BN-96 CUDA search running concurrently throughout. The saved proof passed the development client, published v0.7.19, and an independent Python ECDSA audit. A separate Python arithmetic audit checked 34 relations sampled from a checksum-verified 611,103-point intermediate checkpoint. The result is excluded from the median table above because the workload, date, and random walk differ. It does not establish a speedup over full-point L2 rho.

The opt-in negation walk also completed an [original signed ECDLP-64 target](validation/cuda-negation64-2026-12-17/README.md) on December 17, with 14.995 s of native compute and 20.467 billion proof-normalized operations. Native and independent audits passed, and the deterministic signature matches the previously accepted site proof. ECDLP-96 shared the GPU, and no same-walk full-point comparison was run; this result establishes correct full-target operation of the 64-bit sign orbit, not a speed ranking.

The same signed target and fixed initial walks then tested an experimental [orbit-prefix-store change](benchmarks/cuda-orbit-prefix64-2026-12-17/README.md). All three baseline/candidate/baseline proofs required exactly 20,467,154,944 operations and passed independent checks. CUDA compute times were 14.995/15.018/14.975 s, respectively, with ECDLP-96 sharing the GPU. The candidate showed no measurable benefit in this paired result, so its kernel edit remains experimental. This comparison is between two negation kernels, not between negation and full-point rho.

## Prepared CUDA BSGS: complete online proofs

These development measurements use 32,768 GPU threads and one curve per prepared client. Each cell is the median of three complete original signed daily targets, December 9–11. The contiguous online timer starts **after public table and fixed-point preparation, before reading the signed beacon file**, and ends after target derivation, solving, signing, full native verification and durable proof output. Setup is separate. These times exclude HTTP delivery and process startup and do not establish a prepared CPU/GPU ranking.

| Curve | One-time preparation | Complete online proof | GPU threads |
| --- | ---: | ---: | ---: |
| `ecdlp-36` | 0.211 s | 3.702 ms | 32,768 |
| `ecdlp-52` | 0.387 s | 10.686 ms | 32,768 |
| `ss-36` | 0.210 s | 2.853 ms | 32,768 |
| `ss-52` | 0.378 s | 10.339 ms | 32,768 |

The [BSGS development record](benchmarks-2026-12-11-cuda-bsgs.md) keeps all 40 audited cold/prepared proofs, exact source and executable hashes, the three thread configurations and setup costs. Each 52-bit table uses 3 GiB for keys and indices. No benchmark proof was submitted and no site record is claimed. A simultaneous record sprint has its own scheduling and network costs.

## Prepared CUDA fixed-generator search

The fixed-generator engine was measured on the same three original signed daily targets as BSGS, with 32,768 GPU threads. Each median spans beacon-file read through durable verified proof after public preparation. The 64-bit table used 2^29 distinguished endpoints and about 12 GiB of GPU memory; the smaller tables use less memory. All candidates were checked in the original curve group before signing.

| Curve | Fixed-generator setup | Fixed-generator online median | BSGS online median |
| --- | ---: | ---: | ---: |
| `ecdlp-36` | 0.198 s | 4.860 ms | 3.702 ms |
| `ecdlp-52` | 0.345 s | 7.311 ms | 10.686 ms |
| `ss-36` | 0.192 s | 4.337 ms | 2.853 ms |
| `ss-52` | 0.343 s | 10.100 ms | 10.339 ms |
| `ecdlp-64` | 60.991 s | 93.686 ms | — |

The [twelve audited 36/52-bit proofs](benchmarks/precomp-small-2026-12-11/audited-results.json) and [three audited 64-bit proofs](benchmarks/precomp-64-2026-12-11/audited-results.json) retain individual timings, exact source/binary and proof hashes. A separate [SS-68 prepared sprint rehearsal](benchmarks/ss68-2026-12-13/prepared-audited-result.json) completed one original signed target with 11.879 s public setup and 61.977 ms beacon-file-to-proof online time; it is a single solve, not a median. These local intervals exclude beacon download and submission delivery; millisecond differences in small samples are not guaranteed future speedups or site records.

For the December 14 sprint, the published v0.7.19 executable solved the **same seven signed beacon-derived SS-68 targets** with two public table sizes while a BN-96 search ran on the same GPU. The site lists December 13 as [SS-68’s start date](https://ecdlp.live/api/overview), so December 6–11 are retrospective pre-launch targets; only December 13 was an active daily challenge. Every saved proof passed native verification on creation and an independent ECDSA/curve audit. [Individual times, proof hashes and audit output](benchmarks/ss68-precomp-tuning-2026-12-13/tuning.json) are retained; none of these repeat-target proofs was submitted.

| SS-68 public table | Public setup | Median complete online proof, seven days | Slowest of seven |
| --- | ---: | ---: | ---: |
| 2²⁶ endpoints, DP8 | 11.892 s | 66.993 ms | 160.637 ms |
| 2²⁸ endpoints, DP8 | 46.299 s | 48.058 ms | 93.998 ms |

The [same seven signed SS-68 targets](benchmarks/ss68-thread-sweep-2026-12-13/results.json) were then solved with the tagged v0.7.19 binary at two larger GPU thread counts, keeping the 2²⁸-endpoint, DP8 table. All 14 new proofs passed the native verifier and an independent ECDSA/curve audit. The BN-96 quotient search shared the GPU; the variants ran sequentially.

| SS-68 GPU threads | Public setup | Median complete online proof, seven days | Slowest of seven |
| --- | ---: | ---: | ---: |
| 32,768 (prior run) | 46.299 s | 48.058 ms | 93.998 ms |
| 65,536 | 31.471 s | 33.393 ms | 59.787 ms |
| 131,072 | 29.686 s | 52.834 ms | 74.834 ms |

A [2²⁹-endpoint run at 65,536 threads](benchmarks/ss68-table29-2026-12-13/results.json) solved the same seven signed targets with the same tagged executable. Its 62.633 s public setup yielded a 31.812 ms median and 50.001 ms slowest complete online proof; all seven proofs passed native and independent verification. This is a small 1.581 ms median difference from the table-28/65,536-thread run, and the 2²⁹ table needs about 12.88 GB, 6.44 GB more device storage than the 2²⁸ table. The December 14 sprint retains table 28 because the larger table cannot fit alongside its other two prepared CUDA processes during the measured co-residency setup.

Each thread count changes the deterministic walk seeds, so this small sample mixes throughput with random-walk luck. The 65,536-thread configuration gave the best 2²⁸-table online median and is used for the December 14 SS-68 sprint. The 2²⁸ table needs at least 6.44 GB of device storage, so it is a conditional workstation tuning choice rather than a default for every GPU. A [seven-target ECDLP-64 table-28 run](benchmarks/ecdlp64-table28-2026-12-13/tuning.json) independently verified every proof with 86.326 s public setup, 114.357 ms median online time and 342.530 ms slowest online time. This uses different dates and a different executable from the earlier table-29 comparison, so it does not establish that table-28 is faster for ECDLP-64. A [three-process RTX co-residency check](benchmarks/ss68-precomp-tuning-2026-12-13/co-residency.json) armed SS-68 table-28, ECDLP-64 table-28 and all four small-curve tables together with 2.4 GB free, while BN-96 was also active. The December 14 workstation runner uses those two table sizes; site timing still includes fresh beacon delivery and proof submission.

The [December 12 live sprint](benchmarks/record-sprint-2026-12-12/audited-results.json) completed five independently verified original daily proofs, saved without submission under the previous deadline policy. The [December 13 live sprint](benchmarks/record-sprint-2026-12-13/audited-results.json) completed five more at 269–299 ms local proof-ready time; all were independently verified and accepted by the site as #3238–#3242 after the sprint, with no all-time records. These clock-adjusted ready times include fresh-beacon delivery and are not directly comparable to the prepared local intervals above. The later site receipt times include manual submission delay.

## 48-bit CUDA checkpointed solve

One original signed `ecdlp-96` target completed on the RTX 4090 with the tagged v0.7.13 CUDA executable: **15.038 hours cumulative solver elapsed**, 309,221,703,548,928 group operations, 131,072 GPU threads and 28 distinguished-point bits. The [saved proof and audited result](benchmarks/cuda96-2026-12-11/audited-result.json) bind the target, exact executable hash, operation count and timing. The proof passed native verification on the workstation and again locally, plus an independent ECDSA/curve audit.

The elapsed value comes from the proof’s `compute_ms` across resumed checkpoint sessions; it includes solver setup and checkpoint work. It is one observed target, not a median, a fresh-process wall time or the site’s midnight-to-submission time. The historical proof was not submitted: the site already had a December 11 solve and its all-time record was 32.084 seconds.

A second original signed ECDLP-96 target completed on [December 22](benchmarks/daily-2026-12-22/README.md) with 73,934.816 seconds (20.537 h) of cumulative CUDA compute and 458,194,013,913,088 group operations. The site accepted [proof #3834](https://ecdlp.live/proof/3834) as that day's first ECDLP-96 submission at 74,068.493 seconds from midnight. The archived proof, receipt and public bundle pass native and independent curve/ECDSA checks. This was a different target and release from the 15.038-hour result, so the two times do not establish an algorithm speed difference.

## Repeated active SS-68 CPU solves, v0.7.20

The published v0.7.20 binary ran seven fresh CPU process pairs on the **same active December 13 signed target**, alternating `auto` (then native rho) and explicit `mov`, with 20 threads. These are fourteen complete proofs, each checked by the release verifier and an independent Python curve/ECDSA audit. Wall time includes process startup, target derivation, solving, signing and proof output; a BN-96 CUDA search continued on the same workstation. The [individual proofs, process records and audited summary](benchmarks/ss68-cpu-repeated-2026-12-13/results.json) retain executable, beacon and proof hashes. Repeating one target measures random-start variation; it does not supply seven distinct site challenges.

| v0.7.20 CPU route | Median fresh complete proof | Median reported search rate | Paired wins |
| --- | ---: | ---: | ---: |
| `auto` (native at v0.7.20) | 14.724 s | 94.4 M ops/s | 1/7 |
| `mov` | 8.204 s | 165.7 M ops/s | 6/7 |

The faster repeated MOV route is now the default for fresh SS-68 CPU `auto` runs. Existing native and MOV checkpoints keep their recorded engine; explicit `--backend native` and `--backend mov` remain available. The search rates count each engine’s own operations, so the complete-proof wall comparison is the practical result.

## SS-68 CPU and CUDA single-target solves

All four methods completed the same original signed December 13 SS-68 target on the RTX 4090 workstation. The CPU runs used the published v0.7.18 Windows CPU binary with 20 threads; CUDA rho used 131,072 GPU threads and the prepared route used 32,768. Fresh-process wall includes startup and proof output. The prepared route built a public table before reading the beacon file, so its separate online interval excludes 11.879 s of setup. A BN-96 GPU search was active in the background.

| Method | Fresh-process wall | Solver/online interval | Group operations | Evidence |
| --- | ---: | ---: | ---: | --- |
| CPU `native` | 11.815 s | 11.091 s | 1,043,970,652 | [Proof and process record](benchmarks/ss68-2026-12-13/cpu-comparison.json) |
| CPU `mov` (Tate/Fp² rho) | 7.688 s | 7.490 s | 1,232,873,887 | [Proof and process record](benchmarks/ss68-2026-12-13/cpu-comparison.json) |
| CUDA L2 rho | 2.128 s | 1.381 s | 1,911,554,048 | [Proof and site receipt](benchmarks/ss68-2026-12-13/audited-result.json) |
| CUDA fixed-generator, prepared | 12.472 s including setup | 61.977 ms after setup | Not reported | [Proof, process and sprint outcome](benchmarks/ss68-2026-12-13/prepared-audited-result.json) |

All four proofs passed the native verifier and an independent curve/ECDSA audit. The site accepted the CUDA rho [proof #3251](https://ecdlp.live/proof/3251), daily rank 2 at receipt; the later CPU and prepared CUDA proofs were saved locally because they reproduce the same signed target and handle. The all-time record remained 0.322 seconds. These are randomized single-target solves, not method medians. The prepared online time excludes public setup, beacon download and site submission; it cannot be read as an official record time.

## 40-bit CPU single-target solve

Ten complete solves of four original signed `ecdlp-80` targets ran on the i9-14900K, using 20 CPU threads except for the five December 17 runs' 24. Each result has its own proof, exact executable hash and independent ECDSA/curve audit:

| UTC target | CPU method | Solver elapsed | Group operations | Submission |
| --- | --- | ---: | ---: | --- |
| December 11 | `word-negation` | 4777.523 s | 694,233,157,387 | Saved locally |
| December 12 | `word-seeded` | 10926.990 s | 1,777,735,032,832 | [Accepted #3215](https://ecdlp.live/proof/3215); daily rank 8 at receipt |
| December 12 | `word-seeded-negation` | 4399.556 s | 613,230,023,374 | Saved locally; same handle and target as #3215 |
| December 12 | `word-negation` | 4407.713 s | 640,858,860,395 | Saved locally; same handle and target as #3215 |
| December 14 | `auto` (`crandall-word-v2`) | 11921.334 s | 1,879,402,151,936 | Saved locally; same handle and target as [CUDA #3304](https://ecdlp.live/proof/3304) |
| December 17 | `word-seeded-negation` | 16618.568 s | 2,318,474,977,279 | Saved locally; same handle and target as [CUDA #3487](https://ecdlp.live/proof/3487) |
| December 17 | `word-seeded-negation`, history-copy candidate | 4735.940 s | 690,626,447,754 | Saved locally; same handle and target as #3487 |
| December 17 | `word-seeded-negation`, compact-history candidate | 6282.097 s | 921,025,902,733 | Saved locally; same handle and target as #3487 |
| December 17 | `word-seeded-negation`, unbalanced-limb candidate | 6937.013 s | 1,338,706,223,614 | Saved locally; same handle and target as #3487 |
| December 17 | `word-seeded-negation`, tagged v0.7.65 control | 8793.390 s | 1,530,033,462,459 | Saved locally; same handle and target as #3487 |

The [December 11 word-negation evidence](benchmarks/cpu80-negation-2026-12-11/audited-result.json), [word-seeded evidence and site receipt](benchmarks/cpu80-seeded-2026-12-12/audited-result.json), [combined-method evidence](benchmarks/cpu80-seeded-negation-2026-12-12/audited-result.json), [matched word-negation evidence](benchmarks/cpu80-word-negation-matched-2026-12-12/audited-result.json), [December 14 auto proof](benchmarks/cpu80-auto-2026-12-14/audited-result.json), [December 17 baseline](benchmarks/daily-2026-12-17/cpu80-baseline/results.json), [history-copy candidate](benchmarks/cpu80-history-copy-2026-12-18/README.md), and [compact-history candidate](benchmarks/cpu80-compact-history-2026-12-18/README.md) passed native and independent verification. The three December 12 runs used the same original signed target, handle and signature. Both negation methods finished in about 4,400 seconds, versus 10,927 seconds for `word-seeded` without negation. The combined method used 4.5% fewer operations than `word-negation` while their solver times differed by just 0.2%. On the December 17 target, history-copy avoidance raised observed operation rate from 139.510 to 145.825 million per second, a 4.526% gain. Compact cycle history then reached 146.609 million per second, a further 0.538% on one target; its longer solve took 1.33 times more operations before the random walk found a collision. On the December 14 target, a separate `word-seeded-negation` attempt reached its 14,400-second budget without a proof, while `auto` solved in 11,921.334 seconds. An unfinished run is not a solve-time benchmark. These are single random-walk outcomes, so they do not establish expected method speed or rank. The table uses each proof's monotonic solver timer because host-clock adjustment affected some file timestamps. A CUDA search shared the GPU during the CPU solves. The site's midnight-to-arrival clock for #3215 was 67,643.124 seconds and is a different metric.

The [unbalanced-limb signed pair](benchmarks/cpu80-unbalanced-2026-12-20/README.md) used fresh sequential processes on that same December 17 target, with BN-96 CUDA running concurrently in both. Normalizing each proof's operation count by its full process wall time gives 192.978 M/s for the candidate and 173.997 M/s for tagged v0.7.65: a 10.909% observed throughput gain. Their collision lengths differ, so the shorter candidate wall time alone is not evidence of the arithmetic gain. Both proofs, raw process records and pinned launcher passed the independent audit.

## All 47 daily curves and live-site records

This table includes the 36 main-ladder curves and 11 auxiliary challenges. “Workstation proof” means a completed local solve in the evidence above. Other rows have **no verified complete workstation solve-time measurement**; this does not imply that the curve cannot be solved. The [solver catalog](solvers.md#current-curve-catalog) explains implemented routes and missing large-curve algorithms.

The site column is the **all-time official leaderboard record**, as captured from the [ecdlp.live overview API](https://ecdlp.live/api/overview) on **December 26, 2026 at 05:33:53 UTC** ([archived snapshot](benchmarks/leaderboard-2026-12-26.json)). Its clock runs from the midnight UTC drand anchor to submission arrival. It is **not the same metric** as our local fresh-process solve time and may reflect a different machine, method and submission latency. Click a record to view its proof; `—` means the site reported no all-time verified record in this snapshot.

### Prime-field curves

| Curve | Effective work bits | Workstation proof | Site all-time record |
| --- | ---: | --- | --- |
| `ecdlp-36` | 18 | CPU + CUDA | [0.159 s](https://ecdlp.live/proof/3894) · jok2000 |
| `ecdlp-52` | 26 | CPU + CUDA | [0.174 s](https://ecdlp.live/proof/3900) · jok2000 |
| `ecdlp-64` | 32 | CPU + CUDA | [0.208 s](https://ecdlp.live/proof/3068) · rossng |
| `ecdlp-80` | 40 | CPU + CUDA | [0.330 s](https://ecdlp.live/proof/4016) · odinfree |
| `ecdlp-96` | 48 | CUDA | [32.084 s](https://ecdlp.live/proof/2455) · Hatted_Magi |
| `eccp-109` | 54 | — | [44,012.637 s](https://ecdlp.live/proof/2590) · Hatted_Magi |
| `secp112r1` | 56 | — | [104,581.055 s](https://ecdlp.live/proof/2556) · MAXSIM |
| `curve125` | 61 | — | — |
| `eccp-131` | 65 | — | — |
| `secp144k1` | 71 | — | — |
| `p160` | 80 | — | — |
| `p192` | 96 | — | — |
| `fourq` (aux) | 122 | — | — |
| `ed25519` | 126 | — | — |
| `secp256k1` | 128 | — | — |
| `p256` | 128 | — | — |
| `brainpoolp256r1` (aux) | 128 | — | — |
| `p384` | 192 | — | — |
| `ed448` | 223 | — | — |
| `p521` | 261 | — | — |

The [ECDLP-80 record bundle](https://ecdlp.live/api/proof/2914/bundle) self-reports a precomputed-rho search on four RTX 5090 GPUs (197 ms of compute); the [ECDLP-96 record bundle](https://ecdlp.live/api/proof/2455/bundle) self-reports the same family of method on eight RTX Pro 6000 Blackwell GPUs (21.483 s of compute, 311.8 billion operations/s). The site verifies each mathematical proof and submission time, but these hardware, compute-time and method descriptions are participant-supplied metadata. Neither bundle accounts for public-table construction. These records therefore set valid site-clock targets, but do not measure single-RTX-4090 search throughput or fresh preparation cost.

### Pairing-friendly curves

The work-bit column below uses the project's best-known algorithm estimates, which are **not** estimates for every method implemented here. SS-128 and SS-192 are listed at about 34 and 42 bits for finite-field NFS. The client has multiple complete signed SS-128 solves with the same certified precomputation and bounded smooth-lift search, but no general large-field descent and no complete SS-192 solve. Native curve and MOV rho on SS-128 instead have roughly 63-bit work exponents, as reported by `ecdlp curves`. A dash in the proof column means no completed signed workstation solve.

| Curve | Effective work bits | Workstation proof | Site all-time record |
| --- | ---: | --- | --- |
| `ss-36` | 18 | CPU + CUDA | [0.160 s](https://ecdlp.live/proof/3902) · jok2000 |
| `ss-52` | 26 | CPU + CUDA | [0.173 s](https://ecdlp.live/proof/3897) · jok2000 |
| `ss-68` (aux) | 30 | CPU + CUDA | [0.182 s](https://ecdlp.live/proof/3898) · jok2000 |
| `ss-128` | 34 | CPU (prepared NFS) | [0.228 s](https://ecdlp.live/proof/3531) · grittygrease |
| `char3-97` (aux) | 40 | [CPU prepared QPA, #3935](validation-char3-qpa-2026-12-24/README.md) | [3.033 s](https://ecdlp.live/proof/3747) · gunnar |
| `ss-192` | 42 | — | [0.255 s](https://ecdlp.live/proof/3669) · grittygrease |
| `char3-163` (aux) | 44 | [CPU prepared QPA, #3936](validation-char3-qpa-2026-12-24/README.md) | [19.477 s](https://ecdlp.live/proof/3755) · gunnar |
| `ss-224` (aux) | 46 | — | [4.678 s](https://ecdlp.live/proof/3475) · lockbox |
| `bn-96` | 47 | [CUDA cubic orbit, #3511](benchmarks/bn96-2026-12-17/README.md) | [71.891 s](https://ecdlp.live/proof/3615) · zkgbo |
| `ss-256` (aux) | 49 | — | [1.204 s](https://ecdlp.live/proof/3104) · zkgbo |
| `mnt4-126` | 52 | — | [2.105 s](https://ecdlp.live/proof/3472) · lockbox |
| `mnt6-124` | 54 | — | [214.889 s](https://ecdlp.live/proof/3423) · mjos |
| `ss-320` (aux) | 55 | — | [2.984 s](https://ecdlp.live/proof/3232) · lockbox |
| `cp3-240` | 57 | — | [292.088 s](https://ecdlp.live/proof/3809) · hellkama_eu |
| `mnt6-159` | 58 | — | — |
| `ss-384` (aux) | 60 | — | — |
| `bls12-184` | 61 | — | [23,439.011 s](https://ecdlp.live/proof/3637) · hellkama_eu |
| `bn-128` | 64 | — | [38,642.343 s](https://ecdlp.live/proof/3829) · hellkama_eu |
| `ss-512` (aux) | 70 | — | — |
| `ss-512-trapdoor` (aux) | 70 | — | — |
| `mnt4-298` | 75 | — | — |
| `bn-160` | 80 | — | — |
| `bls12-256` | 85 | — | — |
| `rfc6509` | 97 | — | — |
| `bn254` | 100 | — | — |
| `bls12-381` | 124 | — | — |
| `bls24-509` | 185 | — | — |

## Reading and updating this record

Only full solves of original, signed daily targets earn a time. Kernel rates, known-key tests, timed-out searches and extrapolations stay out of these tables. A sample median describes these three targets and this machine; it is not a guaranteed future solve time. The three SS-128 prepared NFS results reuse one factor-base-log campaign; general large-field descent and competitive solvers for the remaining large pairing-friendly curves are incomplete.

The 48-bit-effective ECDLP-96 CUDA campaign used the tagged v0.7.13 Windows CUDA binary and [`scripts/run-cuda-96.ps1`](../scripts/run-cuda-96.ps1) on the RTX workstation. The runner kept a fixed UTC date and handle, checkpointed every five minutes, recovered across sessions, and natively verified the completed proof. `status.json`, per-attempt logs, the [audited result](benchmarks/cuda96-2026-12-11/audited-result.json) and the signed proof distinguish this completed solve from a timed-out search. The runner did not submit.

Keep the dated signed-proof evidence and leaderboard snapshot, then run `python scripts/render_workstation_benchmarks.py` to refresh only the leaderboard columns in this page and the README headline. Add new signed solve measurements and method comparisons separately after auditing their proofs. Earlier [laptop method comparisons and solve history](benchmarks-laptop-history.md) are background information. The [technical guide](technical.md) explains the engines and validation in detail.

For further actual CPU method comparisons, `scripts/benchmark_cpu.py` accepts 30 Weierstrass curves with an independent Python ECDSA/group auditor, including SS-68 and SS-224. It skips methods that do not apply to a selected curve. The other 16 catalog curves remain in the all-curve table but require their own independent proof auditor before this collector can publish a result for them.
