# ECDLP-80 CPU two-fold field reduction

The i9-14900K workstation completed a fresh 24-thread `word-seeded-negation` CPU solve of the original signed December 17 ECDLP-80 target. Both builds used 256-step compact-history batches. The candidate removes the third Crandall reduction fold, with a compile-time bound and a debug assertion showing that one final subtraction suffices. Of the source changes between the two builds, this was the only change to production solver code. The RTX 4090 searched BN-96 concurrently.

| Complete signed solve | Fresh-process wall time | Group operations | Proof-normalized operation rate |
| --- | ---: | ---: | ---: |
| [Prior batch 256](../cpu80-batch256-2026-12-18/README.md) | 6,904.484 s | 1,059,777,516,907 | 153.491 M/s |
| Two-fold batch 256 | 5,060.273 s | 858,541,559,503 | 169.663 M/s |

The candidate delivered **10.536% more group operations per second** in this pair of complete signed solves. Its shorter wall time also includes a shorter random collision path; two solves do not establish a future solve-time distribution. The released 512-step batch was measured separately. Combining 512-step batching with two-fold reduction is correctness-tested but has not yet completed a signed speed comparison, and ECDLP-96 remains unmeasured. Automatic backend routing is unchanged.

The candidate proof and earlier control reproduce the same signed target and deterministic signature as a previously submitted proof for this handle, so this repeat was not submitted. The [audited result](audited-result.json) binds the exact candidate binary, source archive, proof, collector report, [source diff](candidate.patch), and raw log hashes. The [proof](proof.json) passed native verification and the [independent curve/ECDSA audit](../../../scripts/audit_cpu80_twofold_2026_12_18.py). The candidate source archive matches commit `fc8c350ff6bca3b830b1d84de80192b6be79f513` byte-for-byte after ZIP extraction, has SHA-256 `811dfe46e22218b4e20ca175c1e1a55b3e762988dddad49ad60edf1c1f0f31c0`, and produced an executable with SHA-256 `1fa3018335a9636de0311cebce802f330f144ae1982d292dd3e59251b77a9431`.
