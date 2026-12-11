# ecdlp-live

Use your computer to solve the public mathematics challenges at [ecdlp.live](https://ecdlp.live/how-it-works), check your answers, and submit proof of your work to its leaderboard.

This program runs on your computer. It can use your CPU, and an optional CUDA build can use an NVIDIA GPU. You do not need to understand elliptic-curve mathematics to take part.

This walkthrough explains the ideas and takes you through your first submission. The [technical guide](docs/technical.md) contains the algorithms, tuning options, checkpoint formats, test results, and release instructions.

## Current benchmarks

**Actual daily curve solves on an Intel Core Ultra 7 155H laptop, Windows 11 x64, 22 CPU workers, published v0.7.1 CPU build.** Measured December 9, 2026, using the December 6–8 project challenges. Every completed proof passed the native verifier and an independent Python signature check.

| Curve | Median complete solve time | Fastest method in this sample |
| --- | ---: | --- |
| `ecdlp-36` | 0.048 s | `auto` |
| `ecdlp-52` | 0.224 s | `auto` |
| `ecdlp-64` | 15.958 s | `auto` |
| `ss-36` | 0.040 s | `auto` |
| `ss-52` | 0.341 s | `auto` |

Each median covers three completed daily challenges and includes process startup, setup, search, signing and proof output. The small-curve comparison contains **75 verified solves** across five methods. The small-curve `auto` algorithm is unchanged from v0.7.0. Daily targets, search luck and laptop conditions affect the results; future solves can take longer.

On the **December 9 UTC** challenges, v0.7.2 also completed fresh `auto` solves of all five small curves. The [December 9 record](docs/benchmarks-2026-12-09-v0.7.2.md) retains exact timings, executable identity and proofs.

The published **v0.7.7 Windows CPU archive** solved all five **December 10 UTC** daily targets with `auto`: `ecdlp-36` 0.045 s, `ecdlp-52` 0.562 s, `ecdlp-64` 25.656 s, `ss-36` 0.060 s and `ss-52` 0.294 s. All five signed proofs passed native and independent checks. The [v0.7.7 record](docs/benchmarks-2026-12-10-v0.7.7.md) preserves the downloaded archive identity, binary hash, conditions and proofs. Earlier runs of the same targets with [v0.7.3](docs/benchmarks-2026-12-10-v0.7.3.md), [v0.7.4](docs/benchmarks-2026-12-10-v0.7.4.md) and [v0.7.5](docs/benchmarks-2026-12-10-v0.7.5.md) are retained. One run per version does not establish a version speedup or replace the three-day method comparison above.

The published **v0.7.8 Windows CPU archive** also solved all five **December 10 UTC** daily targets with `auto`: `ecdlp-36` 0.042 s, `ecdlp-52` 0.620 s, `ecdlp-64` 31.085 s, `ss-36` 0.062 s and `ss-52` 0.318 s. Every signed proof passed both verification paths. The [v0.7.8 record](docs/benchmarks-2026-12-10-v0.7.8.md) preserves the exact packaged executable and proofs. These single runs do not establish a performance change from v0.7.7.

The published **v0.7.9 Windows CPU archive** solved the five **December 11 UTC** small curves in 0.056–8.943 s on the laptop. Separately, the published **v0.7.9 CUDA archive** solved all five in 7.095–19.235 s and **ECDLP-80 in 5 m 1 s** on one RTX 4090. Every signed proof passed native and independent checks. The [CPU](docs/benchmarks-2026-12-11-v0.7.9.md) and [RTX 4090](docs/benchmarks-2026-12-11-v0.7.9-cuda.md) records preserve the individual times, executable hashes, conditions and proofs. These are single daily solves on different machines, not a general CPU/GPU speedup comparison.

The same v0.7.5 CPU build also solved the original **December 10 ECDLP-80** challenge with `auto` in **31 m 14 s** (1,873.906 s) within a one-hour budget. Its signed proof passed both checks. This is one fresh run, so it is a completed solve rather than a method or version speedup comparison. The [ECDLP-80 record](docs/benchmarks-80-2026-12-10-v0.7.5.md) retains the exact executable hash, conditions and proof.

A separate matched **ECDLP-80** comparison used the December 8 challenge on the same laptop with an earlier v0.7.1-dev CPU build. Both methods finished and their proofs verified:

| Method | Complete solve wall time |
| --- | ---: |
| `auto` | 43 m 8 s |
| `crandall` | 4 h 59 m 22 s |

These are one run per method on one target, with `auto` first. They favor `auto` for this sample; search luck, scheduling and laptop conditions prevent a universal ranking. The [full ECDLP-80 record](docs/benchmarks-80-2026-12-08.md) retains exact timings, build identity and signed proofs. It is separate from the small-curve medians above.

Two historical **ECDLP-80** proofs record **1 h 44 m 55 s** and **2 h 11 m 19 s** of solver compute time. Their original wall times and exact build hashes were not retained, so they remain separate historical evidence.

See the [running benchmark record](docs/benchmarks.md) for all method comparisons, signed proofs, exact build details and reproduction commands. Only completed actual curve solves earn benchmark timings.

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

The optional [daily runner](docs/daily.md) remembers your handle and resource preferences, then attempts puzzles each midnight UTC. Automatic submission requires an explicit opt-in. The guide explains setup, progress, startup scheduling and an offline practice run.

## 1. Get the program

The easiest route is a ready-made download from [GitHub Releases](https://github.com/jgajek/ecdlp-live/releases). Choose the archive for your operating system and processor, extract it, and open a terminal in the extracted folder. Release downloads cover Windows x64 (`.zip`) and Linux x64 (`.tar.gz`), with CPU and CUDA variants for each. macOS is no longer included in CI or release builds.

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

The v0.7.9 build understands all 40 challenges listed by the live project on December 10, 2026. The v0.7.3 release understands 34; version 0.7.0 understands the earlier 22. Being able to attempt a challenge does not mean your computer can finish it in a useful amount of time. The [solver catalog](docs/solvers.md#current-curve-catalog) lists the available routes and their limits.

| Challenge | A useful starting expectation |
| --- | --- |
| `ecdlp-36`, `ss-36` | Small puzzles for learning the workflow. |
| `ecdlp-52`, `ss-52` | Good next steps after your first successful submission. |
| `ecdlp-64` | More work; measure performance on your machine. |
| `ecdlp-80` | Verified daily solves took 31 m 14 s and 43 m 8 s on this laptop; other one-hour attempts did not finish. Allow for wide variation between targets and runs. |
| `ecdlp-96` and the larger challenges | Supported for experiments, but a full solve may be far beyond a practical local run. |

The numbers in the small challenge names describe their approximate size in **bits**. More bits mean many more possibilities. With this kind of search, adding two bits roughly doubles the expected work, even before differences between curves and implementations are considered.

Search time also depends on hardware, cooling, and chance. The [running CPU benchmark record](docs/benchmarks.md) compares actual project challenges with verified proofs and retains the exact build and machine details. Past solve times cannot predict exactly when two useful search paths will meet. A run taking longer than average is not by itself a sign that something is wrong.

Version 0.6.0 adds `eccp-109`, `ss-192`, `ss-256`, and `mnt4-126`. All four have native CPU search; the two new supersingular curves also support the explicit MOV method. These larger puzzles are experimental targets. Use v0.6.0 or later for these additions.

Current releases also include `curve125`, `eccp-131`, `secp144k1`, `brainpoolp256r1`, `p521`, `ed448`, `fourq`, `ss-320`, `ss-384`, `cp3-240`, `mnt6-159`, `bn-96`, `mnt6-124`, `bls12-184`, `ss-512`, `mnt4-298`, `bls12-256`, and `bls24-509`. The latest six have native CPU search, and SS-512 has a native Tate/Fp2 route. Their large field logarithms still need substantial algorithm work. None of those six has a demonstrated practical full solve on this laptop. Version 0.7.5 adds fixed-width CPU search for Ed448 and fixed-width, batched extension-field arithmetic with negation-aware search for FourQ. See the [current curve support](docs/solvers.md#current-curve-catalog).

List the supported challenges with:

```powershell
./ecdlp.exe curves
```

The full [challenge and implementation reference](docs/technical.md#supported-challenges) explains which search methods are available and their limits.

## 5. Manage a longer CPU search

The CPU is your computer's general-purpose processor. The program uses all available logical CPU threads by default: it runs several search workers at once. To leave more capacity for other work, choose a smaller number with `--threads`.

For example, this attempts the 80-bit challenge with four CPU threads and a one-hour budget. The budget is in seconds:

```powershell
./ecdlp.exe solve --curve ecdlp-80 --handle YOUR_HANDLE --threads 4 --max-seconds 3600
```

For ECDLP-80 and ECDLP-96, `--backend word-negation` selects an experimental CPU search that treats a point and its negative as one search location. It keeps a separate checkpoint from the normal search. The [technical guide](docs/technical.md#ecdlp-80) explains the method; completed daily solves are required before making a speed claim.

`--backend word-seeded` is another experimental 80/96-bit CPU option. It records each walk's starting point and reconstructs the arithmetic needed for a proof only when two walks meet. This avoids updating two large coefficients on every search step. It has its own checkpoint and needs verified full solves before it can replace the default.

Keep the computer awake while it searches. Heavy computation can keep its fans running and reduce its responsiveness.

Longer searches save **checkpoints**: files containing useful search progress. A checkpoint is different from a proof. It lets a search continue; it does not establish that you have solved the puzzle.

The default CPU searches for all except the five smallest challenges save checkpoints every five minutes and when their time budget ends. The general-purpose reference search (`--backend generic`) and the CUDA search also support checkpoints. The fast default methods for the five smaller challenges do not support checkpoints or a time budget. If you need a bounded small-curve attempt, select `--backend native`.

When a budget ends without a solution, the program reports that it stopped and where it saved progress. This is not a completed proof. Setup, finishing the current calculations, and saving progress can make a run exceed its stated time budget. Repeat the command for the **same day** to continue. If UTC midnight has passed, add the original date, for example `--date 2026-12-06`, so you resume that day's puzzle rather than start the new one.

Only some search progress is saved; active paths restart when you resume. An abrupt stop can lose work since the last checkpoint. Do not run two processes against the same checkpoint. CPU and GPU checkpoint files are separate and cannot be exchanged. The [checkpoint reference](docs/technical.md#all-curve-backends) explains the limits and recovery details.

## 6. Try an NVIDIA GPU

A GPU is a processor designed to perform many calculations at once. **CUDA** is NVIDIA's system for running this kind of work on its GPUs. The optional CUDA build can search `ecdlp-36`, `ecdlp-52`, `ecdlp-64`, `ecdlp-80`, `ecdlp-96`, `ss-36`, and `ss-52`.

You need a CUDA-enabled build of this program, a compatible NVIDIA GPU and driver, and CUDA 12.x NVRTC runtime libraries. CUDA Toolkit 12.x supplies them; the [NVIDIA setup guide](docs/technical.md#nvidia-cuda-development) also describes the smaller runtime-only option. An ordinary CPU download does not gain GPU support just because an NVIDIA card is installed.

**CUDA support is still experimental.** The published v0.7.9 build passed hardware checks on an RTX 4090 and produced six independently verified original daily proofs, including ECDLP-80. See the [actual-solve record](docs/benchmarks-2026-12-11-v0.7.9-cuda.md). Multi-GPU, cluster GPU throughput and ECDLP-96 complete solves remain unvalidated.

With the CUDA build and toolkit installed, start with its hardware check:

```powershell
./ecdlp.exe cuda-check --device 0
```

`--device 0` selects the first NVIDIA device. If the checks pass, measure a short test run:

```powershell
./ecdlp.exe bench-cuda --curve ecdlp-80 --seconds 30 --device 0
```

This benchmark uses a test puzzle and does not submit anything. The included `scripts/test-cuda.ps1` runs a broader set of hardware checks, benchmarks, and a historical proof test; instructions are in the setup guide.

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

Cluster support currently covers the same seven curves as the CUDA backend. Process tests exercise enrollment, shared solves, assignment changes and crash recovery using the CPU diagnostic backend; real NVIDIA and multi-machine performance still need validation. The [cluster guide](docs/cluster.md) covers passwords, offline practice, recovery, saved settings and manual deployment.

## Where to go from here

For an older day's puzzle or a run without network access, see [offline and historical solves](docs/technical.md#offline-and-historical-solves). Those runs require a complete, signed copy of the day's random data; an example is included in the repository and release archives.

For implementation details, tuning, benchmarks, validation coverage, release maintenance, and source provenance, see the [technical guide](docs/technical.md). This tool builds on the project's [upstream cryptographic code](https://github.com/grittygrease/ecdlp.live), with its exact source revision recorded there.

The [solver guide](docs/solvers.md) explains which search methods apply to each curve. All searches run natively. Larger curves have a fixed-width CPU engine; supersingular curves also support a method that moves the puzzle into another mathematical system and uses a collision search there. An experimental [sieve pipeline](docs/sieve.md) can instead use certified precomputed field logarithms for small smooth targets. It has recovered a known SS-36 answer, but complete NFS/TNFS algorithms and practical solutions to the largest challenges remain unfinished.

For sieve development, the client can divide a search into non-overlapping parts for CPU workers, save each part's progress, and combine the checked results. The [collection walkthrough](docs/sieve.md#parallel-physical-grid-batches) covers setup, resume, status and verification. An optional [special-q mode](docs/sieve.md#fitting-special-q-root-strips) fits each search to the supported coordinate limits before starting work.

Development builds can try both number-field sides of an existing logarithm database. A [reusable descent workspace](docs/sieve.md#use-recursive-descent-from-a-field-or-curve-target) resolves missing pieces as a target search needs them and saves checked work and completed answers, so repeated requests can skip the search. Practical solvers for the larger supersingular curves remain unfinished.

See the [v0.7.9 release notes](docs/releases/v0.7.9.md) for changes and validation limits. NVIDIA workstation users can follow the [packaged CUDA test walkthrough](docs/technical.md#nvidia-cuda-development) to check their hardware and collect results without submitting anything.
