# Daily participation

Starting with v0.5.1, the client includes a daily runner. It remembers your choices, runs the selected puzzles in order, and waits for the next **midnight UTC**. It verifies the signed daily random data before starting any search. Keep the computer awake and connected to the internet.

Download v0.5.1 or newer, or build with `cargo build --release --locked`. The source-build executable is `target/release/ecdlp.exe` on Windows or `target/release/ecdlp` on Linux. The examples assume you have extracted or copied the executable into the current folder.

## Set up once

Choose your own handle. There is no default identity.

```powershell
./ecdlp.exe daily init --handle YOUR_HANDLE --threads 8
./ecdlp.exe daily run
```

`init` creates `ecdlp-daily.json` and refuses to overwrite it. `run` starts today's UTC puzzles immediately, then stays running for future days. Its default list is the five smaller puzzles, starting with the easiest. They run one at a time so they share your available computing power. Each puzzle has a one-hour daily budget by default; a solution can finish much sooner. A budget is a stopping point, not a promise that a puzzle will finish.

**Automatic submission is off.** Completed proofs stay on your computer. Use `verify` and `submit` with the proof path to publish one yourself. To opt into automatic submission, create the configuration with `daily init --handle YOUR_HANDLE --submit`, or change its `"submit"` field to `true` before starting the runner. The site will publish your handle and accepted proof.

## Check progress

In another terminal:

```powershell
./ecdlp.exe daily status
./ecdlp.exe daily status --date 2026-12-06
```

The output includes `attempt_order` for the selected UTC date, plus each puzzle's method, status, consumed budget, attempts, errors and submission receipt. `process_lock_held` says whether a solver currently owns that proof's operating-system lock. A saved process number by itself does not establish that a solver is still alive.

Files live under `daily-state/YOUR_HANDLE/YYYY-MM-DD/`, next to the configuration. Each day has `status.json`, a verified `beacon.json`, proofs, solver logs, and checkpoints for backends that support them. Keep these files when restarting. A stopped runner resumes the same day's remaining budget and reuses completed proofs, without generating replacement signatures. The fast automatic small-curve solvers do not save partial mathematical searches; choose `"backend": "native"` for checkpointed small-curve attempts.

If a submission fails or its response is lost, the proof remains saved with `submission-pending` status. The running program retries saved proofs between rounds. To retry manually after stopping the runner:

```powershell
./ecdlp.exe daily retry
```

`retry` never starts a new mathematical search. If automatic submission is disabled, it verifies saved proofs without publishing them. An already-recorded proof is reconciled against the site's daily leaderboard using its exact handle, key and signature. Automatic submission is deferred during the final two minutes before midnight to avoid delaying the next puzzle.

## Start automatically when you log in

First generate and inspect your platform's startup file:

```powershell
./ecdlp.exe daily schedule
```

This writes a file under `daily-schedule/` and does not register or start anything. To register it and start the runner immediately:

```powershell
./ecdlp.exe daily schedule --install --replace
```

`--replace` explicitly permits replacing this profile's generated file and scheduler entry. Each task is named for its handle. Installation uses your current user account and requires no saved password.

| Platform | Startup integration | Stop/remove |
| --- | --- | --- |
| Windows | A limited-privilege Task Scheduler task named `ecdlp-live-YOUR_HANDLE`, triggered at login; hidden PowerShell captures output. | In Task Scheduler, end and disable/delete that task. |
| Linux | A systemd user service named `ecdlp-live-YOUR_HANDLE.service`. | `systemctl --user disable --now ecdlp-live-YOUR_HANDLE.service`; remove its user-unit link. |
| macOS (source builds only; not part of CI or release downloads) | A login LaunchAgent at `~/Library/LaunchAgents/live.ecdlp.YOUR_HANDLE.plist`. | `launchctl bootout gui/$(id -u)/live.ecdlp.YOUR_HANDLE`, then remove that plist. |

The runner manages UTC timing itself, so daylight-saving changes do not change puzzle dates. These jobs run in a user session; they do not wake a sleeping computer. Linux operation without a login session needs the administrator's usual user-service/linger configuration. After changing the executable's location, regenerate and replace the startup entry. Keep the installed executable and configuration at stable paths. Scheduler output is saved as `scheduler.stdout.log` and `scheduler.stderr.log` under the profile's state directory.

The Linux generator handles `ExecStart` arguments separately from literal path directives, matching systemd's [working-directory parser](https://github.com/systemd/systemd/blob/main/src/core/load-fragment.c) and [path specifier expansion](https://github.com/systemd/systemd/blob/main/src/core/unit-printf.c). Tests check literal quotes, dollar signs and percent signs; Linux CI also runs `systemd-analyze verify` when available.

## Choose resources and puzzles

Edit the JSON while the runner is stopped, or let it reload resource changes at the beginning of the next round. Changing its handle or state directory requires a restart. For example, initialize a separate profile:

```powershell
./ecdlp.exe daily init --handle YOUR_HANDLE --out gpu-daily.json --backend cuda --curves ecdlp-36,ss-36,ecdlp-52,ss-52,ecdlp-64,ecdlp-80 --device 0 --max-seconds 3600
```

In v0.7.47 and later, `daily init --backend cuda` writes `"curve_backends": {"ecdlp-36": "auto", "ss-36": "auto"}` for selected 36-bit curves. Add that object yourself when using v0.7.46 or earlier, then run `./ecdlp.exe daily run --config gpu-daily.json`. Those two tiny curves finish in milliseconds on the CPU. In the [December 17 signed run](benchmarks/daily-2026-12-17/README.md), 131072-thread CUDA launches overflowed their distinguished-point buffers on both; CPU `auto` recovered and submitted the proofs. Remove an override if you explicitly want to run that curve on CUDA or use a CUDA prepared table.

CUDA requires the CUDA-enabled executable and a supported NVIDIA driver/GPU. Version 0.7.11 supports eight curves through 96 bits, including `bn-96`; v0.7.10 supports seven. The daily runner validates its list against the shared GPU catalog. Larger curves require CPU backends. GPU startup is still per solve: persistent contexts and prewarming remain development work. A second profile is a separate resource allocation; do not start several profiles expecting them to share a budget.

Configuration fields:

| Field | Meaning |
| --- | --- |
| `curves` | Ordered, unique curve IDs from `curves`; one to the current catalog size. |
| `alternate_curves` | Optional second order containing every selected curve exactly once. The runner uses `curves` on even UTC days since January 1, 1970, and `alternate_curves` on odd UTC days. Leave it absent to keep one order every day. |
| `backend` | `auto`, `native`, `generic`, `mov` or `cuda`; MOV accepts only supersingular curves. |
| `curve_backends` | Optional backend overrides by curve ID. Each route is validated for that curve and uses its own checkpoint; available in v0.7.29. |
| `threads` | CPU workers, 1–1024; `null` lets the executable choose. |
| `device`, `gpu_threads` | CUDA device index and launch size (128–131072). |
| `max_seconds_per_curve` | Each curve's daily compute budget, 1–86400 seconds. |
| `curve_max_seconds` | Optional time budget overrides by curve ID, 1–86400 seconds each. Available in v0.7.25. |
| `max_points`, `dp_bits` | Distinguished-point limit (up to four million) and optional tuning (1–30); `null` uses the solver's DP default. |
| `curve_dp_bits` | Optional distinguished-point tuning by curve ID for checkpointed jobs; each value is 1–30 and overrides `dp_bits`. A prepared-table job uses its own `prepared` setting instead. Available in v0.7.26. |
| `orbit` | Native symmetry mode: `none`, `negation`, `endomorphism`. |
| `state_dir` | State location, relative to the configuration file unless absolute. |
| `submit` | Whether verified saved proofs may be published automatically. |
| `beacon_wait_seconds` | How long to retry signed beacon acquisition (1–3600 seconds); each request is bounded. |
| `prepared` | Optional per-curve CUDA fixed-generator table settings, including a durable cache and separate public-build/online-search limits; supported only for ECDLP-36/52/64/80 and SS-36/52/68 starting in v0.7.24. |
| `field_logs` | Optional certified finite-field logs for a selected SS curve, with a bounded number of target-search trials and seconds per attempt. A matching `descent_directory` can reuse independently checked target answers. An optional `log_extension` adds a separately certified ideal-log certificate before the beacon or daily solve. The effective backend must be `auto`; supported curves are SS-36/52/128/192/256. Paths are relative to the config unless absolute. |
| `cuda_orbits` | Optional per-curve CUDA symmetry mode: `"bn-96": "cubic"` or `"ecdlp-80": "negation"` / `"ecdlp-96": "negation"`. Available in v0.7.25; a curve cannot also use `prepared`. |
| `cuda_p96_special` | Optional `true` to select the experimental `p=2^96-17` arithmetic module only for an ECDLP-96 CUDA child; absent or `false` leaves the daily runner's CUDA mode unchanged. Requires ECDLP-96 on the effective CUDA backend. |

Unknown configuration fields are rejected. Time limits are cooperative, with a parent watchdog ten seconds beyond the allocated budget; setup/checkpoint I/O can use that grace period. For current-day runs, a child is also stopped at UTC rollover. After a hard parent crash, its already-running child can continue until its own limit. Proof and checkpoint locks prevent a restarted runner from starting duplicate work. Reserved time is charged conservatively after a crash, so restart never silently grants another full budget. A crash can lose progress since the solver's last checkpoint.

## Run nine curves on a Windows CUDA workstation

The CUDA release currently supports nine curves. A single ordered daily profile can attempt `ecdlp-36`, `ss-36`, `ecdlp-52`, `ss-52`, `ecdlp-64`, `ss-68`, `ecdlp-80`, `ecdlp-96`, and `bn-96`. Use CPU `auto` for the two 36-bit curves and CUDA for the others. The first seven have completed workstation solves. ECDLP-96 has a 15.038-hour complete signed solve on the RTX 4090, and the opt-in BN-96 cubic-orbit route has a [12.658-hour original signed solve](benchmarks/bn96-2026-12-17/README.md) accepted as [#3511](https://ecdlp.live/proof/3511). Both long-search timings are individual outcomes. The runner stops the current job at UTC rollover, so a long job cannot delay the next day's short curves. Each completed proof is verified before submission. A failed submission retains its proof for retry.

Use a stable directory for the CUDA-enabled release executable, NVRTC 12.x DLLs, and daily state. In an elevated PowerShell session on the workstation, from a checkout or extracted v0.7.26 Windows CUDA release:

```powershell
$Binary = 'C:\path\to\cuda-release\ecdlp.exe'
$NvrtcBin = 'C:\path\to\cuda-nvrtc\bin'
$Daily = 'C:\path\to\persistent\daily'
New-Item -ItemType Directory -Force -Path $Daily | Out-Null
& $Binary daily init --handle YOUR_HANDLE --out (Join-Path $Daily 'daily.json') --backend cuda --curves ecdlp-36,ss-36,ecdlp-52,ss-52,ecdlp-64,ss-68,ecdlp-80,bn-96,ecdlp-96 --max-seconds 82800 --submit
```

Edit `daily.json` before starting: set `"gpu_threads": 131072`, `"max_points": 4000000`, `"dp_bits": null`, and `"beacon_wait_seconds": 3600`. v0.7.47 generates the 36-bit CPU overrides when initializing a CUDA profile; for v0.7.46, also add `"curve_backends": {"ecdlp-36": "auto", "ss-36": "auto"}`. The CPU overrides avoid the [observed 36-bit CUDA buffer overflows](benchmarks/daily-2026-12-17/README.md) and save the GPU for harder curves. The null distinguished-point setting lets the client choose for each CUDA curve; one high fixed value would starve small-curve collision collection. The initialized 23-hour default and any curve overrides are also capped by the remaining time before UTC midnight. `--submit` is explicit: omit it to keep verified proofs local. The profile can be changed between rounds without losing the saved state, but keep its handle and state directory stable.

Starting in v0.7.26, add `"curve_dp_bits": {"ecdlp-96": 27, "bn-96": 27}` for this four-million-point workstation profile. This preserves the short curves' individual defaults while recording long-search distinguished points eight times as often as their conservative 30-bit default. At the observed RTX 4090 rates, the 12-hour ECDLP-96 and 10-hour BN-96 limits below would produce roughly two million and one million records respectively if neither solves, below the configured point cap and the one-gibibyte checkpoint-file limit. Denser records can shorten the delay between a collision and its detection, at the cost of larger checkpoints and more host work. A BN-96 cubic-orbit solve completed at 27 distinguished bits after 12.658 hours of compute; the shorter example budgets below have not been benchmarked as a pair. Keep the same setting when resuming an existing checkpoint: the solver rejects a changed distinguished-point mask rather than mixing incompatible records.

Version 0.7.25 can give both long 48-bit searches time in one UTC round. For example, add `"curve_max_seconds": {"ecdlp-36": 600, "ss-36": 600, "ecdlp-52": 600, "ss-52": 600, "ecdlp-64": 600, "ss-68": 600, "ecdlp-80": 600, "ecdlp-96": 43200, "bn-96": 36000}`. This reserves at most 70 minutes for the seven shorter curves, 12 hours for ECDLP-96, and 10 hours for BN-96, leaving 50 minutes for startup and submission. A curve that finishes early passes its unused time to the next job. `daily status` shows the selected budget for each curve. Later curves still depend on the earlier jobs ending before UTC midnight, so adjust the allocations using measured signed solves. Changed budgets affect future launches; they do not interrupt an already-running child.

Development builds after v0.7.64 persist each solver attempt's start time and reserved budget. If the daily parent exits while a CUDA child is still running, its proof lock keeps the runner from starting another CUDA curve on the same device. Once that lock releases without a proof, the runner charges elapsed time up to the reservation and makes the unused time available for another checkpointed attempt. A backward clock jump or an older state file without a recorded start retains the conservative full charge. A deterministic field-log attempt is not repeated after such recovery because it may already have exhausted its fixed trial sequence.

To give each long search a full first-priority window on alternating days, keep `bn-96` before `ecdlp-96` in `curves` and add the same nine IDs in `alternate_curves` with just those two swapped. For the example above:

```json
"alternate_curves": ["ecdlp-36", "ss-36", "ecdlp-52", "ss-52", "ecdlp-64", "ss-68", "ecdlp-80", "ecdlp-96", "bn-96"]
```

December 19, 2026 uses the base order; December 20 uses the alternate. Every selected job stays in the daily state, and the chosen order depends only on its UTC date, so a restart does not change priority mid-round. The current GPU profile's measured BN-96 and ECDLP-96 individual solves took 12.658 and 15.038 hours; trying BN-96 first every day can leave ECDLP-96 with too little time. Alternation improves access to a full window, not the speed or chance of either stochastic search. An older executable that does not recognize this field will reject the configuration; deploy the updated executable before adding it to a running profile.

Version 0.7.43 and later can set `"table_fill_percent": 75` inside an `ecdlp-80` prepared-job object to store more public endpoints in the same table allocation. Omit it for the existing 50% table and cache. A higher-fill table needs a new cache path and a complete public rebuild; use `cuda-prepare-table` before the UTC round. One [complete signed same-target comparison](benchmarks/daily-2026-12-16/ecdlp-80-precomputed-fill75.json) finished faster at 75%, but each fill level had only one stochastic solve, so this is not yet a reliable speed ranking.

The repository's [workstation supervisor](../scripts/workstation-daily.ps1) adds the NVRTC directory to the process path and restarts the native runner after a process failure. [Its installer](../scripts/install-workstation-daily.ps1) registers an unlimited-duration Windows startup task under SYSTEM, then starts it immediately. That account is suitable only on a workstation where CUDA has been tested from a SYSTEM task and the directory is protected from other users. The RTX 4090 validation workstation has run its CUDA tasks this way. Install with:

```powershell
Copy-Item scripts/workstation-daily.ps1 (Join-Path $Daily 'workstation-daily.ps1')
& scripts/install-workstation-daily.ps1 -Binary $Binary -Config (Join-Path $Daily 'daily.json') -NvrtcBin $NvrtcBin -Supervisor (Join-Path $Daily 'workstation-daily.ps1')
& $Binary daily status --config (Join-Path $Daily 'daily.json')
Get-ScheduledTask -TaskName ecdlp-live-daily-workstation
```

The task runs immediately and again after reboot. The runner's own lock prevents overlapping instances, while its state and curve checkpoints allow it to resume after a restart. The supervisor log and runner stdout/stderr are in `$Daily`; per-curve logs, proofs, checkpoints, and receipts are under `$Daily/daily-state/YOUR_HANDLE/YYYY-MM-DD/`. Inspect `daily status` to see the active job and whether its proof lock is held. To stop or upgrade, run `& scripts/stop-workstation-daily.ps1 -PlanOnly` to review the exact task and process IDs, then `& scripts/stop-workstation-daily.ps1`. Task Scheduler alone can stop the PowerShell supervisor while leaving its native solver child running. After stopping, use `Unregister-ScheduledTask -TaskName ecdlp-live-daily-workstation -Confirm:$false` to remove the task if needed.

If you stage a new task action while an older daily supervisor is still running, pass both the **old executable and old configuration** to the stop helper; its default selection follows the new action and cannot identify the old process tree. `scripts/cutover-workstation-daily.ps1` requires every job in both the running and replacement profiles to be submitted or budget-exhausted, with no held lock or solver child, before it stops the old tree and starts the staged action. A saved proof awaiting submission and a stopped job with unused budget keep the old runner in place. Start with `-PlanOnly`; the report shows the exact old process IDs and any unfinished curves. Supply `-RunningBinary OLD_EXE -RunningConfig OLD_CONFIG -ExpectedUtcDate YYYY-MM-DD` for the actual cutover. It refuses a stale date or a window within ten minutes of midnight UTC, and leaves active solves untouched.

For a CPU-only profile on a measured Windows machine, the supervisor installer accepts optional `-AffinityMask 65535` (hex `0x0000ffff`, logical CPUs 0–15). The supervisor applies it before starting the native runner; Windows passes it to the runner and its solve children, including after a task restart. The RTX 4090 workstation's [one-target SS-128 comparison](benchmarks/ss128-affinity-2026-12-19/README.md) measured a 7.505% higher effective trial rate with 16 workers and this mask. Processor numbering differs by machine, so check the intended CPUs locally. The default mask `0` leaves Windows scheduling unchanged. Keep the GPU profile unrestricted unless its own complete solves establish a benefit.

The v0.7.24 daily runner can use the verified `cuda-precomputed` route for selected curves with a reusable public table. Add this optional field to the same profile, for example:

```json
"prepared": {
  "ecdlp-80": {
    "table_cache": "../public-tables/ecdlp-80-b29-dp12.bin",
    "table_bits": 29,
    "dp_bits": 12,
    "gpu_threads": 65536,
    "build_seconds": 1800,
    "search_seconds": 1800
  }
}
```

The cache path is relative to `daily.json` unless absolute. The first run builds and atomically saves the public table if it is absent; later runs verify its identity and digest before loading it. A wrong or corrupt cache stops that curve without trusting its contents. The daily runner still verifies the signed beacon and proof, keeps the saved proof on submission failure, and advances to the next curve if a prepared search ends without a proof. The prepared job has a bounded search and no partial-search checkpoint; its reusable public table is the durable precomputation. ECDLP-96 and BN-96 continue to use checkpointed CUDA rho. The [full-size ECDLP-80 cache validation](validation-precomp80-cache-2026-12-14.json) confirms a complete signed solve after reload, but one repeated target does not establish a future daily time. A separate [signed daily integration check](validation-daily-prepared-2026-12-14.json) built and reloaded a small public table, reused a saved proof, and rejected a corrupt cache without submission.

### Give the ECDLP-96 public table a dedicated build window

The 2²⁹-endpoint ECDLP-96 public table is a multi-day GPU job on one RTX 4090.
If the daily ECDLP-96 and BN-96 searches occupy most of every UTC day, the
bounded public-table scheduler can save partial snapshots but will make little
progress. A temporary short-curve daily profile, excluding ECDLP-96 and BN-96,
can leave the rest of the day for the reusable table. Keep the record sprint,
Char3 sprint and SS-128 CPU task on their separate schedules. Switch the daily
runner only after its current long-search child has finished and its process
tree has been checked by the [guarded cutover helper](../scripts/cutover-workstation-daily.ps1).
The helper also checks the running profile, so a stopped job with unused
budget or a proof still awaiting submission cannot be discarded by switching
to the short-curve profile.
The daily state can report jobs from earlier profiles; each handoff check
considers only the curves named in its own profile and rejects a missing or
duplicate selected job.

`workstation-precompute-p96.ps1 -CampaignMode` waits for every job in that
short-curve profile to finish, checks sprint tasks named with
`-GuardTaskNamesCsv`, and refuses to start
while another `ecdlp.exe` process owns the NVIDIA GPU. It still requires enough
free GPU memory and disk, keeps alternating checksummed partial snapshots, and
stops before the next 23:55 UTC sprint. Run `-PlanOnly` first; its
`participant_gpu_pids` field should be empty before an actual build. The
optional `-ScheduledCampaignTrigger` accepts the 19:10 and 20:10 Eastern
Task Scheduler triggers and skips whichever one is not in the 00:00 UTC hour,
so the start follows daylight-saving changes. After the full cache is verified,
restore the long daily profile and test a complete signed ECDLP-96 target with
`cuda-precomputed` before claiming any online performance gain.

On the Eastern-time workstation, the
[campaign activation helper](../scripts/activate-workstation-p96-campaign.ps1)
updates the existing precomputation task only after the short-curve daily
profile is installed and the previous GPU child has exited. Supply the staged
worker script, executable, short-curve config, table path, NVRTC directory and
a backup directory; use `-PlanOnly` first. A safe plan requires the existing
task to be `Ready`, every short-curve job to be terminal, sprint guard tasks to
be `Ready`, and no participant GPU PID. Applying the plan saves the old task
XML before installing the two daily triggers. If the update fails, it attempts
to restore that backup. The helper never stops a running task or solver process.

Version 0.7.25 can select the six-point BN-96 CUDA walk in the same profile with `"cuda_orbits": {"bn-96": "cubic"}`. The daily runner passes `--cuda-cubic-orbit` only for BN-96 and uses a distinct checkpoint, so a prior full-point search remains intact. ECDLP-80/96 may likewise opt into `"negation"`; they also receive separate checkpoints. The BN-96 orbit passed device arithmetic and distinguished-point continuation checks, then completed a [signed December 17 daily solve](benchmarks/bn96-2026-12-17/README.md) after 12.658 hours on the RTX 4090. A matched end-to-end speedup over full-point rho remains unmeasured. Leave the setting absent if you prefer the separate full-point checkpoint route.

Starting with v0.7.104, plain and negation-orbit CUDA L2 jobs use two interleaved walk batches per device thread by default. The workstation's ECDLP-80 L2 job exercises this path on signed daily targets. Set `ECDLP_CUDA_WALKS_PER_THREAD=1` in the runner environment to select the previous one-batch kernel. BN-96 cubic-orbit jobs and prepared-table ECDLP-96 jobs keep their separate kernels. The walk and distinguished-point checkpoint formats do not change.

To test the specialized ECDLP-96 arithmetic on a complete signed daily solve, add `"cuda_p96_special": true` to a CUDA profile containing `ecdlp-96`. The runner sets the option only on that curve's child; it keeps the same checkpoint path, walk, and distinguished-point representation. Device arithmetic and walk equivalence are checked before the search. This option has not yet completed an original signed target, so compare its full solve and proof with the standard CUDA route before making it a default. An older daily executable rejects the new field; deploy the matching release before using an edited profile.

The [prepared-table record sprint](record-sprint.md) remains a separate midnight path. Coordinate its GPU use with this profile before running both. The machine can run only one long GPU search at full speed. For a fresh machine, run [CUDA hardware checks](technical.md#nvidia-cuda-development) first, then start the daily task.

If a separate sprint uses the same handle and round, its **verified proof** can be placed at the daily runner's exact proof path while the daily runner is stopped. On restart, the runner re-verifies and reuses that proof, so it spends no GPU time solving the same curve again. Never overwrite a different saved proof or bypass the proof lock. Version 0.7.38 also reconciles an HTTP 409 against the published proof bundle identified by `existingId`, requiring an exact match of the signed proof before marking its receipt submitted. This covers accepted sprint proofs absent from the daily leaderboard response. A proof that the sprint did not produce remains a normal daily fallback job.

## Run SS-128 with certified logs on the CPU

Three accepted [SS-128 signed solves](benchmarks/ss128-nfs-2026-12-13/audited-result.json) reused one expensive, certified native factor-base logarithm campaign. If you have the matching complete field-log directory, run a separate CPU profile alongside the nine-curve CUDA profile:

```powershell
./ecdlp.exe daily init --handle YOUR_HANDLE --out ss128-daily.json --backend auto --curves ss-128 --threads 8 --max-seconds 7200 --submit
```

Add this object to `ss128-daily.json`, using the actual certified log directory on your machine:

```json
"field_logs": {
  "ss-128": {
    "logs": "C:/path/to/certified/field-logs",
    "trials": 10000000,
    "attempt_seconds": 3600
  }
}
```

Then start `./ecdlp.exe daily run --config ss128-daily.json`, or install a separate startup task with `daily schedule --config ss128-daily.json --install`. The runner checks the signed daily beacon, replays and checks the certified logs, attempts at most the configured trials and seconds, verifies any completed proof, and retains it if submission needs a retry. An exhausted bounded target search stops for that date rather than repeating the same deterministic trials. The existing proof and process locks prevent duplicate work after a crash; deterministic field-log trials are not repeated after an abandoned daily attempt. Omit `--submit` to retain proofs locally.

If you also have the matching certified factor base, prepare an optional answer cache once with `./ecdlp.exe sieve prepare-descent --logs C:/path/to/certified/field-logs --factor-base C:/path/to/matching/base.json --directory C:/path/to/ss128-cache --max-nodes 0 --threads 8 --seconds 3600`. Then add `"descent_directory": "C:/path/to/ss128-cache"` beside `"logs"` in the `ss-128` object above. The zero-node setting caches verified field answers, including the fixed generator pairing image, while retaining the parallel large-field search; it registers no recursive descent jobs. The first generator search and the certified log replay still cost time. Keep one CPU profile per cache because the workspace has an exclusive lock.

For a separately verified relation-graph certificate, add `"log_extension": "C:/path/to/extension.json"` beside `"logs"`. The daily runner and Windows preloader both replay it before searching; an invalid or mismatched certificate fails instead of falling back to unverified values. The [RTX 4090 SS-128 comparison](benchmarks/ss128-qthird-extension-2026-12-23/README.md) completed eight original signed solves across four targets with and without a 10,611-ideal extension. The extended route won three pairs, but the small retrospective sample does not predict a live site-clock result. Keep the base-only daily configuration available as a fallback if preload fails.

Version 0.7.37 can move the full certificate replay before the signed beacon becomes available. Start a separate `solve` process before midnight UTC with `--preload-field-logs`, an explicit next-day `--date`, and the **exact proof path the daily profile will use**. For the example profile above, the path is `daily-state/YOUR_HANDLE/YYYY-MM-DD/ss-128-ROUND-YOUR_HANDLE.json`, where `ROUND` comes from `./ecdlp.exe daily status --config ss128-daily.json --date YYYY-MM-DD`. Create the date directory first. Add `--field-logs C:/path/to/certified/field-logs --sieve-descent C:/path/to/ss128-cache --threads 8 --sieve-trials 10000000 --preload-seconds 600 --beacon-wait-seconds 1200 --max-seconds 3600`. The process holds that proof's existing lock during preload and beacon wait, so the daily runner does not duplicate its search. Once it writes a verified proof and releases the lock, the daily runner checks and submits it through its normal durable receipt path. If the preloader releases its lock without a proof, the runner detects this and starts its regular fallback. Keep the daily task running for crash recovery and submission. The preloader performs every original source, rank and field-log check; it moves work earlier rather than removing it. The [signed historical validation](benchmarks/ss128-preload-2026-12-15/audited-result.json) is not a live midnight performance result.

On a Windows workstation, `scripts/install-workstation-ss128-preload.ps1` registers a one-time SYSTEM task 15 minutes before a specified UTC round. It reads the existing daily profile, verifies the round and exact proof path with the selected executable, and passes the profile's certified logs, cache, threads and trial count to `scripts/workstation-ss128-preload.ps1`. First run the installer with `-PlanOnly` to inspect the date, round, paths and local trigger time; then repeat without `-PlanOnly` to register it. For example:

```powershell
$nextUtc = [DateTime]::UtcNow.Date.AddDays(1).ToString('yyyy-MM-dd')
$args = @{
    Script = '.\scripts\workstation-ss128-preload.ps1'
    Binary = 'C:\path\to\ecdlp.exe'
    Config = 'C:\path\to\ss128-daily.json'
    Date = $nextUtc
}
.\scripts\install-workstation-ss128-preload.ps1 @args -PlanOnly
.\scripts\install-workstation-ss128-preload.ps1 @args
```

The task keeps the daily runner's proof lock through preload and beacon wait, writes separate preloader logs in that round's state directory, and verifies the finished proof. The daily runner remains responsible for durable site submission. The one-time trigger avoids a daylight-saving shift. An already existing task of the same name is rejected rather than overwritten.

When the parent reaches a field-log job whose preloader still owns the proof lock, it now watches that lock for up to 60 seconds (25 ms polling for the first ten seconds, then 250 ms). If the preloader finishes, the parent verifies and submits its saved proof immediately under the lock. A missing proof still follows the existing fallback and 30-second recovery sweep. On December 21–23, the SS-128 proof files were ready at 00:00:12.800, 00:00:23.113 and 00:00:01.906 UTC, but the site's receipts were all near 00:00:30; this handoff change targets that observed delay. The next live signed solve must establish its actual site-clock effect.

To keep this ready every day, install `scripts/workstation-ss128-auto-preload.ps1` once. Its recurring local-noon SYSTEM task checks the next UTC round and creates that round's one-time preloader if absent. Running it with `-Install` also ensures the immediate next round is scheduled, even when installation happens after noon. It checks an existing task's date, start time, executable, configuration, script, CPU affinity and account rather than replacing it. Re-run `-Install` after changing the released executable or profile; an already scheduled round must finish or be explicitly removed before switching its executable. For example:

```powershell
$args = @{
    Script = '.\scripts\workstation-ss128-preload.ps1'
    Installer = '.\scripts\install-workstation-ss128-preload.ps1'
    Binary = 'C:\path\to\ecdlp.exe'
    Config = 'C:\path\to\ss128-daily.json'
}
.\scripts\workstation-ss128-auto-preload.ps1 @args -PlanOnly
.\scripts\workstation-ss128-auto-preload.ps1 @args -Install
```

The controller recalculates the one-time start in UTC each day, so local daylight-saving changes do not shift the preloader relative to the round. It skips a round if less than two minutes remain before its preload time and schedules the following day; the daily runner remains the fallback. The controller records the selected executable path, so retain that binary until the controller is updated. Use the optional measured `-AffinityMask` on both installs when applicable.

The preloader installer also accepts optional `-AffinityMask 65535` for the tested workstation CPU profile. It validates the mask in `-PlanOnly`, records it in the plan, and passes it to the one-time task. Use the same mask for that CPU profile's daily supervisor so its fallback solve inherits the same placement. Omit the option on machines without a measured affinity benefit.

The field-log bundle is specific to its finite field and polynomial setup; a wrong or incomplete bundle is rejected by the solver. The logs are large, and the relation collection, matrix and log construction took substantial unmeasured precomputation. These three solves do not establish a predictable daily success rate. They use CPU cores while the GPU profile runs, so measure throughput if the GPU host is CPU constrained. SS-192 and larger fields have no completed comparable log bundle yet.

## Why the CUDA profile stops at nine curves

The site's roughly 34-bit SS-128 and 42-bit SS-192 work estimates refer to finite-field NFS attacks. The native CPU sieve path has certified precomputed logs for one SS-128 field and has [solved December 13](benchmarks/ss128-nfs-2026-12-13/audited-result.json), [December 14](benchmarks/ss128-nfs-2026-12-14/audited-result.json) and [December 15](benchmarks/ss128-nfs-2026-12-15/audited-result.json) signed targets with bounded smooth-lift searches. It still lacks general individual descent, so these results do not establish a predictable daily SS-128 solve time. The CUDA profile does not use field logs; its nine curves are those with supported GPU routes. SS-192 has no complete NFS log campaign or signed solve. The curve and Tate/Fp² rho routes for SS-128/192 require roughly 2^63/2^95 group operations before constants and are not practical replacements.

Version 0.7.29 adds optional `curve_backends` overrides for profiles that need different methods on different supported curves. For example, a CPU comparison profile can choose `"curve_backends": {"ecdlp-80": "word-seeded-negation", "ss-68": "mov"}` while retaining a default `"backend": "auto"` for its other curves. The runner validates every effective route and stores its checkpoint separately. Select a live daily method using completed signed solves, not a kernel rate alone.

## Try the whole workflow offline

Use the included signed historical beacon and leave submission disabled:

```powershell
./ecdlp.exe daily init --handle offline_test --out offline.json --curves ecdlp-36,ss-36 --threads 2 --max-seconds 30
./ecdlp.exe daily run --config offline.json --once --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
./ecdlp.exe daily status --config offline.json --date 2026-12-06
```

Repeating the same run verifies and reuses its saved proofs. `--once` exits after that round and returns a nonzero status if any chosen puzzle or enabled submission did not finish. The process test `python scripts/test_daily.py --binary PATH_TO_EXECUTABLE -v` covers actual offline solves, independent signature verification, duplicate launches, hard parent crashes, durable budgets, proof reuse and inert scheduler generation. It does not install jobs or publish proofs.
