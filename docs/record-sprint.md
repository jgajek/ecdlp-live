# Midnight record sprint on the RTX 4090 workstation

The site's clock starts at **00:00:00 UTC**, when the new drand round is released, and stops when the submission reaches the site. The client waits for that new signed beacon, solves the original challenge, checks the answer, signs and verifies its proof, and saves it durably. It submits every verified live proof, whether or not it can beat the all-time record. The site's receipt determines the official result.

Run the live command **on the workstation that solves the challenge**. The same process fetches the beacon, saves the verified proof, and sends the HTTPS submission directly from that machine. Copying a proof to another computer before submitting adds transfer and process-start time to the site's clock. The proof and receipt stay in the workstation's output directory for later inspection.

## Prearm six curves every day on the Windows workstation

The [recurring workstation launcher](../scripts/workstation-record-sprint.ps1) can
start the four 36/52-bit prepared CUDA searches, ECDLP-64, and SS-68 before
each UTC midnight. It asks the native `daily status` command for the next date's
signed round; no round number or date needs updating. The native daily runner
continues its other curves and can recover a verified sprint proof if submission
needs retrying. The launcher preserves existing proofs and stops its own child
processes if they exceed the twelve-minute sprint window.

Create a configuration on the workstation with absolute paths and the exact
SHA-256 of the CUDA executable. This example uses the released v0.7.77 binary;
the two public caches must be prepared and verified with that same binary using
`cuda-prepare-table` before registration. A change to shared CUDA arithmetic can
change the public-table identity even when the prepared curve did not change.

```json
{
  "schema": "ecdlp-live/workstation-record-sprint/v1",
  "binary": "C:\\path\\to\\ecdlp.exe",
  "binary_sha256": "SHA256_OF_BINARY",
  "version": "ecdlp 0.7.77",
  "nvrtc_bin": "C:\\path\\to\\nvidia\\cuda_nvrtc\\bin",
  "daily_config": "C:\\path\\to\\daily.json",
  "cache64": "D:\\tables\\ecdlp-64-b29-dp9-fill50-v0.7.77.bin",
  "cache68": "D:\\tables\\ss-68-b27-dp8-fill50-v0.7.77.bin",
  "output_root": "C:\\path\\to\\record-sprint\\recurring",
  "task_name": "ecdlp-live-record-sprint-recurring"
}
```

Run `-ValidateOnly` first. Then register the daily task from an elevated
PowerShell prompt, choosing the **first local date** on which it should start:

```powershell
./scripts/workstation-record-sprint.ps1 -Config C:\path\to\sprint.json -ValidateOnly
./scripts/workstation-record-sprint.ps1 -Config C:\path\to\sprint.json -Register -FirstLocalDate (Get-Date).Date.AddDays(1)
```

For an end-to-end rehearsal, supply an existing original signed beacon and
its UTC date. This uses all three prepared modes, verifies six new proofs and
writes a separate `DATE-rehearsal` directory; it makes no submissions and
does not copy anything into the live daily state.

```powershell
./scripts/workstation-record-sprint.ps1 -Config C:\path\to\sprint.json -DryRunDate 2026-12-21 -DryRunBeacon C:\path\to\signed-beacon.json
```

The two triggers at 18:55 and 19:55 local time cover Eastern Standard and
Daylight Time; the launcher checks the actual UTC time and skips the off-season
trigger. Registration requires the workstation's `Eastern Standard Time` zone.
The task runs as `SYSTEM` in a hidden window and refuses to replace an existing
task. It checks that at least 22,000 MiB of GPU memory is free before loading
the three co-resident prepared modes; if not, the separate daily runner remains
the fallback. Update the pinned executable hash and rebuild any invalidated
public caches when upgrading releases. Each date gets a fresh output directory
with proofs, outcomes and logs; prior dates are never overwritten.

## Manual one-round sprint

The default mode uses the CPU for `ecdlp-36` and `ss-36`. The CUDA build has five explicit options:

| Option | Curves and method |
| --- | --- |
| No CUDA option | CPU on the two 36-bit curves. |
| `--cuda-52` | CPU on the 36-bit curves; prepared CUDA tables on `ecdlp-52` and `ss-52`. |
| `--cuda-small-curves` | Prepared CUDA tables on all four 36/52-bit curves. |
| `--cuda-precomputed-64` | Fixed-generator CUDA preprocessing and one `ecdlp-64` attempt. |
| `--cuda-precomputed-68` | Fixed-generator CUDA preprocessing and one `ss-68` attempt. |
| `--cuda-precomputed-80` | Preload a verified public ECDLP-80 table and attempt the signed target as soon as its beacon arrives. |

The GPU builds or loads a reusable table from each curve's **fixed public parameters** before midnight. The new daily target is first derived after its signed beacon arrives. This moves preparation outside the daily race while retaining original-group scalar verification and all beacon/signature checks. The two 52-bit BSGS tables need about **6 GiB VRAM** by default; `--cuda-52-baby-bits 26` reduces their combined table storage to about **3 GiB** at the cost of more target search. The compact `ecdlp-64` fixed-generator table uses **12 GiB VRAM** for 2²⁹ prepared endpoints; selecting 2²⁸ uses **6 GiB**. Released three-word ECDLP-64 tables use 16 and 8 GiB respectively. The [compact-format comparison](benchmarks/cuda64-compact-2026-12-20/README.md) documents the row-width change; older ECDLP-64 table caches must be rebuilt. A [matched seven-target table-size comparison](benchmarks/cuda64-table29-2026-12-20/README.md) observed 160.2→116.8 ms median online proof time with 2²⁹ endpoints, at double the memory and longer pre-beacon preparation. With the [SS-68 2²⁷-endpoint table](benchmarks/ss68-table27-2026-12-20/README.md), a [co-resident preparation rehearsal](validation/cuda-sprint-memory-2026-12-20/README.md) left 3,407 MiB free while BN-96 was also active; the previous SS-68 2²⁸ table left just 335 MiB. The v0.7.31 `ss-68` table uses **1.5 GiB** at its 2²⁶-endpoint default and **12 GiB** at 2²⁹, before driver and work buffers. The previous release used **2 GiB** and **16 GiB** respectively. An optional SS-68 public cache uses the same 12-byte rows on disk. Tables remain allocated while the command waits. These modes can run as separate processes if the GPU has enough free memory. GPU modes require the CUDA executable and the [NVRTC setup](technical.md#nvidia-cuda-development).

ECDLP-80 sprint mode requires an **existing verified public table cache**. Prepare it once with `cuda-prepare-table`, then pass its path with `--precomp-table-cache`. Its defaults are table exponent 29, 75% occupancy and 12 distinguished-point bits; the 16 GiB GPU table remains resident before and after midnight. The cache loader checks its identity, digest, geometry and sampled rows before accepting it. Budget GPU memory for every concurrent sprint and search: a 16 GiB ECDLP-80 table cannot coexist with a separate 12 GiB ECDLP-64 table on a 24 GiB RTX 4090. A loaded table shortens the online path but does not guarantee a record; the search is randomized and can take much longer than the [385 ms ECDLP-80 record in our last snapshot](benchmarks.md#all-46-daily-curves-and-live-site-records).

On the RTX 4090, three-target simultaneous rehearsals measured full local proof-ready medians of about 6 ms, 11 ms, 16 ms and 15 ms for the four curves in all-CUDA mode. CPU-only 36-bit medians were about 18–19 ms. The [actual signed-solve record](benchmarks-2026-12-11-cuda-bsgs.md) retains setup costs, every proof and exact candidate hashes. These local intervals exclude network delivery. The December 11 site snapshot recorded 205, 225, 187 and 230 ms respectively; the client fetches live limits before each real attempt.

On the same RTX 4090, `ecdlp-64` fixed-generator preprocessing took about 61 seconds before the beacon and its three original signed targets took 94 ms median from beacon file to durable proof. The [audited original-proof evidence](benchmarks/precomp-64-2026-12-11/audited-results.json) includes all three runs, exact executable hash, setup cost and individual signed proofs. A separate rehearsal of the record-sprint command also completed three verified original proofs at 94 ms median. The last observed site record was 208 ms; only an official receipt can establish a new record.

An [audited SS-68 offline sprint rehearsal](benchmarks/ss68-2026-12-13/prepared-audited-result.json) built its public table in 11.879 seconds and completed the original signed December 13 beacon-file-to-proof path in 61.977 ms on the RTX 4090. This one target was already accepted under the same handle by the CUDA rho route, so the rehearsal saved its new proof locally. The site record was 322 ms in the dated snapshot; the offline interval excludes beacon download and submission and is not a site record.

For the December 14 attempt, a larger 2²⁸-endpoint table and 65,536 GPU threads gave a [33.393 ms median complete online proof across seven signed beacon-derived SS-68 targets](benchmarks/ss68-thread-sweep-2026-12-13/results.json), with 31.471 seconds of public preparation and a 59.787 ms slowest online proof. The site lists December 13 as SS-68’s start date, so six targets were retrospective pre-launch examples and only December 13 was an active daily challenge. All seven passed native and independent checks. This small sample includes random-walk luck; the actual site clock also includes beacon and submission delivery. Co-resident `ecdlp-64` uses a separate 2²⁸ table to fit all prepared modes beside the ongoing BN-96 search.

The first live five-curve attempt on December 12 completed and independently verified all five original signed proofs. Its clock-adjusted local ready times were **309–315 ms** for the 36/52-bit curves and **345 ms** for `ecdlp-64`, beyond the respective **187–230 ms** prior records. The then-current deadline guard saved the proofs without submitting them; there are no site receipts or record claims. The [dated evidence](benchmarks/record-sprint-2026-12-12/audited-results.json) includes exact executables, proofs, preparation and online timings. The gap from fast offline rehearsals shows that fresh-beacon delivery and verification need improvement for a competitive live attempt.

The December 13 sprint completed five more original signed proofs, with **269–299 ms** clock-adjusted local ready times. After a policy change, all five were submitted directly from the workstation and accepted as [#3238](https://ecdlp.live/proof/3238), [#3239](https://ecdlp.live/proof/3239), [#3240](https://ecdlp.live/proof/3240), [#3241](https://ecdlp.live/proof/3241) and [#3242](https://ecdlp.live/proof/3242). None set an all-time record. The [audited evidence](benchmarks/record-sprint-2026-12-13/audited-results.json) keeps the exact proofs, hashes, local timings and site receipts. The sprint executable still had the old deadline guard, so these were manual submissions after verification; the current command submits every verified live proof immediately.

The [December 15 live sprint](benchmarks/record-sprint-2026-12-15/audited-results.json) directly submitted five original signed proofs, all accepted and independently audited. The verified-beacon-to-durable-proof interval was 9–27 ms, while local proof-ready times were 303–320 ms and site receipt times were 323–626 ms. None set an all-time record. The 294 ms beacon acquisition was the main measured local delay; the additional signed site feed in v0.7.34 is an unmeasured attempt to shorten it.

## Check, rehearse, then wait for midnight

From an extracted CUDA release on Windows, after NVRTC is available on `PATH`:

```powershell
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --check-readiness
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --cuda-52-baby-bits 26 --dry-run-beacon fixtures/beacon-2026-12-09.json fixtures/beacon-2026-12-10.json fixtures/beacon-2026-12-11.json --out-dir sprint-rehearsal
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --cuda-52-baby-bits 26 --out-dir sprint-live
# On a GPU with enough free memory, run this separately for ecdlp-64:
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-64 --precomp-table-bits 29 --check-readiness
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-64 --precomp-table-bits 29 --dry-run-beacon fixtures/beacon-2026-12-09.json fixtures/beacon-2026-12-10.json fixtures/beacon-2026-12-11.json --out-dir sprint-64-rehearsal
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-64 --precomp-table-bits 29 --out-dir sprint-64-live
# In another process, after checking available GPU memory, prepare ss-68:
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-68 --precomp-table-bits 27 --gpu-threads 65536 --dry-run-beacon fixtures/beacon-2026-12-13.json --out-dir sprint-68-rehearsal
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-68 --precomp-table-bits 27 --gpu-threads 65536 --out-dir sprint-68-live
```

Omit the CUDA option for CPU-only use, or choose `--cuda-52` for mixed mode. A [seven-target signed comparison](benchmarks/small-sprint-modes-2026-12-20/README.md) favored the all-CUDA setting for ECDLP-36 and found only small, mixed differences for the other three curves, so the workstation's next live sprint keeps all four on CUDA. The CUDA options are mutually exclusive within one process. `--cuda-52-baby-bits` applies only to the two 52-bit BSGS tables in `--cuda-52` or `--cuda-small-curves` mode; the default is 27. `--precomp-table-bits` defaults to 29 for `ecdlp-64` and 26 for `ss-68`; the commands above use the [co-resident RTX 4090 configuration](validation/cuda-sprint-memory-2026-12-20/README.md) with 3,407 MiB free while BN-96 was active. A standalone SS-68 run was faster with 2²⁸ endpoints. Changing table sizes trades GPU memory and setup time against target search. `--device` selects a GPU; the default is device 0. The default is 32,768 GPU threads, while the measured SS-68 configuration above uses 65,536. The CPU default is four threads per curve. There is no default handle.

For an ECDLP-80 offline rehearsal, use an original signed beacon file and a fresh output directory:

```powershell
./ecdlp.exe cuda-prepare-table --curve ecdlp-80 --table-cache D:\tables\ecdlp-80.bin --table-bits 29 --table-fill-percent 75 --dp-bits 12 --gpu-threads 65536 --build-seconds 1800
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-precomputed-80 --precomp-table-cache D:\tables\ecdlp-80.bin --precomp-table-bits 29 --precomp-table-fill-percent 75 --gpu-threads 65536 --dry-run-beacon signed-beacon.json --out-dir sprint-80-rehearsal
```

Remove `--dry-run-beacon` and use a fresh live output directory to wait for the next UTC round and submit its verified proof directly from the solving workstation. The ECDLP-80 search budget is 30 minutes; a timeout produces an error outcome rather than a proof or submission.

The readiness check measures clock offset, reads live records, warms HTTPS sessions and verifies the current daily beacon. GPU modes also prepare and check their tables using the public generator. It creates no daily proofs and submits nothing. Its JSON includes `records`, `prepared_backends`, `preparation_seconds`, `warm_sessions_ready` and `beacon_round_verified`.

The rehearsal makes **no network requests or submissions**. One prepared client handles each supplied signed daily beacon and writes verified proofs and outcome files. Use a fresh output directory: existing proofs and outcomes are preserved. `online_elapsed_seconds` measures from reading/verifying the beacon through each durable proof; setup is reported separately. This exercises the same parallel curve path as the live race.

Start the live command early enough for GPU preparation to finish before the final clock check, preferably before 23:58 UTC for the larger 64-bit table. Keep the workstation awake and online. The client checks two independent NTP servers 30 seconds before midnight, refreshes the record limits, and warms separate submission and beacon connections. If both bounded record lookups fail, it still solves and submits verified proofs. It rechecks GPU tables against the public generator ten seconds and 250 ms before the anchor for BSGS, or one second before the anchor for the 64-bit table. It never prepares against an undisclosed daily target.

The live client starts the official next-round long poll up to 500 ms before the anchor. The rapidly polled mirrors start about 150 ms before the anchor, or immediately if preparation ran late. A relay can hold the long poll until the new round exists, avoiding another network trip after midnight without increasing early polling on the site and other relays. The client still verifies the exact round and BLS signature, saves a verified proof first, and waits until the clock-adjusted anchor before any submission. Phase timings remain measured from the anchor rather than from the early request. The longer lead is a timing hypothesis until measured on original live signed rounds.

Connection warming has a 500 ms caller budget and is optional. The client warms and races the v1 endpoints on four [official drand HTTP relays](https://docs.drand.love/developer/http-api/): `drand.cloudflare.com`, `api.drand.sh`, `api2.drand.sh` and `api3.drand.sh`. Since v0.7.54, it also races the [official v2 round endpoint](https://docs.drand.love/developer/API-v2/v-2-chains-chain-hash-rounds-round/) on `api.drand.sh`, which returns the signature without a separate randomness field. The next-round candidate also races the official v2 `/rounds/next` feed, which holds a request until a new signature is published. It derives randomness as SHA-256 of the signature and applies the same pinned-key BLS verification. A [ten-round workstation delivery check](validation/drand-v2-2026-12-18/README.md) found two v1 delays where v2 arrived 300–460 ms earlier; the paired median difference was only 1.5 ms in v1's favor. This is a transport diagnostic, not a curve-solve speedup. The client also races the site's [overview feed](https://ecdlp.live/api/overview), which carries the same signed beacon. In the live sprint the next-round feed starts first, followed by Cloudflare, the site and the remaining relays near the anchor. Each retries independently; the first response with the exact round and a signature verified against the pinned drand key wins. The site's `blsVerified` flag is never accepted as a substitute for local verification. The caller waits at most four seconds, including DNS delays. Outstanding helpers are capped at sixteen per process, and authentication/rate-limit responses stop retries on that source for the acquisition. Submission connections are independent per curve. The [December 20 live sprint](benchmarks/daily-2026-12-20/README.md) used the exact next-round candidate binary and submitted six accepted signed proofs. Its 198–199 ms beacon delivery was below the roughly 220 ms observed with released v0.7.54 on December 19, but the days and network conditions differ, so this is not a matched speed comparison.

## Read the result

Each curve gets a `*-outcome.json` containing its backend, setup and online timings, proof path and receipt or error. `beacon_elapsed_seconds` runs from the midnight anchor (or offline beacon-file read) through signature verification. `post_beacon_proof_seconds` runs from that verified beacon to the durable proof; concurrent curve workers share its start time. Their sum is approximately `online_elapsed_seconds`, which stops at proof readiness. `submission_elapsed_seconds` measures the direct HTTPS request and receipt check on this workstation; it is `null` for offline rehearsals or when the clock-adjusted midnight anchor could not be confirmed. These phase timings identify where a live attempt spent time, but only the site's receipt establishes its official time. A proof is saved before any submission.

- `under-prior-record`: the site's receipt reports a time below the record fetched before midnight. Check the live leaderboard to confirm the standing record.
- `saved-before-anchor`: the adjusted clock did not confirm midnight; the verified proof was retained without a POST, and the run reports an error for inspection.
- `accepted-outside-record`: the site accepted the proof, but its arrival did not beat the previous record.
- `accepted-without-record-snapshot`: the site accepted the proof after both bounded record lookups failed; the receipt remains authoritative.
- `submission-unconfirmed`: retain the proof and check the [daily leaderboard](https://ecdlp.live/api/leaderboard?scope=daily) before retrying the same proof. No re-signing occurs.

The NTP measurement does not change Windows system time. The client refuses a live attempt if its two sources disagree by over 50 ms or the workstation is over two seconds off. Network jitter and competing submissions can still defeat an attempt. Live clock checks use Windows `w32tm`; offline rehearsals do not.
