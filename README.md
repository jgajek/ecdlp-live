# ecdlp-live

Use your computer to solve the public mathematics challenges at [ecdlp.live](https://ecdlp.live/how-it-works), check your answers, and submit proof of your work to its leaderboard.

This program runs on your computer. It can use your CPU, and an optional CUDA build can use an NVIDIA GPU. You do not need to understand elliptic-curve mathematics to take part.

This walkthrough explains the ideas and takes you through your first submission. The [technical guide](docs/technical.md) contains the algorithms, tuning options, checkpoint formats, test results, and release instructions.

The original work in this repository is [MIT licensed](LICENSE). The upstream
`ecdlp-core` dependency and code adapted from the upstream project have separate,
currently unspecified licensing; see [upstream and provenance](docs/technical.md#upstream-and-provenance).
The optional native characteristic-three QPA source retains its contributor's
[MIT license and credit](third_party/gevermann/README.md).

## Current benchmarks

Recent matched comparisons on the RTX 4090 workstation use complete, independently verified signed solves. Each result compares the candidate with its stated baseline on the **same target**; different rows use different builds and targets. The [full benchmark record](docs/benchmarks.md) has raw proofs, setup costs, all 47 curves and separate site records.

**Last fully audited daily snapshot (December 24 UTC):** the RTX 4090 workstation [solved and submitted eight initial signed targets](docs/benchmarks/daily-2026-12-24/README.md), then added [char3-97 #3935](https://ecdlp.live/proof/3935) and [char3-163 #3936](https://ecdlp.live/proof/3936) with the native CPU QPA backend. The site credited both characteristic-three submissions as daily first blood. ECDLP-80 finished in 541.883 s of native CUDA compute, and the preloaded SS-128 CPU target in 8.513 s. ECDLP-96 reached its 16-hour budget without a proof. The eight initial and two QPA proofs have separate [audit records](docs/validation-char3-qpa-2026-12-24/README.md) and were accepted by the site. These daily outcomes are separate from the matched algorithm comparisons below.

**December 25 characteristic-three results:** two more [complete signed CPU solves](docs/benchmarks/daily-2026-12-25/README.md) were accepted as daily first blood. Char3-97 took 2.805 s of local compute but arrived at the site at 28.542 s because Char3-163 ran first; Char3-163 took 24.156 s of local compute and arrived at 24.819 s. The December 26 prearmed sprint ran Char3-97 first. Proofs, receipts and public bundles are hash-pinned and audited; public factor-base construction is excluded from these local compute times.

**December 26 characteristic-three comparison:** both signed daily targets were accepted as first blood. A [same-target parallel prearm trial](docs/benchmarks/char3-parallel-2026-12-26/README.md) produced four more complete 16+16-thread proofs: Char3-163 took 16.874 and 16.534 s versus 18.421 s in the live serial run, while Char3-97 slowed from 3.879 s to 5.760 and 5.719 s. No parallel site time was measured.

**Current Char3-163 record attempt:** a new [nine-proof same-target thread sweep](docs/benchmarks/char3-163-thread-sweep-2026-12-26/README.md) measured median Char3-163 CPU compute at **16.230 s with 16 threads**, **14.237 s with 24**, and **13.431 s with 32**. A separate signed two-curve rehearsal verified 15.158 s for Char3-163 at 32 threads, followed by 3.644 s for Char3-97 at 16 threads. A further [nine-proof duplicate-solver comparison](docs/benchmarks/char3-163-race-2026-12-26/README.md) found that two concurrently running, identically seeded 16-thread solvers delayed the first proof from a 14.520 s median with one 32-thread solver to 23.777 s. The workstation's next live sprint keeps one 32-thread Char3-163 solver first, then Char3-97. Site arrival on a fresh target remains unmeasured for this order. A [three-proof phase profile](docs/benchmarks/char3-phase-profile-2026-12-26/README.md) measured Layer 3 at a 9.15 s median of 15.424 s full compute, identifying the next CPU optimization target.

**Char3 CPU affinity check:** [ten additional complete same-target signed solves](docs/benchmarks/char3-affinity-2026-12-26/README.md) show that pinning only Char3-97 to logical CPUs 0–15 improved its median compute from 5.601 to 4.405 s, but slowed Char3-163 from 16.691 to 17.797 s. These offline proofs were not resubmitted.

**Char3 CPU allocation check:** [ten further complete same-target signed solves](docs/benchmarks/char3-thread-split-2026-12-26/README.md) tested eight threads for Char3-97 and 24 for Char3-163 against the 16+16 parallel control. Char3-97's median rose from 5.665 to 13.716 s; Char3-163's rose from 16.386 to 16.583 s. These offline proofs were verified and not resubmitted.

**New practical CPU route:** the two [characteristic-three signed solves](docs/validation-char3-qpa-2026-12-24/README.md) took **3.422 s** for char3-97 and **14.499 s** for char3-163 after reusable public factor-base builds of 174.374 s and 1,139.988 s. The exact [published v0.7.94 executable](docs/validation-char3-v094-official-2026-12-24/README.md) later solved the same signed targets in **2.890 s** and **13.185 s** at 16 CPU threads without resubmitting. The solve times exclude public setup. All proofs verify and match the accepted site targets. They are individual historical targets, not a forecast of future latency.

**Char3-163 prearm tuning:** [five complete same-target signed solves](docs/benchmarks/char3-qpa-prearm-2026-12-24/README.md) at 12, 16, 20, 24 and 32 CPU threads took 15.065, **13.207**, 13.772, 13.210 and 13.368 s of reported compute, respectively. Sixteen and 24 threads are effectively tied in this sample; 16 uses fewer CPU threads. These historical runs did not include live beacon delivery or site submission.

**Char3-97 thread tuning:** [five complete December 25 signed solves](docs/benchmarks/char3-97-thread-2026-12-25/README.md) at 8, 12, 16, 20 and 24 CPU threads took 4.544, 3.629, **2.730**, 2.990 and 3.217 s of reported compute on the RTX 4090 workstation's CPU. Sixteen threads remains its setting. These historical runs were not resubmitted to the site.

**Latest matched CPU improvement:** [five archived signed SS-128 targets](docs/benchmarks/ss128-full-candidates-2026-12-24/README.md) compare 16 versus 40 exact lift candidates per lattice basis. The 40-candidate arm won four of five solve times and processed 25.5% more candidate trials per second in aggregate. All ten proofs pass native and independent audits. The expanded roster is now the default for the 128-bit quartic field; this retrospective result does not change the already submitted December 24 proof.

**Latest CPU screen:** [ten matched SS-128 targets](docs/benchmarks/ss128-80-candidates-2026-12-24/README.md) compare 40 versus 80 exact lifts. The wider roster raised aggregate trial throughput 6.0% but won only one of ten complete solve times. All twenty signed proofs pass native and independent audits, so 40 remains the default.

**SS-128 cofactor batching:** [five matched original signed targets](docs/benchmarks/ss128-cofactor-batch-2026-12-26/README.md) kept the 40 exact lifts but processed their norms in groups of 16 instead of one group of 40. Sixteen won all five proof compute times and raised aggregate target-trial rate from 339,552 to 403,687 trials/s (+18.9%). Three eight-norm controls were slower than 16. All 14 proofs, including a no-override default check, pass native and independent audits. The 128-bit quartic field now defaults to 16; other widths retain their full-family batch.

| Processor | Candidate and signed curve | Matched result | Decision |
| --- | --- | --- | --- |
| CPU | [Fixed-width SS-128 Frobenius projection](docs/benchmarks/ss128-fixed-projection-2026-12-25/README.md), seven same-binary signed pairs | Fourteen complete proofs; 357,135→360,181 trials/s in aggregate (+0.85%); candidate won all seven trial-rate pairs and five proof compute times | Enable for the 128-bit quartic field; `ECDLP_QUARTIC_FIXED_PROJECTION=0` retains the arbitrary-precision path |
| CPU | [Balanced SS-128 cofactor products](docs/benchmarks/ss128-balanced-product-2026-12-25/README.md), six signed targets | Twelve complete proofs; +2.48% rate across four release-control pairs, +1.36% across two same-binary switch-only pairs | Adopt the exact balanced product; retain an opt-out for other log geometries |
| CPU | [80 exact lifts](docs/benchmarks/ss128-80-candidates-2026-12-24/README.md), SS-128 on ten signed targets | Twenty complete proofs; 80 won 1/10 solve times despite +6.0% aggregate trial throughput | Retain 40-lift default; archive 80-lift source and evidence |
| CUDA | [ECDLP-80 rho versus prepared table](docs/benchmarks/ecdlp80-precomp-second-target-2026-12-24/README.md), two signed targets | Prepared online 108.092 s versus rho 40.369 s on December 23; prepared 195.739 s versus rho 541.883 s on December 24 | Mixed stochastic results; retain rho default and measure a bounded prepared fallback after the small-curve sprint |
| CPU | [SS-128 P-core placement](docs/benchmarks/ss128-pcore-affinity-2026-12-20/README.md), two signed targets | Four full proofs; 16 workers delivered +14.05% and +14.98% post-beacon trials/s versus eight physical-core workers | Keep the 16-worker `0xffff` workstation profile |
| CPU | [SS-128 all-core placement](docs/benchmarks/ss128-allcore-affinity-2026-12-20/README.md), two signed targets | Six full proofs; adding E-cores reduced post-beacon trials/s by 4.75–7.29% versus 16 P-core logical workers | Keep the 16-worker `0xffff` workstation profile |
| CUDA | [Dedicated streams for four small curves](docs/benchmarks/cuda-bsgs-streams-2026-12-20/README.md) | 144 signed proofs; rotating-order seven-run slowest-proof median 51.4 ms released versus 51.2 ms dedicated, 50.9 ms with SS-36 priority | Mixed per-curve timings; keep released shared stream |
| CPU/CUDA | [Mixed versus all-CUDA sprint](docs/benchmarks/small-sprint-modes-2026-12-20/README.md), four 36/52-bit curves | 56 signed proofs; ECDLP-36 post-beacon median 14.9 ms mixed versus 5.4 ms all CUDA; other curves trade small gains | Keep all-CUDA prearming for the next live sprint |
| CUDA | [Larger compact public table](docs/benchmarks/cuda64-table29-2026-12-20/README.md), ECDLP-64 | Seven signed solves: 2²⁸→2²⁹ endpoints, online median 160.2→116.8 ms; preparation 68.3→125.8 s, memory 6→12 GiB | Prearm with the smaller SS-68 table to retain [3.4 GiB free](docs/validation/cuda-sprint-memory-2026-12-20/README.md) |
| CUDA | [Smaller public table](docs/benchmarks/ss68-table27-2026-12-20/README.md), SS-68 | Eight signed solves: 2²⁸→2²⁷ endpoints, online median 40.6→57.6 ms; memory 6→3 GiB | Use for six-curve co-residency; larger table faster alone |
| CUDA | [64-bit precomputed-table values](docs/benchmarks/cuda64-compact-2026-12-20/README.md), ECDLP-64 | 2 GiB less GPU memory at 2²⁸ endpoints; seven signed-solve median 160→157 ms | Keep compact representation; online speed gain unproven |
| CUDA | [Full point versus negation orbit](docs/benchmarks/cuda64-orbit-mode-2026-12-20/README.md), ECDLP-64 | One signed pair: 34.8% fewer operations with negation, 35.4% lower operation rate; both ~35.7 s wall | Keep full-point 96-bit profile; ECDLP-96 orbit comparison unmeasured |
| CPU | [Pre-beacon descent runtime](docs/benchmarks/ss128-runtime-preload-2026-12-20/README.md), SS-128 cached target | Post-beacon proof timer 1,628→52 ms; complete process 168.908→166.943 s | Move setup before beacon; fresh target and live result still unmeasured |
| CPU | [Certified log extension](docs/benchmarks/ss128-qthird-extension-2026-12-23/README.md), SS-128 on four archived signed targets | Eight full proofs; extended logs changed post-preload compute by −15.94%, −82.14%, −0.21% and +4.12% | Monitored live trial; preload and construction costs excluded |
| CPU | [Larger certified log extension](docs/benchmarks/ss128-qfourth-extension-2026-12-23/README.md), SS-128 on four archived signed targets | Eight full proofs; 10,611→14,346 ideal logs; q4 post-preload solve times changed +0.78%, −1.58%, +0.54%, 0% versus q3 | No clear win in four targets; compact audited certificate staged for live trial |
| CPU | SS-128 [q5 coverage](docs/benchmarks/ss128-qfifth-screen-2026-12-23/README.md) and [full-source join](docs/benchmarks/ss128-qfifth-full-2026-12-23/README.md), four archived signed targets each | Sixteen full proofs; 14,346→16,846→17,094 ideal logs. q5 lost all four q4 comparisons; the joined certificate won two and lost two q5 comparisons | Keep q4 for the next live preloader; retain joined logs for future targets |
| CUDA | [L2 prefix-write omission](docs/benchmarks/cuda-prefix7-2026-12-15/README.md), ECDLP-80 | +0.8–1.5% proof-normalized operation rate across three pairs | Small measured gain; wall times varied |
| CUDA | [80-bit field specialization](docs/benchmarks/cuda-p80-special-2026-12-20/README.md), ECDLP-80 | Three same-target signed solves: 92.744 s specialized versus 93.017/92.816 s generic online | 0.08–0.30% observed gain is within this small sample's variation; keep generic default |
| CUDA | [Even-Montgomery-y negation orbit](docs/benchmarks/cuda-negation-parity-2026-12-19/README.md), ECDLP-64 | +0.894–0.979% logged GPU operation rate in three signed-solve pairs | Small kernel gain; opt-in, ECDLP-80/96 unmeasured for v2 |
| CUDA | [128-thread cooperative inversion](docs/benchmarks/cuda-block-inv-2026-12-24/README.md), ECDLP-64/80 | Six ECDLP-64 proofs: 13.4–14.7% less compute in three matched pairs; two ECDLP-80 proofs: 284.035 versus 364.124 s (22.0% less); exact operations match in every pair | Keep opt-in pending complete ECDLP-96/BN-96 comparisons |
| CUDA | [Integrated Montgomery multiplication](docs/benchmarks/cuda96-cios-2026-12-19/README.md), ECDLP-64 | −12.254% and −2.620% proof-normalized operation rate in two same-walk signed pairs | Keep released L2 multiplication for this curve; 96-bit curves unmeasured |
| CUDA | [16-way affine batch](docs/benchmarks/cuda-batch16-2026-12-16/README.md), ECDLP-64/SS-68 | Lower operation rate in 7 of 8 pairs | Keep published L2 default |
| CUDA | [4-way affine batch](docs/benchmarks/cuda-batch4-2026-12-17/README.md), ECDLP-64/SS-68 | 34.9–37.1% lower operation rate in all four pairs | Keep published L2 default |
| CUDA | [32-lane warp inversion](docs/benchmarks/cuda-warp-2026-12-17/README.md), ECDLP-64 | 45.7–46.6% lower operation rate in both pairs against matching v0.7.13 | Do not port older prototype |
| CUDA | [Negation-orbit prefix-write omission](docs/benchmarks/cuda-orbit-prefix64-2026-12-17/README.md), ECDLP-64 | Same 20,467,154,944-operation signed walk: 14.995/14.975 s baseline versus 15.018 s candidate CUDA compute | No measured gain; keep existing kernel |
| CPU | [Scalar-Gram screening](docs/benchmarks.md#ss-128-exact-scalar-gram-recurrence-on-two-signed-targets), SS-128 | Complete solve wall time 211.954→195.169 s and 448.159→335.368 s | Faster on both retrospective targets |
| CPU | [Incremental Gram update](docs/benchmarks/ss128-gram-incremental-2026-12-17/README.md), SS-128 | Target trial rate +1.581% and +2.340%; complete wall time also fell in both pairs | Merged |
| CPU | [Fixed-width quartic inverse](docs/benchmarks/ss128-u128-inverse-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +0.973% and +1.961% effective trial rate; basis cost per trial fell 1.833% and 2.814% | Adopt for ≤128-bit quartic moduli; wider path unchanged |
| CPU | [Bounded-integer quartic norm](docs/benchmarks/ss128-fixed-norm-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +1.861% and +0.260% effective trial rate; candidate-generation cost per trial fell 25.422% and 22.591% | Adopt the checked path with arbitrary-precision fallback |
| CPU | [Exact Gram-suffix update](docs/benchmarks/ss128-gram-suffix-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +4.024% and +2.953% effective trial rate; basis cost per trial fell 7.083% and 5.451% | Adopt; exact replay and all-width tests passed |
| CPU | [Exact quotient-and-remainder Gram update](docs/benchmarks/ss128-divrem-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +5.160% and +5.634% target-trial rate; basis cost per trial fell 5.921% and 6.633% | Adopt the exact single-division check |
| CPU | [Exact lattice rounding division](docs/benchmarks/ss128-round-divrem-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +2.366% and +1.470% target-trial rate; basis cost per trial fell 2.099% and 0.951% | Adopt the quotient-and-remainder path |
| CPU | [Sparse initial quartic Gram](docs/benchmarks/ss128-sparse-initial-gram-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +1.066% and +0.903% target-trial rate; basis cost per trial fell 0.886% and 1.262% | Adopt the exact sparse construction |
| CPU | [Certified bounded lattice quotient](docs/benchmarks/ss128-bounded-quotient-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +2.220% and +1.664% target-trial rate; basis cost per trial fell 2.203% and 1.505% | Adopt the exact multiply-back check |
| CPU | [Borrowed LLL basis rows](docs/benchmarks/ss128-row-borrow-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +1.024% and +2.362% target-trial rate; basis cost per trial fell 0.341% and 2.275% | Adopt the clone-free row update |
| CPU | [Once-per-iteration LLL stop check](docs/benchmarks/ss128-lll-check-throttle-2026-12-22/README.md), SS-128 | Six signed solves across three targets: +2.25%, +0.22% and +1.85% trial rate; basis cost per trial fell in each pair | Adopt the bounded-check path; historical proofs not resubmitted |
| CPU | [Preserved full Gram determinant](docs/benchmarks/ss128-preserve-gram-det-2026-12-22/README.md), SS-128 | Six signed solves across three targets: +14.85%, +16.71% and +16.95% post-preload trial rate; basis time per trial fell 19–22% | Adopt exact determinant reuse after LLL swaps; tagged v0.7.78 control passed |
| CPU | [Exact adjacent-swap recurrence](docs/benchmarks/ss128-swap-recurrence-2026-12-22/README.md), SS-128 | Six signed solves across three targets: +4.32%, +1.70% and +4.97% post-preload trial rate against published v0.7.79; basis cost improved on two targets | Adopt certified integer interchange updates; one pair's basis cost rose 0.44% |
| CPU | [Reusable Frobenius powers](docs/benchmarks/ss128-precomputed-powers-2026-12-22/README.md), SS-128 | Six signed solves across three targets: +0.045%, +1.718% and +0.725% post-preload trial rate against published v0.7.80; basis cost mixed | Adopt fixed-power reuse; gain is small and uncertain |
| CPU | [Real-coordinate Frobenius projection](docs/benchmarks/ss128-real-projection-2026-12-22/README.md), SS-128 | Six signed solves across three targets: −0.741%, −0.864% and −0.981% trial rate versus published v0.7.81 | Keep published Fp² projection |
| CPU | [Reduced real-coordinate projection](docs/benchmarks/ss128-reduced-projection-2026-12-22/README.md), SS-128 | Six signed solves across three targets: −1.305%, −0.050% and +1.132% trial rate versus published v0.7.81 | Mixed; keep published Fp² projection |
| CPU | [Squared missing-prime quartic descent](docs/benchmarks/ss128-prime-power-2026-12-21/README.md), SS-128 | Eight signed solves across two builds and targets: −0.328% to −0.859% trial rate against matched baseline | Keep released descent; exact candidate archived |
| CPU | [Symmetric Gram construction](docs/benchmarks/ss128-symmetric-gram-2026-12-21/README.md), SS-128 | Four signed solves across two targets: +0.131% and −0.607% trial rate; basis cost per trial also mixed | Keep released construction |
| CPU | [Early quartic leaf screening](docs/benchmarks/ss128-leaf-screen-2026-12-17/README.md), SS-128 | Target trial rate +3.345% and +3.692%; complete wall time fell in both pairs | Merged for v0.7.48 |
| CPU | [16-worker logical-CPU affinity](docs/benchmarks/ss128-affinity-2026-12-19/README.md), SS-128 | +7.505% effective trial rate; 413.008→369.320 s on one same-target signed pair | Optional `0x0000ffff` workstation setting; repeat on more targets |
| CPU | [Exact fraction-free lattice reduction](docs/benchmarks/ss128-lattice-profile-2026-12-19/README.md), SS-128 | 252.102→10.993 s and 163.439→7.457 s post-preload signed solves; +22.60× and +21.75× effective trial rate | Two independently audited signed pairs; cofactor screening is now being optimized |
| CPU | [Binary GCD for batched cofactors](docs/benchmarks/ss128-binary-gcd-2026-12-19/README.md), SS-128 | 11.198→9.572 s post-preload signed solve; +15.77% trial rate on one same-target pair | Merged for v0.7.58; GCD phase fell 27.990→4.416 aggregate CPU seconds |
| CPU | [Binary GCD for per-norm stripping](docs/benchmarks/ss128-binary-strip-2026-12-19/README.md), SS-128 | 9.656→9.296 s post-preload signed solve; +5.06% trial rate on one same-target pair | Merged for v0.7.59; stripping fell 11.337→5.852 aggregate CPU seconds |
| CPU | [Four-family cofactor batching](docs/benchmarks/ss128-family-batch-2026-12-20/README.md), SS-128 | One signed pair: 14.663→16.092 s proof timer; 8.32% fewer trials/s and 40.05% more aggregate cofactor CPU time | Keep the one-family default |
| CPU | [Exact lattice rounding and Gram reuse](docs/benchmarks/ss128-lattice-rounding-2026-12-19/README.md), SS-128 | 9.443→7.951 s and 1.456→1.425 s post-preload signed solves; +19.07% and +11.84% trial rate | Merged for v0.7.60; lattice-basis time per family fell 23.67% and 24.84% |
| CPU | [Shortest ternary quartic lifts](docs/benchmarks/ss128-ternary-2026-12-17/README.md), SS-128 | One signed target 2.023 s faster; another 241.756 s slower | Keep v0.7.48 selection |
| CPU | [Avoid full walk-batch history copies](docs/benchmarks/cpu80-history-copy-2026-12-18/README.md), ECDLP-80 | +4.526% proof-normalized operation rate on one signed target; collision lengths differed | Candidate verified; more targets needed |
| CPU | [256-step compact-history batch](docs/benchmarks/cpu80-batch256-2026-12-18/README.md), ECDLP-80 | +4.694% proof-normalized operation rate against 128-step compact history on the same signed target | Superseded by 512 steps |
| CPU | [64-step compact-history batch](docs/benchmarks/cpu80-batch64-2026-12-18/README.md), ECDLP-80 | −12.862% proof-normalized operation rate against 256-step compact history on the same signed target | Rejected |
| CPU | [512-step compact-history batch](docs/benchmarks/cpu80-batch512-2026-12-18/README.md), ECDLP-80 | +3.774% proof-normalized operation rate against 256-step compact history on the same signed target | Adopted for 80/96-bit word modes; ECDLP-96 unmeasured |
| CPU | [Two-fold Crandall reduction](docs/benchmarks/cpu80-twofold-2026-12-18/README.md), ECDLP-80 | +10.536% proof-normalized operation rate against the prior 256-step build on the same signed target | Adopted for word modes; ECDLP-96 unmeasured |
| CPU | [Combined two-fold reduction and 512-step batch](docs/benchmarks/cpu80-twofold-batch512-2026-12-18/README.md), ECDLP-80 | 176.173 M/s; +10.603% against prior 512-step build and +3.837% against two-fold 256-step build on the same signed target | Control for newer candidates; ECDLP-96 unmeasured |
| CPU | [1024-step compact-history batch](docs/benchmarks/cpu80-batch1024-2026-12-17/README.md), ECDLP-80 | 180.233 M/s; +2.305% against the two-fold 512-step build on the same signed target | Candidate; four-product 512-step arithmetic was faster on this target |
| CPU | [Four-product field multiplication](docs/benchmarks/cpu80-four-product-2026-12-17/README.md), ECDLP-80 | 181.170 M/s; +2.836% against the released two-fold/512-step build on the same signed target | Former 512-step default; ECDLP-96 unmeasured |
| CPU | [Four-product multiplication with 1024-step batches](docs/benchmarks/cpu80-four-product-batch1024-2026-12-17/README.md), ECDLP-80 | 186.614 M/s; +3.005% against four-product/512 steps and +3.540% against two-fold/1024 on one signed target | Adopted for word modes; ECDLP-96 unmeasured |
| CPU | [Unbalanced 64-bit multiplication limbs](docs/benchmarks/cpu80-unbalanced-2026-12-20/README.md), ECDLP-80 | 192.978 versus 173.997 M ops/s; +10.909% proof-normalized rate on one same-target signed pair | Adopted in v0.7.67 for 80/96-bit CPU word modes; ECDLP-96 full-solve throughput unmeasured |

CUDA operation rate accounts for random differences in Pollard-rho collision length; complete wall times can move in the opposite direction. The SS-128 CPU comparisons reuse earlier certified field logs, whose construction cost is excluded. These small samples do not establish future solve-time distributions.

**Reference: Windows 11 x64 workstation, Intel Core i9-14900K and RTX 4090.** Complete, independently verified signed beacon-derived solves. The original five-curve CPU and baseline CUDA rho comparisons use published v0.7.9; the current matched ECDLP-64 CPU comparison uses v0.7.20 and the SS-68 single-target CPU result uses v0.7.18; the repeated CPU comparison uses v0.7.20. L2 rho, BSGS, the earlier fixed-generator runs, SS-68 CUDA rho and CPU word-negation/word-seeded/word-seeded-negation use development builds; ECDLP-96 uses tagged v0.7.13, BN-96 cubic-orbit CUDA uses tagged v0.7.45, and the seven-target SS-68 prepared series uses tagged v0.7.19. The original CPU and L2 rho values are three-day medians; ECDLP-64 CPU uses seven active signed targets. The SS-68 prepared series uses six retrospective pre-launch targets and the active December 13 target. Other marked results are individual solves or checkpoint totals. These sample sizes and clocks differ.

| Curve | CPU complete solve | CUDA complete solve | CUDA prepared* | Site all-time record* |
| --- | ---: | ---: | ---: | ---: |
| `ecdlp-36` | 0.033 s (`auto`, 4 threads) | 0.293 s (rho L2, dev) | 3.702 ms (BSGS) | [0.159 s](https://ecdlp.live/proof/3894) · jok2000 |
| `ecdlp-52` | 0.368 s (`auto`, 16 threads) | 0.451 s (BSGS, dev) | 7.311 ms (fixed generator) | [0.174 s](https://ecdlp.live/proof/3900) · jok2000 |
| `ecdlp-64` | 17.042 s (`auto`, 12 threads; 7 solves) | 3.708 s (rho L2, dev) | 93.686 ms (fixed generator) | [0.208 s](https://ecdlp.live/proof/3068) · rossng |
| `ecdlp-80` | 4399.556 s (`word-seeded-negation`, 20 threads; single solve) | 250.569 s (rho L2, dev) | [2.258 s](docs/benchmarks/daily-2026-12-17/README.md) (fixed generator; one live solve) | [0.330 s](https://ecdlp.live/proof/4016) · odinfree |
| `ecdlp-96` | — | 15.038 h (rho, resumed) | — | [32.084 s](https://ecdlp.live/proof/2455) · Hatted_Magi |
| `ss-36` | 0.033 s (`auto`, 4 threads) | 0.254 s (rho L2, dev) | 2.853 ms (BSGS) | [0.160 s](https://ecdlp.live/proof/3902) · jok2000 |
| `ss-52` | 0.357 s (`auto`, 12 threads) | 0.444 s (BSGS, dev) | 10.100 ms (fixed generator) | [0.173 s](https://ecdlp.live/proof/3897) · jok2000 |
| `ss-68` | 8.204 s (`mov`, 20 threads; 7 same-target solves) | 2.128 s (rho L2, single solve) | 31.812 ms (fixed generator; 7 solves) | [0.182 s](https://ecdlp.live/proof/3898) · jok2000 |
| `ss-128` | [1.676 s](docs/benchmarks/daily-2026-12-23/README.md) (preloaded certified-log CPU target run, 16 threads; one live signed solve) | — | — | [0.228 s](https://ecdlp.live/proof/3531) · grittygrease |
| `bn-96` | — | [12.658 h](docs/benchmarks/bn96-2026-12-17/README.md) (cubic orbit, one live signed solve) | — | [71.891 s](https://ecdlp.live/proof/3615) · zkgbo |

*Prepared CUDA excludes one-time public setup but includes the full local signed-beacon-to-proof workflow. Earlier comparisons used a beacon file; the live ECDLP-80 run fetched the signed beacon after preparation. The ECDLP-80 combined CPU value is monotonic solver time; other fresh values are wall times. These clocks, builds and sample sizes differ. The [matched ECDLP-64 CPU comparison](docs/benchmarks/cpu64-matched-2026-12-13/results.json) favors `auto` on six of seven original signed targets, retaining the current default. The December 12 word-seeded CPU proof was [submitted as #3215](https://ecdlp.live/proof/3215); same-target `word-seeded-negation` and `word-negation` proofs took 4,399.556 s and 4,407.713 s and were saved locally. A [December 14 `auto` CPU proof](docs/benchmarks/cpu80-auto-2026-12-14/audited-result.json) took 11,921.334 s on another signed target; the same-target negation attempt did not finish within 14,400 s. The [full algorithm comparison, setup costs and all 47 curves](docs/benchmarks.md) retain the evidence and dated leaderboard snapshot. [Laptop history](docs/benchmarks-laptop-history.md) is background.

The [December 23 workstation run](docs/benchmarks/daily-2026-12-23/README.md) submitted eight more original signed proofs. The public overview credits the handle with six first-blood standings; the short-curve sprint used four CUDA BSGS searches and two prepared CUDA tables. ECDLP-80 took 40.369 s of CUDA compute on this target, and preloaded SS-128 field logs gave a 1.676 s CPU target run. Every proof passed the released verifier, independent ECDSA audit and public-site bundle match. ECDLP-96 stopped at its 16-hour budget without a proof; the checkpoint was preserved for future work.

A [released v0.7.85 ECDLP-80 prepared-table control](docs/benchmarks/v85-precomp80-2026-12-23/README.md) rebuilt and reloaded a 75%-filled public cache, then completed the same signed December 23 target in 108.101 s online. The daily rho solve took 40.369 s on that target, so this pair does not justify switching the daily route. Both full proofs passed native and independent checks; the public table remains available for future signed comparisons.

The [seven paired SS-68 CPU repeats](docs/benchmarks/ss68-cpu-repeated-2026-12-13/results.json) each solved the same active signed December 13 target in fresh v0.7.20 processes. `mov` took 8.204 s median versus 14.724 s for v0.7.20 `auto` (then native), and won 6 pairs. All fourteen proofs passed native and independent checks. Fresh SS-68 CPU `auto` now selects MOV while existing native checkpoints still resume with native rho. The repeated target and random collision times limit how far this result generalizes.

On the same signed SS-68 target, [earlier CPU native and MOV proofs](docs/benchmarks/ss68-2026-12-13/cpu-comparison.json) took 11.815 s and 7.688 s fresh-process wall time. The independently audited CUDA rho proof took 2.128 s and was [accepted as #3251](https://ecdlp.live/proof/3251). A [prepared CUDA sprint rehearsal](docs/benchmarks/ss68-2026-12-13/prepared-audited-result.json) took 11.879 s public setup and 61.977 ms signed-beacon-file-to-proof time. A [v0.7.19 public-table comparison](docs/benchmarks/ss68-precomp-tuning-2026-12-13/tuning.json) improved the seven-target median to 48.058 ms with 2²⁸ endpoints; a subsequent [thread-count sweep](docs/benchmarks/ss68-thread-sweep-2026-12-13/results.json) measured 33.393 ms median with 65,536 threads. An [audited 2²⁹-endpoint run](docs/benchmarks/ss68-table29-2026-12-13/results.json) measured 31.812 ms median and 50.001 ms slowest on the same seven signed targets, with 62.633 s public setup. The December 14 concurrent sprint retains the smaller table to fit its other prepared CUDA processes. These local proofs were saved without another same-target submission. The small sample does not guarantee a future speedup; the site’s midnight-to-arrival clock also includes beacon delivery and submission.

An opt-in [CUDA negation-quotient ECDLP-80 solve](docs/benchmarks/cuda-negation-2026-12-13/audited-result.json) completed the signed December 13 target in 3,849.593 s across three checkpointed processes. It passed the published verifier and an independent ECDSA audit. BN-96 was searching on the same GPU throughout, and this was one long random collision search. It is not a matched speed comparison with the faster L2 results in the table.

The [December 13 live sprint](docs/benchmarks/record-sprint-2026-12-13/audited-results.json) solved five original signed targets on the RTX 4090. Local proof-ready times were 269–299 ms, including fresh-beacon delivery. All five proofs passed native and independent verification and were accepted by the site as [#3238](https://ecdlp.live/proof/3238)–[#3242](https://ecdlp.live/proof/3242) after the sprint; none set an all-time record. The site receipt times include the delay before manual submission and are distinct from local proof-ready times.

The [December 14 live sprint](docs/benchmarks/record-sprint-2026-12-14/audited-results.json) solved and directly submitted six original signed targets: ECDLP-36/52/64 and SS-36/52/68. All six proofs passed the released client, an independent ECDSA audit and site verification. Local proof-ready times were 300–345 ms after the signed beacon; the site's separate midnight-to-arrival times were 328–597 ms. A seventh [live ECDLP-80 proof](https://ecdlp.live/proof/3304) used tagged v0.7.22, with 344.075 s public preparation and 56.979 s signed-beacon-to-proof online time. The site accepted it at 1,302.529 s after midnight. None displaced the all-time records or their credited holders in the table above.

A later [SS-128 CPU solve](docs/benchmarks/ss128-nfs-2026-12-14/audited-result.json) used certified native NFS factor-base logs and a smooth-lift target search. Its signed proof took 287.416 s for the target run, including precomputation replay; the earlier relation, matrix and log construction took additional unmeasured time. The tagged v0.7.31 verifier and an independent ECDSA audit passed, and the site accepted [proof #3314](https://ecdlp.live/proof/3314). The site's separate midnight-to-arrival time was 79,448.464 s. This first successful target was not an all-time record.

The [December 15 live sprint](docs/benchmarks/record-sprint-2026-12-15/audited-results.json) prepared five CUDA challenges before midnight and directly submitted all five signed proofs: ECDLP-36/52 and SS-36/52/68. The released v0.7.31 verifier, an independent ECDSA audit and site receipts agree for every proof. Local proof-ready times were 303–320 ms; the site's midnight-to-arrival times were 323–626 ms. The verified-beacon-to-durable-proof interval was 9.9–26.9 ms, versus 293.8 ms spent acquiring the signed beacon. The accepted proofs are [#3315](https://ecdlp.live/proof/3315), [#3317](https://ecdlp.live/proof/3317), [#3322](https://ecdlp.live/proof/3322), [#3325](https://ecdlp.live/proof/3325) and [#3330](https://ecdlp.live/proof/3330). The extra signed site feed in v0.7.34 has not yet been measured at midnight.

The [December 16 workstation run](docs/benchmarks/daily-2026-12-16/README.md) submitted eight original signed solves: ECDLP-36/52/64/80 and SS-36/52/68/128. All eight archived proofs passed native and independent audits and match their site receipts. The six prearmed CUDA sprint proofs were locally ready 281–359 ms after the signed beacon. The later CUDA ECDLP-80 and CPU SS-128 native target-run timers were 1,340.507 s and 1,052.099 s; their site clocks include separate preparation and submission delay.

The [December 17 workstation run](docs/benchmarks/daily-2026-12-17/README.md) first submitted eight independently audited original signed proofs. ECDLP-80 used the verified 75%-filled CUDA table and took 2.258 s of native compute on this one target; SS-128 used preloaded certified CPU field logs and took 74.457 s after the beacon. The two 36-bit CUDA jobs overflowed their distinguished-point buffers, so released CPU `auto` recovered and submitted those targets. Their 136–137 s site clocks include the recovery delay; future daily profiles use CPU `auto` for both. The same runner later completed and submitted [BN-96 #3511](https://ecdlp.live/proof/3511) after 45,570.486 s of cubic-orbit CUDA compute, bringing the day's accepted proofs to nine. ECDLP-96 started afterward.

The [December 18 workstation run](docs/benchmarks/daily-2026-12-18/README.md) directly submitted eight more original signed targets: ECDLP-36/52/64/80 and SS-36/52/68/128. Six prearmed CUDA sprint proofs were locally ready 262–301 ms after beacon read; their site clocks were 295–559 ms. The ECDLP-80 prepared CUDA search took 74.782 s of native compute on this target, while the SS-128 certified-log CPU target run took 15.762 s. Both site clocks include separate start and submission delay. All eight archived proofs pass native and independent audits and match their site receipts; none displaced an all-time record.

An opt-in [75%-filled ECDLP-80 CUDA table](docs/benchmarks/daily-2026-12-16/ecdlp-80-precomputed-fill75.json) completed the signed December 16 target in 310.295 s after a 29.901 s cache reload; a default 50%-filled run took 943.019 s. Tagged v0.7.45 [rebuilt and verified a new 75%-filled cache](docs/benchmarks/daily-2026-12-16/ecdlp-80-precomputed-fill75-v0.7.45.json) and solved that same target in 310.151 s after a 40.790 s cache load. On a [second signed target](docs/benchmarks/ecdlp80-fill-pair-2026-12-16/audited-results.json), the same released binary took 215.450 s online with 75% fill and 188.554 s with 50% fill. Every proof passed native and independent checks. The two targets favor opposite fill levels, so these random-collision runs do not establish a dependable speed ranking.

The [persistent daily runner](docs/benchmarks/daily-extra-2026-12-15/audited-results.json) added two verified CUDA rho solves from the same round: [ECDLP-64 #3351](https://ecdlp.live/proof/3351) and [ECDLP-80 #3353](https://ecdlp.live/proof/3353). Native solve timers were 2.849 s and 189.413 s; the later site midnight-to-arrival times were 172.540 s and 456.696 s. These are additional single-target results, not matched comparisons with the prepared sprint.

A second [SS-128 CPU solve](docs/benchmarks/ss128-nfs-2026-12-15/audited-result.json) reused the certified logs on the December 15 signed target. Its native target-run timer was 2740.482 s, versus 3643.381 s from midnight to site arrival; the earlier log-building campaign is excluded. The proof passed the released verifier and independent ECDSA audit, and the site accepted [#3357](https://ecdlp.live/proof/3357). A third [signed December 13 target](docs/benchmarks/ss128-nfs-2026-12-13/audited-result.json) finished in 1824.639 s with tagged v0.7.35 and was accepted after the round as [#3367](https://ecdlp.live/proof/3367). All three runs exclude the earlier log-building work; they do not establish a general descent route or a representative latency.

An experimental [certified generator cache](docs/benchmarks/ss128-cache-only-2026-12-15/audited-result.json) completed the same signed December 13 target in 876.439 s after the generator was saved on a separate December 14 solve. The uncached December 13 run took 1824.639 s; the cached run used zero generator trials and similar target trials. An offline daily run with both answers cached still took 200.483 s for certified-log replay and proof creation. These are individual repeated-target results, excluding the earlier precomputation, and do not predict a daily solve time.

An opt-in [pre-beacon validation](docs/benchmarks/ss128-preload-2026-12-15/audited-result.json) moved 195.858 s of certified SS-128 replay before reading the archived signed December 14 beacon. The same fully cached target then took 1.647 s after beacon delivery, versus 198.417 s total wall time. The released verifier and independent audit passed. This is one repeated historical target, not a live midnight result or a reduction in total CPU work.

A [six-run SS-128 CPU thread sweep](docs/benchmarks/ss128-threads-2026-12-15/audited-results.json) replayed those certified logs and completed the same signed historical target at 8, 12, 16, 20, 24 and 32 threads on the RTX workstation. Complete wall times were 199.007 s, 177.974 s, 164.012 s, 166.007 s, 172.023 s, 178.105 s, respectively; every proof passed native and independent ECDSA checks. The next live preloader uses the fastest observed 16-thread setting, though its margin over 20 threads is only 1.995 s in this sample. This is one repeated target, excluding earlier log construction, rather than a representative daily solve-time distribution.

A [separate fresh-target SS-128 comparison](docs/benchmarks/ss128-fresh-target-2026-12-15/audited-results.json) used independent generator-only forests on the signed December 15 target. At 16 and 20 CPU threads, complete process times were 472.251 s and 529.533 s; both proofs passed native and independent checks. Their target searches needed 980,480 and 1,176,144 trials, so this one pair does not isolate a throughput difference. These retrospective proofs were not resubmitted.

An [eight-node SS-128 recursive-descent pilot](docs/benchmarks/ss128-recursive-pilot-2026-12-15/audited-result.json) completed the same signed target in 546.802 s with 16 CPU threads, versus 472.251 s for the zero-node parallel baseline. It registered eight ideal jobs but produced no new certified extension; the proof passed native and independent audits. The separate 162.968 s forest preparation and earlier field-log construction are excluded. The current daily setting remains zero-node.

A [three-target SS-128 paired comparison](docs/benchmarks/ss128-batch-smoothness-2026-12-15/audited-results.json) found that batching the norm smoothness screen raised CPU candidate throughput by 2.06%, 2.45% and 2.37% on the signed December 13–15 targets. All six complete solves passed native and independent proof checks. Total solve times varied with each parallel search path; earlier certified-log construction and network submission are excluded.

## What are we trying to solve?

An elliptic curve is a mathematical system with its own rules for adding values called **points**. Pick a starting point and a whole number: that number tells you how many copies of the starting point to add together. The result is another point. Computers can calculate this efficiently using shortcuts, even when the number is very large.

The challenge is to work backward: you know the starting point and the resulting point, but the number is hidden. Recovering that number is the **elliptic-curve discrete logarithm problem**, or **ECDLP**.

The forward calculation is fast. Reversing it can require a huge amount of computation. The project offers several versions of this puzzle, using different curves and sizes, so participants can explore how difficult they are.

This tool searches for the hidden number. Instead of checking every possible number in order, it follows many paths through the curve's points and records how those paths were constructed. When two paths meet, that can give it two different ways to produce the same point. The relationship between those paths can reveal a candidate answer. The tool then checks that answer against the original puzzle.

## How the daily challenge works

Each project day starts at **midnight UTC**. UTC is a shared time standard; its date can differ from the date where you live.

The project uses publicly available random data from a service called **drand** to create that day's puzzles. That data comes with a digital signature, which lets the tool check that it is authentic. Everyone solving the same curve for the same day works on the same target.

Two labels identify your task:

- The **curve**, such as `ecdlp-36`, selects the type and size of puzzle.
- The **round** identifies the drand data used for that day. The tool normally chooses it from today's UTC date.

You also choose a **handle**: the name your submission will appear under. It does not change the puzzle. It identifies your proof and leaderboard entry. Every solve requires you to supply it; the program has no default identity.

## What counts as a solution?

Finding a number is only the search part. The program checks that the number produces the exact target point, then uses it to create a **digital signature** tied to the curve, round, and your handle.

The site can check that signature using the public target. The program saves the signature and the information needed to verify it in a **proof file**. It does not print or save the recovered number itself.

There are three separate commands:

| Command | What it does |
| --- | --- |
| `solve` | Searches for an answer, checks it, and saves a proof on your computer. |
| `verify` | Checks a saved proof, including the day's signed random data. |
| `submit` | Checks the proof again, then sends it to the public leaderboard. |

Running `solve` does **not** submit anything. You choose when to publish your proof and handle by running `submit`.

The optional [daily runner](docs/daily.md) remembers your handle and resource preferences, then attempts puzzles each midnight UTC. Automatic submission requires an explicit opt-in. The guide explains setup, progress, startup scheduling and an offline practice run. On an RTX 4090 workstation, its [nine-curve profile](docs/daily.md#run-nine-curves-on-a-windows-cuda-workstation) uses CPU `auto` for ECDLP-36 and SS-36, then CUDA for ECDLP-52/64/80, SS-52/68, ECDLP-96 and BN-96, retaining checkpoints and submitting verified proofs. The five shorter CUDA curves can optionally reuse verified public tables between days; per-curve budgets, CUDA orbit modes and distinguished-point tuning allocate time to ECDLP-96 and BN-96. An optional alternate-day order lets each long search take first priority on different UTC days. ECDLP-96 has a completed 15.038-hour workstation solve and [BN-96 has a 12.658-hour cubic-orbit solve](docs/benchmarks/bn96-2026-12-17/README.md); both are individual stochastic results. A [separate CPU daily profile](docs/daily.md#run-ss-128-with-certified-logs-on-the-cpu) can reuse certified SS-128 field logs for bounded target searches while the GPU profile runs. SS-192 and other larger fields still need substantial NFS work.

For an all-time record attempt, the [midnight record sprint](docs/record-sprint.md) waits for the next UTC day and submits every verified live proof, whether or not it beats the record. Run it on the solving workstation: it posts directly to the site from that machine. It defaults to the two 36-bit CPU curves. Optional CUDA tables prepared before midnight cover all four 36/52-bit curves; separate fixed-generator modes target `ecdlp-64` and `ss-68`. An opt-in `ecdlp-80` mode preloads a verified public cache before midnight; its 16 GiB GPU table limits which other GPU modes can run concurrently. The site's arrival timestamp determines whether an attempt sets a record.

On a Windows RTX workstation, the [recurring sprint launcher](docs/record-sprint.md#prearm-six-curves-every-day-on-the-windows-workstation) prearms the six small CUDA curves each day, obtains the signed round from the native daily runner, and saves verified proofs for its recovery path.
The [native Char3 sprint](docs/char3-qpa.md#automatic-windows-daily-submissions) can prearm Char3-163 and Char3-97 on the CPU, then submit their signed proofs directly from that workstation with durable receipts and retry recovery.

## 1. Get the program

The easiest route is a ready-made download from [GitHub Releases](https://github.com/jgajek/ecdlp-live/releases). Choose the archive for your operating system and processor, extract it, and open a terminal in the extracted folder. Release downloads cover Windows x64 (`.zip`) and Linux x64 (`.tar.gz`), with CPU and CUDA variants for each. macOS is no longer included in CI or release builds.

Version 0.7.43 adds an optional denser public table with `--table-fill-percent 75`; the default remains 50% and preserves existing v3 caches. A denser table needs a separate cache path and a public rebuild before the beacon; see the [release notes](docs/releases/v0.7.43.md). Version 0.7.42 added `cuda-prepare-table`, and version 0.7.41 changed the cache format: existing v2 files still need a one-time rebuild before a prepared daily run.

Starting with v0.5.1, the executable is **`ecdlp`** (`ecdlp.exe` on Windows). Releases through v0.4.0 use `ecdlp-participant`; rename that extracted file to `ecdlp` (keeping `.exe` on Windows) to follow these examples.

The examples below use **PowerShell on Windows**. First check that the program starts:

```powershell
./ecdlp.exe --version
```

On Linux, use `./ecdlp` instead of `./ecdlp.exe` in the commands below.

If you prefer to build from source, install [Rust](https://rustup.rs/) and Git, then run:

```sh
git clone https://github.com/jgajek/ecdlp-live.git
cd ecdlp-live
cargo build --release --locked
```

For a source build, replace the executable path in the examples with `./target/release/ecdlp.exe` on Windows or `./target/release/ecdlp` on Linux. Windows source builds also need the Visual Studio C++ build tools and Windows SDK. More build details are in the [technical guide](docs/technical.md#build).

## 2. Start with a small puzzle

Begin with `ecdlp-36`. It is small enough to try the complete process before committing to a longer search.

Replace `YOUR_HANDLE` with your own name. Handles must be 1–15 characters, using only ASCII letters, digits, and underscores.

```powershell
./ecdlp.exe solve --curve ecdlp-36 --handle YOUR_HANDLE
```

The program downloads and verifies today's signed random data, constructs the puzzle, and starts searching. When it succeeds, it checks the recovered answer, creates the signature, verifies the proof, and prints the path of the saved file.

Proofs normally go into `proofs/` under the folder from which you ran the command. Their filenames identify the curve, round, and handle. Keep that file: you can verify or submit it later without repeating the search.

The program refuses to overwrite an existing proof. If a proof for that combination already exists, verify it or choose a different output filename with `--out`.

## 3. Verify and submit your proof

Use the actual file path printed by `solve` in place of `PROOF_FILE.json`:

```powershell
./ecdlp.exe verify proofs/PROOF_FILE.json
./ecdlp.exe submit proofs/PROOF_FILE.json
```

`verify` confirms that the saved proof is valid. `submit` repeats those checks and sends the proof to ecdlp.live. An accepted response means the site recorded it; your handle and submission become public.

If a submission times out, the site might have received it even though your computer did not receive the response. Check the leaderboard before retrying. Keep the same saved proof rather than starting another solve. See the [submission reference](docs/technical.md#solve-verify-and-submit) for error details.

## 4. Choose what to try next

The current source adds the December 23 `bn-160` challenge, bringing the catalog to 47. Its native CPU protocol and generic rho path are implemented; an 80-bit search remains far beyond a practical workstation run. Version 0.7.63 added the December 19 `char3-97` and `char3-163` challenges to the previous 44-curve catalog. Earlier releases covered 42 (v0.7.46), 40 (v0.7.17), 34 (v0.7.3), and 22 (v0.7.0) curves. Being able to attempt a challenge does not mean your computer can finish it in a useful amount of time. The [solver catalog](docs/solvers.md#current-curve-catalog) lists the available routes and their limits.

| Challenge | A useful starting expectation |
| --- | --- |
| `ecdlp-36`, `ss-36` | Small puzzles for learning the workflow. |
| `ecdlp-52`, `ss-52` | Good next steps after your first successful submission. |
| `ecdlp-64` | More work; measure performance on your machine. |
| `ecdlp-80` | A workstation CPU solve took 4,399.556 s with word-seeded-negation; a CUDA rho solve took 250.569 s. These are individual targets, not guaranteed times. |
| `ecdlp-96` and the larger challenges | ECDLP-96 has one complete CUDA solve after resumed checkpoint sessions; larger challenges remain experimental and may be far beyond a practical local run. |

### Which algorithms are ready?

The same challenge can have several search methods. **Solved** below means at least
one original signed daily target produced a saved proof that passed native and
independent checks on the RTX workstation. It does not mean every curve in that
row has been solved. **Implemented** means the method runs and has correctness
tests, but it has no complete workstation solve record for some or all listed
curves. **Partial** means building blocks exist, but the end-to-end attack is
unfinished. `—` means that method is not available on that processor. `ECDLP`
and `SS` refer to the corresponding curve names, such as `ecdlp-52` and `ss-52`.

| Algorithm (command) | Applicable curves | CPU state | CUDA state |
| --- | --- | --- | --- |
| Small-curve Pollard rho (`solve`, default) | ECDLP-36/52/64; SS-36/52 | **Solved:** all five. | — |
| Specialized word Pollard rho (`solve`, default) | ECDLP-80/96 | **Solved:** ECDLP-80 on original signed workstation targets; no ECDLP-96 CPU proof. | — |
| Fixed-width, batched curve rho (`--backend native`; default for many larger curves) | 42 prime-field curves; excludes BN-160, FourQ, RFC 6509 and Char3-97/163 | **Solved:** five small curves and SS-68; larger curves are implemented but mostly lack complete proofs. Negation and verified six-point symmetry are optional where applicable. | — |
| General-purpose curve rho (`--backend generic`) | All 47 curves, including BN-160, RFC 6509 and Char3-97/163 | **Implemented:** correctness-tested fallback; no complete BN-160 or characteristic-three **generic-rho** workstation solve. BN-160 has an 80-bit generic rho work factor; Char3-97/163 have 151/259-bit subgroups. | — |
| Characteristic-three reduced Tate pairing (internal Rust path) | Char3-97/163 | **Partial:** exact pairing and GF(3^(6m)) tower pass bilinearity, subgroup, arithmetic, and signed-target tests; this Rust-only path lacks a finite-field logarithm solver. The optional native QPA row below completes the solve route. | — |
| Native characteristic-three QPA (`--field-logs` with optional `char3-qpa` feature) | Char3-97/163 | **Solved (released in v0.7.94):** both original signed December 24 targets; reusable native factor bases and generator logs, independent proof checks, and [accepted site proofs #3935 and #3936](docs/validation-char3-qpa-2026-12-24/README.md). | — |
| Specialized-prime batched rho (`--backend crandall`) | ECDLP-36/52/64/80/96; SS-36/52 | **Solved:** five small curves; ECDLP-80/96 lack a complete proof with this route. | — |
| Word-sized rho with point negation (`--backend word-negation`) | ECDLP-80/96 | **Solved:** two original ECDLP-80 targets, including a same-target comparison with `word-seeded-negation`; ECDLP-96 unmeasured. | — |
| Seed replay instead of per-step coefficients (`--backend word-seeded`) | ECDLP-80/96 | **Solved:** ECDLP-80 once, with [accepted site proof #3215](https://ecdlp.live/proof/3215); ECDLP-96 unmeasured. | — |
| Seed replay with point negation (`--backend word-seeded-negation`) | ECDLP-80/96 | **Solved (development):** multiple original signed ECDLP-80 targets, including a [matched released-control comparison](docs/benchmarks/cpu80-unbalanced-2026-12-20/README.md); ECDLP-96 unmeasured. | — |
| Six-point cubic/negation quotient rho (`--backend native --orbit endomorphism`; opt-in `--backend cuda --cuda-cubic-orbit`) | secp256k1, secp144k1, BN-96/128/254, BLS12-184/256/381, BLS24-509 on CPU; BN-96 on CUDA | **Implemented:** verified quotient arithmetic and collision recovery; no BN-96 CPU solve. | **Solved:** one original signed BN-96 target on the RTX 4090, [accepted as #3511](https://ecdlp.live/proof/3511) after 12.658 hours of native compute. |
| Two-point negation quotient rho (`--backend cuda --cuda-negation-orbit`) | ECDLP-64/80/96 | — | **Solved (development):** v2 parity walk on two signed ECDLP-64 targets; historical v1 ECDLP-80 solve. ECDLP-96 and v2 ECDLP-80 remain unmeasured. |
| Reduced Tate pairing, then rho in Fp² (`--backend mov`; default for fresh SS-68 CPU runs) | SS-36/52/68/128/192/224/256/320/384/512/512-Trapdoor | **Solved:** SS-36/52/68; larger SS curves remain without a complete workstation proof. Existing SS-68 native checkpoints continue through the native route. | — |
| FourQ negation-aware batched GF(p²) rho (default) | FourQ | **Implemented:** correctness-tested; no complete signed solve. | — |
| Native sieve and certified smooth-lift components (`sieve`; `solve --field-logs`) | SS-36/52/128/192/256; polynomial, ordinary factor-base and Schirokauer-map setup also SS-68/224/320/384/512 | **Partial:** multiple signed SS-128 solves with reused certified logs; SS-320/384/512 process bounded relation grids with five-limb norms but lack smooth-row and full-log validation; general individual descent and remaining large-curve recovery unfinished. | — |
| Tate/ate reduction to Fp⁴ (`sieve mnt4-pairing`) | MNT4-126 | **Partial:** certified reduction; field logarithm/TNFS search unfinished. | — |
| Full-point Pollard rho, L2 kernel (`--backend cuda`, default kernel) | ECDLP-36/52/64/80/96; SS-36/52/68; BN-96 | — | **Solved:** five ECDLP curves plus SS-36/52/68; BN-96 has no completed proof in this record. Opposite-point collision recovery runs on the host. |
| Cooperative four-lane L2 inversion (`ECDLP_CUDA_BLOCK_INV=1`) | All nine L2 CUDA curves | — | **Opt-in; solved:** matched signed ECDLP-64/80 targets with identical walk operations and 13.4–22.0% less compute. Device checks pass all nine curves; ECDLP-96 and BN-96 full-solve comparisons remain unmeasured. |
| Cooperative four-lane public-table inversion (`ECDLP_CUDA_PRECOMP_BLOCK_INV=1`) | ECDLP-36/52/64/80/96; SS-36/52/68 | — | **Experimental; solved:** [two same-target signed ECDLP-36 controls](docs/validation-precomp-block-inv-2026-12-25/README.md) passed native and independent audits across a shared verified cache. RTX 4090 device replay also matches independent CPU arithmetic, including ECDLP-96 and exceptional additions. Full-size build-rate and practical signed-solve comparisons remain pending. |
| Specialized P96 L2 arithmetic (`ECDLP_CUDA_P96_SPECIAL=1` with `--backend cuda`) | ECDLP-96 | — | **Experimental:** RTX 4090 device checks and independent arithmetic tests pass; no complete original signed solve or solve-time comparison yet. |
| Full-point Pollard rho, legacy kernel (`--backend cuda --gpu-kernel legacy`) | ECDLP-36/52/64/80/96; SS-36/52/68; BN-96 | — | **Implemented:** device equivalence checked for supported curves; the pre-L2 CUDA release solved ECDLP-36/52/64/80 and SS-36/52, but this explicit kernel switch has no separate archived full-solve series. |
| Baby-step/giant-step (`cuda-bsgs`) | ECDLP-36/52; SS-36/52 | — | **Solved:** all four, including prepared-table runs. |
| Fixed-generator distinguished-point search (`cuda-precomputed`) | ECDLP-36/52/64/80/96; SS-36/52/68 | — | **Solved:** seven curves, including an [independently audited ECDLP-80 signed target](docs/benchmarks/record-sprint-2026-12-14/audited-results.json). **Experimental:** ECDLP-96 has [validated partial-table recovery](docs/validation-precomp-resume-2026-12-23/README.md) and [cross-variant P96 arithmetic controls](docs/validation-p96-special-2026-12-23/README.md), but no complete prepared signed solve or online performance result. A full ECDLP-80/96 public table needs about 16 GiB. |

The v0.7.23 `cuda-precomputed` build can save and reload the public generator table with `--table-cache PATH`. A [two-process RTX 4090 check](docs/validation-precomp-cache.json) verified signed ECDLP-36 solves before and after reload and rejected an altered cache. The [full-size ECDLP-80 check](docs/validation-precomp80-cache-2026-12-14.json) built and reloaded a 16 GiB table, then independently verified a signed proof from the fresh reload. Its 30.424-second reload is public preparation; the repeated target does not establish an independent-target speedup. Version 0.7.41 makes tables reusable across BSGS and L2 kernel edits; upgrading from a v2 table requires one rebuild. Version 0.7.42 adds `cuda-prepare-table` to build and verify a public cache without a signed target. See the [technical guide](docs/technical.md#prepared-cuda-small-curve-tables) for setup.

The [complete solve evidence and timings](docs/benchmarks.md) show which method
finished each target. The [algorithm guide](docs/solvers.md) explains the curve
arithmetic, checkpoints, and unfinished NFS/TNFS work. Recognition of all 47
curves does not imply that the largest ones are practical to solve here.

The numbers in the small challenge names describe their approximate size in **bits**. More bits mean many more possibilities. With this kind of search, adding two bits roughly doubles the expected work, even before differences between curves and implementations are considered.

Search time also depends on hardware, cooling, and chance. The [running benchmark record](docs/benchmarks.md) compares actual project challenges with verified proofs and retains the exact build and machine details. Past solve times cannot predict exactly when two useful search paths will meet. A run taking longer than average is not by itself a sign that something is wrong.

Version 0.6.0 adds `eccp-109`, `ss-192`, `ss-256`, and `mnt4-126`. All four have native CPU search; the two new supersingular curves also support the explicit MOV method. These larger puzzles are experimental targets. Use v0.6.0 or later for these additions.

Current releases also include `curve125`, `eccp-131`, `secp144k1`, `brainpoolp256r1`, `p521`, `ed448`, `fourq`, `ss-320`, `ss-384`, `cp3-240`, `mnt6-159`, `bn-96`, `mnt6-124`, `bls12-184`, `ss-512`, `mnt4-298`, `bls12-256`, and `bls24-509`. The latest six have native CPU search, and SS-512 has a native Tate/Fp2 route. Their large field logarithms still need substantial algorithm work. None of those six has a demonstrated practical full solve on the workstation. Version 0.7.5 adds fixed-width CPU search for Ed448 and fixed-width, batched extension-field arithmetic with negation-aware search for FourQ. See the [current curve support](docs/solvers.md#current-curve-catalog).

List the supported challenges with:

```powershell
./ecdlp.exe curves
```

The full [challenge and implementation reference](docs/technical.md#supported-challenges) explains which search methods are available and their limits.

## 5. Manage a longer CPU search

The CPU is your computer's general-purpose processor. The program uses all available logical CPU threads by default: it runs several search workers at once. A measured thread count can be faster than the default. On our i9-14900K workstation, use the per-curve settings in [Current benchmarks](#current-benchmarks); for example, ECDLP-52 uses 16 CPU threads:

```powershell
./ecdlp.exe solve --curve ecdlp-52 --handle YOUR_HANDLE --threads 16
```

For example, this attempts the 80-bit challenge with four CPU threads and a one-hour budget. The budget is in seconds:

```powershell
./ecdlp.exe solve --curve ecdlp-80 --handle YOUR_HANDLE --threads 4 --max-seconds 3600
```

For ECDLP-80 and ECDLP-96, `--backend word-negation` selects an experimental CPU search that treats a point and its negative as one search location. It keeps a separate checkpoint from the normal search. Two original ECDLP-80 signed solves are documented in [Current benchmarks](#current-benchmarks), including [one on the same target](docs/benchmarks/cpu80-word-negation-matched-2026-12-12/audited-result.json) as `word-seeded-negation`; more matched targets are needed before changing the default. The [technical guide](docs/technical.md#ecdlp-80) explains the method.

`--backend word-seeded` is another experimental 80/96-bit CPU option. It records each walk's starting point and reconstructs the arithmetic needed for a proof only when two walks meet. This avoids updating two large coefficients on every search step. It has its own checkpoint and [one verified, submitted ECDLP-80 solve](docs/benchmarks/cpu80-seeded-2026-12-12/audited-result.json); matched multi-target comparisons are still needed before it can replace the default.

Development builds also offer `--backend word-seeded-negation`. It combines seed replay with the point-negation search space and deterministically escapes short cycles. It uses a separate checkpoint. [One complete, independently checked signed ECDLP-80 solve](docs/benchmarks/cpu80-seeded-negation-2026-12-12/audited-result.json) took 4,399.556 s on the same target as the 10,926.990 s `word-seeded` result. This is one random-walk outcome; more matched solves are needed before changing the default.

Keep the computer awake while it searches. Heavy computation can keep its fans running and reduce its responsiveness.

Longer searches save **checkpoints**: files containing useful search progress. A checkpoint is different from a proof. It lets a search continue; it does not establish that you have solved the puzzle.

The default CPU searches for all except the five smallest challenges save checkpoints every five minutes and when their time budget ends. The general-purpose reference search (`--backend generic`) and the CUDA search also support checkpoints. The fast default methods for the five smaller challenges do not support checkpoints or a time budget. If you need a bounded small-curve attempt, select `--backend native`.

When a budget ends without a solution, the program reports that it stopped and where it saved progress. This is not a completed proof. Setup, finishing the current calculations, and saving progress can make a run exceed its stated time budget. Repeat the command for the **same day** to continue. If UTC midnight has passed, add the original date, for example `--date 2026-12-06`, so you resume that day's puzzle rather than start the new one.

Only some search progress is saved; active paths restart when you resume. An abrupt stop can lose work since the last checkpoint. Do not run two processes against the same checkpoint. CPU and GPU checkpoint files are separate and cannot be exchanged. The [checkpoint reference](docs/technical.md#all-curve-backends) explains the limits and recovery details.

## 6. Try an NVIDIA GPU

A GPU is a processor designed to perform many calculations at once. **CUDA** is NVIDIA's system for running this kind of work on its GPUs. The v0.7.32 CUDA build supports `ecdlp-36`, `ecdlp-52`, `ecdlp-64`, `ecdlp-80`, `ecdlp-96`, `ss-36`, `ss-52`, `ss-68`, and `bn-96`. SS-68 passed RTX 4090 hardware validation, completed a [signed rho solve accepted as #3251](https://ecdlp.live/proof/3251), and has an [audited prepared-table solve](docs/benchmarks/ss68-2026-12-13/prepared-audited-result.json).

Version 0.7.11 also supports `bn-96` through the same GPU search engine, daily runner and cluster. It passed [RTX 4090 correctness checks](docs/validation-bn96-cuda.json). The opt-in cubic-orbit route later completed an [original signed BN-96 solve](docs/benchmarks/bn96-2026-12-17/README.md); the default full-point BN-96 route still has no separate complete workstation solve.

The opt-in `--cuda-cubic-orbit` BN-96 walk canonicalizes every step across the curve's verified six-point symmetry and keeps a separate checkpoint. An earlier version stopped producing distinguished points in a full-size run despite continuing to count GPU operations; the repaired walk adds cycle detection. The published v0.7.45 build completed the [original signed December 17 target](docs/benchmarks/bn96-2026-12-17/README.md) in 45,570.486 s of CUDA compute at 3.064 billion proof-normalized operations/s and submitted it as [#3511](https://ecdlp.live/proof/3511). This one solve establishes correctness on a full-sized target; a matched end-to-end speed comparison with full-point rho remains unmeasured.

The opt-in `--cuda-negation-orbit` mode for ECDLP-64/80/96 treats each point and its negative as one search location. It tracks the sign of each GPU walk, checks for short cycles, and saves checkpoints separately from the normal CUDA walk. The v2 parity walk chooses the representative with one bit of its Montgomery y-coordinate; its checkpoint schema rejects old v1 walk state. The RTX 4090 hardware check compares its states and outputs with the CPU reference. Original signed [ECDLP-64](docs/validation/cuda-negation64-2026-12-17/README.md) and [ECDLP-80](docs/benchmarks/cuda-negation-2026-12-13/audited-result.json) v1 solves passed independent verification. [Matched ECDLP-64 solves](docs/benchmarks/cuda-negation-parity-2026-12-19/README.md) show a small v2 kernel-rate gain, while ECDLP-80/96 v2 speed remains unmeasured; normal L2 remains the default.

You need a CUDA-enabled build of this program, a compatible NVIDIA GPU and driver, and CUDA 12.x NVRTC runtime libraries. CUDA Toolkit 12.x supplies them; the [NVIDIA setup guide](docs/technical.md#nvidia-cuda-development) also describes the smaller runtime-only option. An ordinary CPU download does not gain GPU support just because an NVIDIA card is installed.

**CUDA support is still experimental.** The v0.7.10 build passed hardware checks and completed two independently verified original ECDLP-80 solves on an RTX 4090. The tagged v0.7.13 build completed an independently audited original ECDLP-96 solve at 48 bits of effective security; the [benchmark record](docs/benchmarks.md#48-bit-cuda-checkpointed-solve) explains its checkpointed timing. Development BSGS and fixed-generator builds add audited prepared-table results. Multi-GPU and cluster GPU throughput remain unvalidated.

With the CUDA build and runtime libraries available, start with its hardware check:

```powershell
./ecdlp.exe cuda-check --device 0
```

`--device 0` selects the first NVIDIA device. If the checks pass, measure a short test run:

```powershell
./ecdlp.exe bench-cuda --curve ecdlp-80 --seconds 30 --device 0
```

This is a hardware diagnostic on a test puzzle, not a complete daily-curve benchmark or a submission. The included `scripts/test-cuda.ps1` runs hardware checks and complete signed daily-curve solves; instructions are in the setup guide.

To select the GPU for an actual search, add `--backend cuda`:

```powershell
./ecdlp.exe solve --backend cuda --curve ecdlp-80 --handle YOUR_HANDLE --device 0 --max-seconds 3600
```

Without that option, the program uses the CPU. A GPU error stops the CUDA attempt rather than silently switching to CPU. Any recovered answer still goes through CPU verification before a proof is saved. Submission remains a separate `submit` command.

## 7. Combine several GPUs or computers

Password enrollment and automatic work assignment are included starting with v0.5.1. Download the same release on the coordinator and every worker: choose the CPU archive for the coordinator and the CUDA archive for GPU workers.

A **cluster** lets several GPUs search the same puzzle together. One computer acts as the **coordinator**: it assigns work, collects useful points, looks for matching paths, and saves verified proofs. Other computers are **workers**. The coordinator can use the ordinary CPU build; workers need the CUDA build and NVIDIA setup described above.

On the coordinator, use an address that workers can reach:

```powershell
./ecdlp.exe cluster init --handle YOUR_HANDLE --host 192.168.1.10
./ecdlp.exe cluster start
```

Setup chooses today's UTC `ecdlp-80` puzzle and generates a password in `cluster/join-password.txt`. Share that password privately with your workers. Allow TCP ports **7638** (authenticated work) and **7639** (password enrollment) through the coordinator's firewall on your intended network.

Each worker downloads and extracts the CUDA client, opens a terminal there, and runs:

```powershell
./ecdlp.exe cluster join --connect 192.168.1.10:7639
```

Enter the password at the hidden prompt. Joining saves a private worker identity locally and immediately starts checking in for work, normally every two seconds. Workers make outbound connections to the coordinator; they need no inbound firewall ports. There are no credential folders or job IDs to copy. For two GPUs, add `--devices 0,1`. After a stop or restart, run `cluster start` from the same folder to resume. The worker does not save the join password.

Workers keep checking in after a solve and pick up a new assignment automatically. On the coordinator, use these commands to choose today's puzzle or pause new computation:

```powershell
./ecdlp.exe cluster assign --curve ecdlp-64
./ecdlp.exe cluster assign --pause
```

`cluster check` shows the current assignment and progress. Stop with Ctrl+C. Workers reconnect after temporary connection failures, and saved batches can be retried without counting them twice. The coordinator retains previous jobs so a worker can still deliver pending results after the assignment changes. Keep the coordinator's cluster directory and each worker's saved identity and state. Some unfinished calculations can be lost after an abrupt stop.

The first proof appears at `cluster/job/proof.json`; later assignments save proofs under `cluster/jobs/JOB_ID/`. Run `verify` and `submit` explicitly when ready. Cluster commands never submit automatically. New assignments inherit the handle chosen at setup.

Cluster support shares the CUDA curve list above. Process tests exercise enrollment, shared solves, assignment changes and crash recovery using the CPU diagnostic backend; real NVIDIA and multi-machine performance still need validation. The [cluster guide](docs/cluster.md) covers passwords, offline practice, recovery, saved settings and manual deployment.

## Credits and provenance

This participant uses [grittygrease's ecdlp.live project](https://github.com/grittygrease/ecdlp.live) for the curve catalog and cryptographic core. The beacon verifier also adapts code from that project. The [technical guide](docs/technical.md#upstream-and-provenance) identifies the pinned upstream revisions and explains which code comes from upstream.

[Gunnar Evermann](https://github.com/gevermann) authored the original [beacon retry](https://github.com/jgajek/ecdlp-live/pull/82), [bounded record fetch](https://github.com/jgajek/ecdlp-live/pull/84), [CUDA checkpoint recovery](https://github.com/jgajek/ecdlp-live/pull/83), and [native Brent cycle detection](https://github.com/jgajek/ecdlp-live/pull/86) contributions. His original commits retain their authorship in Git history; the [v0.7.17 release notes](docs/releases/v0.7.17.md) describe their integration. Future outside contributions should likewise retain their authorship and be credited in the relevant documentation.

## Where to go from here

For an older day's puzzle or a run without network access, see [offline and historical solves](docs/technical.md#offline-and-historical-solves). Those runs require a complete, signed copy of the day's random data; an example is included in the repository and release archives.

For implementation details, tuning, benchmarks, validation coverage, release maintenance, and source provenance, see the [technical guide](docs/technical.md).

The [solver guide](docs/solvers.md) explains which search methods apply to each curve. All searches run natively. Larger curves have a fixed-width CPU engine; supersingular curves also support a method that moves the puzzle into another mathematical system and uses a collision search there. An experimental [sieve pipeline](docs/sieve.md) can instead use certified precomputed field logarithms for small smooth targets. It has recovered a known SS-36 answer, but complete NFS/TNFS algorithms and practical solutions to the largest challenges remain unfinished.

For sieve development, the client can divide a search into non-overlapping parts for CPU workers, save each part's progress, and combine the checked results. The [collection walkthrough](docs/sieve.md#parallel-physical-grid-batches) covers setup, resume, status and verification. An optional [special-q mode](docs/sieve.md#fitting-special-q-root-strips) fits each search to the supported coordinate limits before starting work.

Development builds can try both number-field sides of an existing logarithm database. A [reusable descent workspace](docs/sieve.md#use-recursive-descent-from-a-field-or-curve-target) resolves missing pieces as a target search needs them and saves checked work and completed answers, so repeated requests can skip the search. Practical solvers for the larger supersingular curves remain unfinished.

See the [v0.7.39 release notes](docs/releases/v0.7.39.md) for the SS-128 CPU screening improvement, the [v0.7.38 notes](docs/releases/v0.7.38.md) for accepted-proof reconciliation, and the [v0.7.37 notes](docs/releases/v0.7.37.md) for SS-128 pre-beacon loading. NVIDIA workstation users can follow the [packaged CUDA test walkthrough](docs/technical.md#nvidia-cuda-development) to check their hardware and collect results without submitting anything.
