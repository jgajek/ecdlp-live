# SS-128 P-core affinity: two original signed targets

The Windows 11 RTX 4090 workstation's i9-14900K completed four retrospective SS-128 solves using the exact published v0.7.64 CPU executable, the same certified field logs, and separate generator-only descent workspaces. Each run replayed and checked the logs **before** reading its signed beacon, then searched for that target from scratch. BN-96 continued on the GPU. The December 19 pair ran eight workers first; the December 20 pair ran 16 workers first. No duplicate proof was submitted to the site.

| Signed target | 16 workers on logical CPUs 0–15 | 8 workers on logical CPUs 0,2,…,14 | 16-worker rate gain |
| --- | ---: | ---: | ---: |
| December 19, round 34945012 | 7.162 s; 1,469,923 trials; 205,239 trials/s | 8.115 s; 1,460,339 trials; 179,956 trials/s | **14.050%** |
| December 20, round 34973812 | 15.090 s; 3,125,111 trials; 207,098 trials/s | 16.976 s; 3,057,799 trials; 180,125 trials/s | **14.975%** |

The times are complete **post-beacon proof timers**, including target search, signature and proof creation. The launcher intervals, including pre-beacon replay and post-solve verification, were 123.062/125.843 seconds on December 19 and 130.756/135.866 seconds on December 20 for 16/eight workers, respectively. Most of each interval was certified-log replay before beacon read. The trial counts differ slightly because workers race through the deterministic search; the rate comparison accounts for that difference. Both targets were already public when replayed, but neither isolated workspace contained a target answer or shift-progress file at launch.

Windows `GetLogicalProcessorInformation` reported eight two-thread core masks covering logical CPUs 0–15, followed by 16 singleton masks. Thus `0x00005555` selects one thread from each of the eight P-cores on this workstation, while `0x0000ffff` selects both sibling threads. The exact core-mask list is in the manifest.

All four proofs have the same signed target and deterministic signature within each date. They passed the [independent ECDSA and native-verifier audit](../../../scripts/audit_ss128_pcore_affinity_2026_12_20.py). The [evidence archive](signed-evidence.tar.gz) contains every proof, process log, task result and exact runner script, plus the verified generator-only forest manifest and generator answer. The [manifest](results.json) pins their SHA-256 hashes, the v0.7.64 executable hash and certified field-log digest. The one-time Windows tasks returned success after native proof verification; they have been removed.

**Decision:** retain the existing 16-worker `0x0000ffff` SS-128 daily profile on this machine. This comparison supports that setting over the tested eight-physical-core mask. It does not establish the best count among every possible worker placement, nor a future target's exact solve time. The earlier [unpinned-versus-pinned comparison](../ss128-affinity-2026-12-19/README.md) addresses a different scheduling choice.
