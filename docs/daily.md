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

The output includes each puzzle's status, consumed budget, attempts, errors and submission receipt. `process_lock_held` says whether a solver currently owns that proof's operating-system lock. A saved process number by itself does not establish that a solver is still alive.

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
./ecdlp.exe daily run --config gpu-daily.json
```

CUDA requires the CUDA-enabled executable and a supported NVIDIA driver/GPU. The v0.7.10 downloads support seven curves through 96 bits; later source builds add `bn-96` as an eighth. The daily runner validates its list against the shared GPU catalog. Larger curves require CPU backends. GPU startup is still per solve: persistent contexts and prewarming remain development work. A second profile is a separate resource allocation; do not start several profiles expecting them to share a budget.

Configuration fields:

| Field | Meaning |
| --- | --- |
| `curves` | Ordered, unique curve IDs from `curves`; one to forty. |
| `backend` | `auto`, `native`, `generic`, `mov` or `cuda`; MOV accepts only supersingular curves. |
| `threads` | CPU workers, 1–1024; `null` lets the executable choose. |
| `device`, `gpu_threads` | CUDA device index and launch size (128–131072). |
| `max_seconds_per_curve` | Each curve's daily compute budget, 1–86400 seconds. |
| `max_points`, `dp_bits` | Distinguished-point limit (up to four million) and optional tuning (1–30); `null` uses the solver's DP default. |
| `orbit` | Native symmetry mode: `none`, `negation`, `endomorphism`. |
| `state_dir` | State location, relative to the configuration file unless absolute. |
| `submit` | Whether verified saved proofs may be published automatically. |
| `beacon_wait_seconds` | How long to retry signed beacon acquisition (1–3600 seconds); each request is bounded. |

Unknown configuration fields are rejected. Time limits are cooperative, with a parent watchdog ten seconds beyond the allocated budget; setup/checkpoint I/O can use that grace period. For current-day runs, a child is also stopped at UTC rollover. After a hard parent crash, its already-running child can continue until its own limit. Proof and checkpoint locks prevent a restarted runner from starting duplicate work. Reserved time is charged conservatively after a crash, so restart never silently grants another full budget. A crash can lose progress since the solver's last checkpoint.

## Try the whole workflow offline

Use the included signed historical beacon and leave submission disabled:

```powershell
./ecdlp.exe daily init --handle offline_test --out offline.json --curves ecdlp-36,ss-36 --threads 2 --max-seconds 30
./ecdlp.exe daily run --config offline.json --once --date 2026-12-06 --beacon fixtures/beacon-2026-12-06.json
./ecdlp.exe daily status --config offline.json --date 2026-12-06
```

Repeating the same run verifies and reuses its saved proofs. `--once` exits after that round and returns a nonzero status if any chosen puzzle or enabled submission did not finish. The process test `python scripts/test_daily.py --binary PATH_TO_EXECUTABLE -v` covers actual offline solves, independent signature verification, duplicate launches, hard parent crashes, durable budgets, proof reuse and inert scheduler generation. It does not install jobs or publish proofs.
