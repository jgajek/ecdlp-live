# Midnight record sprint on the RTX 4090 workstation

The site's clock starts at **00:00:00 UTC**, when the new drand round is released, and stops when the submission reaches the site. The client waits for that new signed beacon, solves the original challenge, checks the answer, signs and verifies its proof, and saves it durably. It submits only when its clock-adjusted ready time plus a network margin is below the live all-time record. The site's receipt determines the official result.

The default mode uses the CPU for `ecdlp-36` and `ss-36`. Version 0.7.12 adds two explicit CUDA options:

| Option | Curves and method |
| --- | --- |
| No CUDA option | CPU on the two 36-bit curves. |
| `--cuda-52` | CPU on the 36-bit curves; prepared CUDA tables on `ecdlp-52` and `ss-52`. |
| `--cuda-small-curves` | Prepared CUDA tables on all four 36/52-bit curves. |

The GPU builds a reusable table from each curve's **fixed public parameters** before midnight. The new daily target is first derived after its signed beacon arrives. This moves preparation outside the daily race while retaining original-group scalar verification and all beacon/signature checks. The two 52-bit tables need about **6 GiB VRAM**, plus driver and work buffers. They remain allocated while the command waits. GPU modes require the CUDA executable and the [NVRTC setup](technical.md#nvidia-cuda-development).

On the RTX 4090, three-target simultaneous rehearsals measured full local proof-ready medians of about 6 ms, 11 ms, 16 ms and 15 ms for the four curves in all-CUDA mode. CPU-only 36-bit medians were about 18–19 ms. The [actual signed-solve record](benchmarks-2026-12-11-cuda-bsgs.md) retains setup costs, every proof and exact candidate hashes. These local intervals exclude network delivery. The December 11 site snapshot recorded 205, 225, 187 and 230 ms respectively; the client fetches live limits before each real attempt.

## Check, rehearse, then wait for midnight

From an extracted CUDA release on Windows, after NVRTC is available on `PATH`:

```powershell
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --check-readiness
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --dry-run-beacon fixtures/beacon-2026-12-09.json fixtures/beacon-2026-12-10.json fixtures/beacon-2026-12-11.json --out-dir sprint-rehearsal
./ecdlp.exe record-sprint --handle YOUR_HANDLE --cuda-small-curves --out-dir sprint-live
```

Omit the CUDA option for CPU-only use, or choose `--cuda-52` for mixed mode. The CUDA options are mutually exclusive. `--device` selects a GPU; the default is device 0. The measured default is 32,768 GPU threads. The CPU default is four threads per curve. There is no default handle.

The readiness check measures clock offset, reads live records, warms HTTPS sessions and verifies the current daily beacon. GPU modes also prepare and check their tables using the public generator. It creates no daily proofs and submits nothing. Its JSON includes `records`, `prepared_backends`, `preparation_seconds`, `warm_sessions_ready` and `beacon_round_verified`.

The rehearsal makes **no network requests or submissions**. One prepared client handles each supplied signed daily beacon and writes verified proofs and outcome files. Use a fresh output directory: existing proofs and outcomes are preserved. `online_elapsed_seconds` measures from reading/verifying the beacon through each durable proof; setup is reported separately. This exercises the same parallel curve path as the live race.

Start the live command early enough for GPU preparation to finish before the final clock check, preferably before 23:59 UTC. Keep the workstation awake and online. The client checks two independent NTP servers 30 seconds before midnight, refreshes the record limits, and warms separate submission and beacon connections. It rechecks GPU tables against the public generator ten seconds and 250 ms before the anchor. It never prepares against an undisclosed daily target.

Connection warming has a 500 ms caller budget and is optional. Each beacon mirror retries independently; the first correctly signed response for the exact round wins. The caller waits at most four seconds, including DNS delays. Outstanding helpers are capped at sixteen per process, and authentication/rate-limit responses stop retries on that mirror for the acquisition. Submission connections are independent per curve.

## Read the result

Each curve gets a `*-outcome.json` containing its backend, setup and online timings, proof path and receipt or error. A proof is saved before any submission.

- `under-prior-record`: the site's receipt reports a time below the record fetched before midnight. Check the live leaderboard to confirm the standing record.
- `saved-after-record-deadline`: a verified proof was retained without submitting.
- `accepted-outside-record`: the site accepted the proof, but its arrival did not beat the previous record.
- `submission-unconfirmed`: retain the proof and check the [daily leaderboard](https://ecdlp.live/api/leaderboard?scope=daily) before retrying the same proof. No re-signing occurs.

The default network margin is 50 ms. The NTP measurement does not change Windows system time. The client refuses a live attempt if its two sources disagree by over 50 ms or the workstation is over two seconds off. Network jitter and competing submissions can still defeat an eligible attempt. Live clock checks use Windows `w32tm`; offline rehearsals do not.
