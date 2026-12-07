# Full solver and operations objective

The active objective is to close outstanding algorithm gaps for state-of-the-art performance across all challenge curves, make participation easier, support distributed GPU clusters, and support opt-in scheduled daily runs aimed at the first valid submission. The earlier decision to keep every solver native remains in force. This objective is not complete when only the operational features or ordinary rho backends work.

## Acceptance requirements

- Implement and validate native extension-field NFS for SS-128, including polynomial selection, relation collection/cofactorization, filtering, sparse modular linear algebra, logarithm reconstruction and descent. MOV plus finite-field rho does not satisfy this requirement.
- Implement native pairing and appropriate exTNFS/SexTNFS paths for BN254 and BLS12-381, with explicit parameter and cost validation. Evaluate BN-128 against its G1 rho route instead of assuming a pairing attack is faster.
- Extend and optimize GPU arithmetic for every applicable curve family, including scalar widths, curve-model conversion, automorphisms and cycle handling. Validate shared code against independent arithmetic and exercise real hardware before claiming GPU performance.
- Benchmark representative workloads against appropriate native references on the same hardware. Report setup, kernel/search, communication, checkpoint and total costs. No universal speedup claim follows from a short kernel test or a theoretical quotient size.
- Implement a shared distinguished-point coordinator and outbound workers, including multiple GPUs per host and multiple hosts. Workers must share the exact job identity, target, transition table, orbit and DP rule. Independent full solvers are not a cluster.
- Persist and resume cluster progress with bounded, authenticated messages, durable acknowledgements, replay-safe retries, worker identities, status/metrics, graceful shutdown and final original-group verification. Provisioning and starting cloud resources must be explicit user actions.
- Add an approachable daily runner, durable per-round status, verified beacon acquisition at UTC midnight, resource/time budgets, overlap prevention, proof verification, opt-in submission and safe retry behavior. Preserve pending proofs and avoid generating a new signature to resolve an ambiguous submission.
- Provide native OS scheduling/startup integration, clear configuration and status commands, and a dry-run/offline path. Prewarm GPU contexts/kernels and reuse them across targets so startup does not unnecessarily delay first submissions.
- Exercise midnight rollover, restart/crash recovery, duplicate launches, stale/malformed inputs, network interruption and cross-worker collisions. Test the complete daily and cluster workflows with known answers and without unintended live submissions.
- Keep beginner documentation concise, put detailed operations/tuning in separate guides, package the required tools and documents, and preserve reproducible tagged releases.

## Current verified baseline

v0.4.0 has native CPU rho for all 18 challenges, verified cubic/negation quotients, supersingular Tate/Fp2 rho, seven experimental CUDA curves, bounded local checkpoints, proof verification and tagged releases. It has no native NFS/TNFS, cluster protocol, supported daily runner or demonstrated RTX hardware throughput. These missing items remain requirements even while useful intermediate changes land.

## Work order and evidence

1. Build supported daily execution and durable state while preserving the existing fast small-curve routes; verify offline end-to-end behavior and restart semantics.
2. Separate collision storage and worker execution from local solver loops; add the coordinator protocol and real cross-worker CPU/CUDA collision tests.
3. Add persistent GPU workers, device discovery, multi-device orchestration, deployment/scheduling integration and hardware measurements.
4. Implement the native finite-field sieve pipeline and pairing/tower arithmetic with independent certificates and scaled complete solves, then integrate those workers with the same job lifecycle.
5. Optimize and compare all routes, verify every requirement above against artifacts and runtime results, and only then audit goal completion.

This order is an implementation dependency plan, not a reduction of the requested scope. Missing hardware or a difficult mathematical stage does not justify calling the objective complete.

## Development progress after v0.4.0

- The executable is named `ecdlp` (`ecdlp.exe` on Windows). Cargo's explicit binary target, CLI help/version, packaging, scripts and current walkthroughs use the shorter name. Historical schemas and existing proof/checkpoint formats retain their identifiers.

- Daily configuration, durable budgets/status, proof/checkpoint OS locks, verified racing beacon retrieval, opt-in submission/retry and native login scheduling are implemented. Offline process tests exercise completed daily solves, unchanged proof reuse, parent crashes, duplicate launches and generated startup files. Persistent CUDA prewarming remains outstanding.
- Shared GPU arithmetic/reference code is separated from the device driver. Seven-curve cluster jobs now have a durable shared point store, private-CA mutual TLS, certificate-bound streams, multiple device workers per process, persistent per-job GPU contexts, authenticated status and exact pending-batch replay. Native process tests solve a signed historical target over TLS and exercise both worker/coordinator crashes. Real NVIDIA and multi-machine validation, compaction, high-volume measurements and context reuse across daily targets remain outstanding.
- Cluster setup now generates pinned launch profiles and ready-to-copy worker folders. The same start command handles either role and resumes existing state; profile-based live status and diagnostic practice runs avoid manual TLS/job-ID arguments. Offline process tests cover relocation, crash/restart and strict configuration checks.
- Native sieve development now has a scalar Wiedemann sparse linear-algebra baseline with fixed-width arithmetic for all subgroup widths, nonzero kernel search, independent residual certificates, time/cancellation bounds and process tests. It is not a complete NFS route: relation collection, general high-volume filtering, logarithm reconstruction/descent, block/parallel performance and linear checkpoints remain outstanding.
- Opt-in native sparse filtering removes degree-one/two columns with bounded fill and reconstruction history, then lifts the solution back to all original variables. Independent BigUint residual checks, rank/kernel-basis comparisons, capped partial filtering, singular affine cases and rectangular-core fallback are covered. Higher-degree merge strategies, NFS relation integration and filter checkpoints remain outstanding.
- Native SS Fp2 setup now selects a certified cyclotomic conjugation polynomial pair, verifies irreducibility/common-factor/resultant/lattice conditions, and supplies an explicit map from the existing Tate pairing field. Native tests preserve actual subgroup images and known powers; independent Python arithmetic audits all three SS curves. This is one fixed polynomial family, not quality-ranked selection or a complete NFS attack. Complete ideal factor bases, nonmonic/bad-prime handling, a validated unit basis, sieving and descent remain outstanding.
- Native factor-base preparation now constructs and independently verifies complete ordinary simple affine roots through a bounded prime limit, with separate leading-coefficient/discriminant exceptions, embedded polynomial identity and completeness checks. All three SS curves are covered. Exceptional ideal arithmetic, denominator/index/ramified valuations, a validated unit basis and actual NFS relation collection are still missing; the artifact explicitly reports that it is not a complete NFS factor base.
- Full native Schirokauer vectors are now computed modulo ell squared with fixed-width quotient-ring arithmetic, exact division, unramified-factor exponent checks and independent audits. Conservative class-number bounds establish coprimality to the subgroup order. A known quartic unit has a nonzero map on all SS curves; the real-quadratic unit basis, projection and logarithm-relation integration remain unverified. This does not close the complete NFS or generic unit-basis requirement.
- Complete native NFS/TNFS and the other missing algorithms above remain unimplemented. Their acceptance requirements remain unchanged.
