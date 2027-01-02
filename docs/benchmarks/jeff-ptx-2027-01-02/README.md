# Jeff Kesner CUDA PTX benchmark, RTX 4090, 2027-01-02

The official CUDA releases v0.7.101 (before [PR #355](https://github.com/jgajek/ecdlp-live/pull/355)) and v0.7.103 (after it) were timed on the same RTX 4090 workstation, NVIDIA driver 610.88. The release binaries had SHA-256 `078cf081c2a76f72c170cba4a774bf347a2e3d974b697a2c4f5d4bb1bd1fc9ea` and `96ede7a44d1f1a4b9c6fc8689f11cfbac6b8a81e2c51779ab54048433599f3e5`, respectively. v0.7.103 also contains a public-table cache compatibility fix; the L2 kernel changes between these versions are Jeff's PTX arithmetic and opt-in two-walk implementation, plus integration formatting.

## Default one-walk L2 kernel

Each run used `ecdlp bench-cuda --curve CURVE --seconds 25 --gpu-threads 131072`, with no tuning environment variables. Two runs per release and curve were interleaved old–new–new–old. The reported rate is `search_ops / search_ms`: the CUDA search loop including transfers and distinguished-point processing, excluding setup and final checkpoint. Values below are arithmetic means of the two runs in [results.jsonl](results.jsonl).

| Curve and method | v0.7.101 G ops/s | v0.7.103 G ops/s | Throughput gain |
| --- | ---: | ---: | ---: |
| ECDLP-80, plain L2 | 7.146 | 8.956 | 25.3% |
| ECDLP-96, plain L2 | 6.204 | 7.863 | 26.7% |
| BN-96, plain L2 | 6.185 | 7.823 | 26.5% |

All twelve runs exhausted their time budgets without recovering a scalar, as expected for these short tests. They measure operation throughput, not solve time. The ECDLP-96 v0.7.103 second arm took longer to set up; including setup, its two-run mean rate was 7.355 G ops/s versus 6.083 G ops/s for v0.7.101 (20.9% higher) in these 25-second trials. Search jobs amortize setup over longer periods.

## BN-96 cubic orbit

BN-96's daily method uses the cubic orbit. To time that path, each release ran `solve` on the same saved signed beacon with `--backend cuda --gpu-kernel l2 --cuda-cubic-orbit --cuda-walk-nonce 42 --gpu-threads 131072 --dp-bits 27 --max-points 4000000 --max-seconds 20`. Runs were old–new–new–old and did not submit. The CUDA progress rate averaged **3.137 G ops/s** on v0.7.101 and **3.957 G ops/s** on v0.7.103, a **26.1% gain**. The four rates and time-budget exits are in [bn-cubic-results.jsonl](bn-cubic-results.jsonl). A fixed nonce holds the walk sequence constant across the two executables.

## Opt-in two-walk mode

Four exploratory v0.7.103 trials used `ECDLP_CUDA_WALKS_PER_THREAD=2` with `bench-cuda --seconds 20 --gpu-threads 131072`. Relative to the v0.7.103 one-walk mean above, the default x2 variant reached 11.784 G ops/s for ECDLP-96 (+49.9%) and 12.796 G ops/s for ECDLP-80 (+42.9%). The `r96` variant reached 11.561 G ops/s (+47.0%) and 12.510 G ops/s (+39.7%), respectively. See [x2-results.jsonl](x2-results.jsonl). These are single short trials, and the first ECDLP-96 x2 run incurred 8.07 seconds of cold setup. This mode was not enabled in the daily runner on the basis of these measurements.

## Scope

These measurements establish a gain for the default L2 search loop on ECDLP-80 and ECDLP-96 and for both plain and cubic-orbit BN-96. They do not separate the gains from Jeff's addition, subtraction, multiplication, and squaring changes individually. The public-table `cuda-precomputed` path used by the current daily ECDLP-96 job includes the updated arithmetic source, but its online search throughput was not independently timed here. Nor were the CUDA BSGS, small-curve, or CPU paths. Actual solve time also depends on the random walk's collision length and startup, so a throughput gain does not imply an equal reduction for every solve.

The daily GPU task was restarted after the trials. At 16:12 UTC its ECDLP-96 public-table job was running under v0.7.103.
