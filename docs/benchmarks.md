# Running actual-curve solve benchmark record

This is the running record of **actual ecdlp.live challenges solved on our machines**. The RTX 4090 workstation is the current solve and benchmark machine; earlier laptop experiments remain as historical comparisons. Update this record when a solver changes, retaining the dated evidence in version control.

The current reference is a Windows 11 x64 workstation with an Intel Core i9-14900K (32 logical CPUs) and one RTX 4090. Its [CPU thread sweep](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md) contains 99 fully verified signed daily solves. The separate [RTX 4090 CUDA record](benchmarks-2026-12-11-v0.7.9-cuda.md) contains six verified CUDA daily solves, including ECDLP-80. The earlier laptop reference is an Intel Core Ultra 7 155H with 22 logical CPUs.

## What earns a timing

Each measured case starts a fresh client process and an empty working directory. The client receives a signed beacon for an actual project day, derives that day's public target, searches for the unknown scalar, checks it against the original curve and writes a participant proof. It uses the explicit test handle `CPU_BENCH` and never submits.

The primary time is the process wall time, including beacon checks, target derivation, solver setup, search, signing and proof output. After the timer stops, the native verifier checks the beacon, target and signature again, and independent Python integer arithmetic checks curve/subgroup membership and ECDSA. Both must pass before the solve enters the table. The separate verification time and exact client hash are retained in the raw record.

Every method sees the same listed daily targets. Case order reverses on alternating days to reduce order effects. A median is shown only when that method finishes every scheduled challenge. An incomplete search is recorded as incomplete and supplies **no solve-time measurement**. Kernels, operation rates, synthetic targets and extrapolated completion times do not enter this record.

The sample covers a small number of actual daily challenges. Random-walk luck, thread scheduling, power limits and thermal conditions affect results. The lowest observed median identifies the leader for this sample; it does not establish a universal fastest algorithm. Runtime metadata is not authenticated by the mathematical proof.

## Current workstation settings

The three-day workstation CPU sweep found `auto` with 4 threads suitable for `ecdlp-36` and `ss-36`, 16 for `ecdlp-52`, and 12 for `ss-52` and `ecdlp-64`. The complete-solve medians are 0.033 s, 0.033 s, 0.368 s, 0.357 s and 15.802 s, respectively. The 36-bit differences between worker counts are only a few milliseconds. The separate one-day ECDLP-80 CUDA solve took 301.138 s with 32,768 GPU threads. The [CPU](benchmarks-2026-12-11-v0.7.9-workstation-cpu.md) and [CUDA](benchmarks-2026-12-11-v0.7.9-cuda.md) records retain every measured setting, proof and caveat.

No complete within-hour workstation solve is recorded for ECDLP-96, BN-96, SS-128 or larger curves. Those curves have no current workstation solve-time measurement. The older laptop experiments below remain valuable algorithm evidence but are not the reference for new solves.

## Historical laptop matched comparisons

<!-- actual-solves:start -->

Snapshot: **2026-12-09**, `ecdlp 0.7.1`, **Intel(R) Core(TM) Ultra 7 155H**, 22 CPU workers.

Actual project dates: 2026-12-06, 2026-12-07, 2026-12-08; 1 fresh run per date/method. Budget 180 s plus 10 s process grace. No submissions.

Client SHA-256: `2ba2e83f0e25adcf235b8dbb15c10fa481b0c288ba29f5b9142ef7a04e4b3c5e`. [Raw measurements and signed proof paths](benchmarks/cpu-2026-12-09-v0.7.1-release/results.json).

Conditions: Windows 11 x64 laptop, Intel Core Ultra 7 155H, 22 workers. Published v0.7.1 CPU archive with SHA256SUMS verified. No other solver/compiler jobs. Fresh process and empty scratch directory per daily challenge. CPU power, thermals, background OS activity and caches uncontrolled. Actual solves only; no submissions.

| Curve | Lowest complete median in this sample | Time | Comparison coverage |
|---|---|---:|---|
| `ecdlp-36` | `auto` | 0.048 s | All scheduled methods finished |
| `ecdlp-52` | `auto` | 0.224 s | All scheduled methods finished |
| `ecdlp-64` | `auto` | 15.958 s | All scheduled methods finished |
| `ss-36` | `auto` | 0.040 s | All scheduled methods finished |
| `ss-52` | `auto` | 0.341 s | All scheduled methods finished |

The leading method is selected only from methods that finished every listed challenge. When another method is incomplete, an overall winner is unproven. Results do not establish a winner beyond these rounds or outside the listed methods.

| Curve | Method | Verified actual solves | Median complete wall time |
|---|---|---:|---:|
| `ecdlp-36` | `auto` | 3/3 | 0.048 s |
| `ecdlp-36` | `native` | 3/3 | 0.519 s |
| `ecdlp-36` | `native-none` | 3/3 | 0.544 s |
| `ecdlp-36` | `crandall` | 3/3 | 0.424 s |
| `ecdlp-36` | `crandall-none` | 3/3 | 0.576 s |
| `ecdlp-52` | `auto` | 3/3 | 0.224 s |
| `ecdlp-52` | `native` | 3/3 | 1.206 s |
| `ecdlp-52` | `native-none` | 3/3 | 1.208 s |
| `ecdlp-52` | `crandall` | 3/3 | 1.603 s |
| `ecdlp-52` | `crandall-none` | 3/3 | 2.657 s |
| `ecdlp-64` | `auto` | 3/3 | 15.958 s |
| `ecdlp-64` | `native` | 3/3 | 36.434 s |
| `ecdlp-64` | `native-none` | 3/3 | 34.437 s |
| `ecdlp-64` | `crandall` | 3/3 | 46.274 s |
| `ecdlp-64` | `crandall-none` | 3/3 | 39.311 s |
| `ss-36` | `auto` | 3/3 | 0.040 s |
| `ss-36` | `native` | 3/3 | 0.574 s |
| `ss-36` | `native-none` | 3/3 | 0.409 s |
| `ss-36` | `crandall` | 3/3 | 0.442 s |
| `ss-36` | `crandall-none` | 3/3 | 0.436 s |
| `ss-52` | `auto` | 3/3 | 0.341 s |
| `ss-52` | `native` | 3/3 | 2.282 s |
| `ss-52` | `native-none` | 3/3 | 0.670 s |
| `ss-52` | `crandall` | 3/3 | 2.030 s |
| `ss-52` | `crandall-none` | 3/3 | 2.230 s |

Medians require every scheduled challenge for that method to finish and verify. An unfinished run contributes no solve time. These are observed results on the listed rounds, not a guaranteed winner on another daily target.

<!-- actual-solves:end -->

The [December 9 UTC v0.7.2 daily snapshot](benchmarks-2026-12-09-v0.7.2.md) adds five fresh `auto` solves of ECDLP-36/52/64 and SS-36/52, each with a published signed proof and both verification paths. It uses one target and one method per curve, so the matched three-day rankings above remain the current comparison evidence.

The [December 10 UTC v0.7.3 daily snapshot](benchmarks-2026-12-10-v0.7.3.md) adds five more original daily-curve `auto` solves of the same practical curves, each with a published signed proof and both verification paths. This is one new target per curve and does not change the three-day method ranking or establish a speedup for the new experimental word-negation mode.

The [December 10 UTC v0.7.4 daily snapshot](benchmarks-2026-12-10-v0.7.4.md) solves the same five original targets with the tagged v0.7.4 source. All five proofs passed native and independent checks. One run per version is insufficient to rank the versions, so the three-day method comparison above remains the ranking evidence.

The [December 10 UTC v0.7.5 daily snapshot](benchmarks-2026-12-10-v0.7.5.md) adds five more completed original-target `auto` solves from the exact tagged source. Every proof passed both verification paths. Its single target and method per curve do not change the three-day method ranking or support a version speedup claim.

The [December 10 UTC v0.7.7 packaged CPU snapshot](benchmarks-2026-12-10-v0.7.7.md) adds five verified `auto` solves using the published Windows archive after its SHA256SUMS check. Its exact binary SHA-256 and signed proofs are retained. The same day's targets and one run per version cannot establish a v0.7.7 performance change; the three-day method ranking above remains the comparison evidence.

The [December 10 UTC v0.7.8 packaged CPU snapshot](benchmarks-2026-12-10-v0.7.8.md) adds five more verified `auto` solves from the published Windows archive, with its SHA256SUMS check, exact binary hash and signed proofs retained. The single repeated targets do not establish a v0.7.8 performance change or alter the three-day method ranking.

The [December 11 UTC v0.7.9 packaged CPU snapshot](benchmarks-2026-12-11-v0.7.9.md) adds five verified original-target `auto` solves with the tagged Windows archive, exact binary hash and signed proofs. These are single daily solves and leave the matched method ranking above unchanged.

This published v0.7.1 comparison includes the two Crandall modes introduced after v0.7.0. The automatic route for these five curves is unchanged from v0.7.0; differences between snapshots include search randomness and laptop conditions. The [earlier v0.7.1-dev snapshot](benchmarks/cpu-2026-12-08-v0.7.1-dev/results.json) preserves its separate measurements. The matched ECDLP-80 comparison below used that earlier development build.

The [v0.7.0 snapshot](benchmarks/cpu-2026-12-08-v0.7.0/results.json) retains 57 earlier verified daily solves, including MOV comparisons on SS-36/52. All of its signed proofs remain available alongside the current snapshot.

Method names have these meanings:

- `auto`: the normal CPU route selected by the client. For the five curves in the first comparison, this is the optimized small-curve solver.
- `native`: fixed-width Montgomery rho with the production negation reduction.
- `native-none`: the same native engine with orbit reduction disabled.
- `crandall` and `crandall-none`: introduced after v0.7.0 and included in v0.7.1, these combine specialized small-prime coordinate arithmetic with the native engine, with and without its negation quotient. Select these methods explicitly when using a compatible binary; they are not available in v0.7.0.
- `mov`: native Tate pairing followed by rho in the supersingular finite-field image, with its production reduction.
- `mov-none`: the MOV route with orbit reduction disabled.
- `generic`: the general arithmetic reference route, available for explicit comparisons.

For these curves the native endomorphism setting uses the two-element negation orbit. Precomputation-dependent NFS methods will enter the table after they produce complete actual-curve proofs. Their records must include the cold precomputation cost and clearly distinguish it from reuse on subsequent project days.

## Matched ECDLP-80 comparison

Both methods completed the December 8, 2026 ECDLP-80 challenge on this laptop with the same frozen v0.7.1-dev executable and 22 workers: `auto` took **2,588.166 seconds (43 m 8 s)** and `crandall` took **17,961.761 seconds (4 h 59 m 22 s)** of complete process wall time. Each proof passed native beacon/target/signature verification and the independent Python ECDSA audit. No submissions were made.

The [complete comparison](benchmarks-80-2026-12-08.md) retains both raw cases, signed proofs, exact executable/source identity and conditions. This is one target and one run per method, with `auto` first, so it establishes the shorter observed solve for this sample without proving a universal algorithm ranking. These two solves are separate from the 75-solve small-curve series and the historical records below.

The exact v0.7.5 tagged-source CPU build completed a fresh `auto` solve of the December 10 ECDLP-80 target in **1,873.906 seconds (31 m 14 s)**, within a one-hour budget. Native and independent proof verification both passed. The [December 10 record](benchmarks-80-2026-12-10-v0.7.5.md) includes the executable hash, raw process measurement and signed proof. This is the shortest observed complete ECDLP-80 wall time on this laptop in this record, but one fresh target cannot establish a method or version speedup over the December 8 comparison.

## Larger curves and historical completed solves

Two saved ECDLP-80 daily proofs have been rechecked with the current client and the independent Python auditor. Their original solver-reported compute times are **1 h 44 m 55 s** for round 34570612 and **2 h 11 m 19 s** for round 34599412, each with 22 workers. The recorded engine identifiers are `participant-wide-v1` and `crandall-word-v2`, respectively.

These are historical completed solves. The original process wall times, exact executable hashes and controlled machine conditions were not retained, and the rounds differ. Their compute-time fields are preserved as historical metadata; they do not establish a current fastest-method ranking. The [historical record and original signed proofs](benchmarks/historical-80/results.json) preserve the evidence and its limitations.

No completed ECDLP-96 laptop solve is recorded here. SS-128 has a certified, full-rank 52,107-column field-log database for one fixed polynomial, but it still lacks a completed original-curve solve; eight bounded target searches ended without a proof. Those incomplete searches and all component checks remain outside this benchmark record. SS-192/256 still need complete finite-field precomputation and original-curve recovery. MNT4/BN/BLS pairing and tower work likewise has no complete laptop solve in this record. The [development plan](development-plan.md) tracks these outstanding algorithm requirements.

## Reproduce and update

The script works with the v0.7.0 and v0.7.1 CPU executables. Use the current repository's script and fixtures. From the repository root, run one comparison at a time, with other solver/compiler jobs stopped:

```powershell
python scripts/benchmark_cpu.py run --binary ./ecdlp.exe --threads 22 --seconds 180 --out benchmarks/my-actual-solves
```

The default comparison uses actual December 6, 7 and 8, 2026 challenges for ECDLP-36/52/64 and SS-36/52. Each method/date starts fresh. `--seconds` sets the native search budget; `--grace` allows process setup and cleanup before the harness stops a remaining child. Some older small-curve routes have no internal deadline, so the harness also enforces the overall process budget. Diagnostics and any checkpoints remain under the run directory, and existing output directories are refused.

Use `--curves`, `--methods`, `--dates`, `--threads` and `--repeats` to select another comparison. The current v0.7.1 comparison used `--methods auto native native-none crandall crandall-none`; the default methods also work with v0.7.0 and include MOV on SS. ECDLP-80 and ECDLP-96 are explicit options for longer actual solves. New dates require a `beacon-DATE.json` in `--beacon-directory`; the client authenticates it. No beacon fetch or network request occurs inside the timed runs.

After a series finishes, publish its verified proofs and update only the generated section of this page:

```powershell
python scripts/benchmark_cpu.py render --binary ./ecdlp.exe --report benchmarks/my-actual-solves/results.json --document docs/benchmarks.md --publish-directory docs/benchmarks/my-actual-solves
```

Choose a new snapshot directory each time. The publisher checks proof hashes and identities, replays both the native beacon/target/signature verifier and the independent signature audit, preserves the surrounding notes, and copies verified proofs with the measurement record. It does not publish checkpoints or raw process logs. Keep older snapshots in Git history or alongside the new snapshot so changes remain reviewable. An interrupted series preserves its completed evidence; start a fresh comparison directory for another attempt rather than mixing resumed work into cold timings.
