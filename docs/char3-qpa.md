# Native characteristic-three QPA

This optional CPU backend is an integration of [gevermann's MIT-licensed
characteristic-three QPA solver](https://github.com/gevermann/ecdlp-live-toolkit/tree/7f046cb43e0ee8781ef7ef40f884f5c9a0c8c0c2/solvers/char3).
The imported arithmetic, relation, matrix and descent source is in
[`third_party/gevermann/char3`](../third_party/gevermann/char3). One worker
guard was moved to namespace scope for Clang/MSVC linkage; the original bytes
remain available in the import commit. The local C++ bridge and Rust proof
integration are separate code. The original author's
[license and credit](../third_party/gevermann/README.md) remain with the source.

Tagged release CPU and CUDA binaries include this feature. For a source build,
use `--features char3-qpa` (and optionally `cuda`). On Windows this requires a
C++20-capable Clang toolchain; set `CXX=clang++`. A QPA factor base is public
and reusable for all rounds of one curve:

```text
ecdlp char3-prepare --curve char3-97 --field-logs C:\ecdlp\char3-97.fb --threads 12
ecdlp char3-preload --curve char3-97 --field-logs C:\ecdlp\char3-97.fb --threads 12
ecdlp solve --curve char3-97 --backend auto --field-logs C:\ecdlp\char3-97.fb --handle YOUR_HANDLE --threads 12
ecdlp verify proofs\char3-97-ROUND-YOUR_HANDLE.json
ecdlp submit proofs\char3-97-ROUND-YOUR_HANDLE.json
```

For a live daily start, launch the prepared solver a few minutes before UTC
midnight with tomorrow's explicit UTC date:

```text
ecdlp solve --curve char3-163 --backend auto --field-logs C:\ecdlp\char3-163.fb --handle YOUR_HANDLE --threads 12 --date YYYY-MM-DD --preload-field-logs --beacon-wait-seconds 1200
```

It checks the public table and generator-log cache before the signed beacon,
holds the proof lock while waiting, then solves only after verifying the
beacon. The target descent still runs after beacon arrival. Verify and submit
the saved proof promptly; this command does not submit it automatically.

Use `char3-163` and a separate table path for the other curve. `char3-prepare`
refuses to overwrite an existing final table. It holds an OS lock, writes to
`<table>.building`, checks the completed table, and publishes the final path
only after preparation succeeds. A killed preparation leaves a staging file
that the next locked preparation removes. The `.glog` sidecar caches the
generator's finite-field log; `char3-preload` can rebuild it before the next
beacon. Interrupted factor-base construction restarts from the beginning.
Target individual-log descent is implemented; it is currently a single-process
CPU operation without a checkpoint.

## Automatic Windows daily submissions

The release archive includes
[`workstation-char3-sprint.ps1`](../scripts/workstation-char3-sprint.ps1)
and an [example configuration](../scripts/workstation-char3-sprint.example.json).
Build and preload separate public factor bases for both curves first. Copy the
example configuration to a private path on the workstation and set the absolute
executable, table, output, and existing submitting daily-config paths. Fill its
SHA-256 fields from `Get-FileHash` for the executable, each `.fb` file, and
each `.fb.glog` file. Set `version` to the executable's `--version` output.
The script refuses a changed binary or table, so a release upgrade requires a
new checked configuration.

```powershell
.\scripts\workstation-char3-sprint.ps1 -Config C:\ecdlp\char3-sprint.json -ValidateOnly
$first = (Get-Date).Date
if ((Get-Date) -ge $first.AddHours(18).AddMinutes(55)) { $first = $first.AddDays(1) }
.\scripts\workstation-char3-sprint.ps1 -Config C:\ecdlp\char3-sprint.json -Register -FirstLocalDate $first
```

The recurring task starts at 23:55 UTC in either Eastern daylight or standard
time. By default it checks the public tables before the beacon, then solves
and directly submits Char3-97 first, followed by Char3-163. Add `-Parallel`
when registering a new task to start both preloaded solvers before the beacon;
their proof locks and outputs remain separate, and the runner submits
Char3-97 as soon as it finishes while Char3-163 continues. Use `-Prioritize163`
with a serial 16/32-thread configuration to solve and submit Char3-163 first,
then Char3-97. These two modes are mutually exclusive.

The [December 26 parallel comparison](benchmarks/char3-parallel-2026-12-26/README.md)
found slower Char3-97 compute at 16+16, and a later [nine-proof signed
Char3-163 sweep](benchmarks/char3-163-thread-sweep-2026-12-26/README.md)
found a 13.431 s median at 32 threads versus 16.230 s at 16 on the same
i9-14900K workstation target. The current workstation task uses
`-Prioritize163` after a no-submit two-curve rehearsal. Fresh-target site
arrival is still unmeasured. For an existing idle 16+16 parallel task,
`scripts/activate-workstation-char3-priority.ps1 -PlanOnly` checks the exact
old action, pinned executable and public tables, both rehearsal proofs, and
task state before backing up the task XML and changing its action.
Racing two 16-thread Char3-163 solvers was tested on the same signed target;
their [first-proof median was slower](benchmarks/char3-163-race-2026-12-26/README.md)
than one 32-thread solver, so the live task remains serial.

The runner saves each verified proof and
matched site receipt, retries ambiguous submissions using the same proof, and
can be restarted with `-Date YYYY-MM-DD` to recover that day's saved results.
The existing daily runner continues with its other curves. For a no-submission
rehearsal, use `-DryRunBeacon PATH -DryRunDate YYYY-MM-DD` with a complete
archived signed beacon. The [December 24 workstation rehearsal](validation-char3-sprint-2026-12-24/README.md)
verified complete signed target solves; live beacon and submission timing are
still separate measurements.

The signed solve reads and verifies the official beacon, derives the target
using the existing Rust implementation, calls the credited native descent,
and independently checks the returned scalar with Rust original-curve point
arithmetic. It creates a proof only after that check and the normal signature
verifier pass. Windows and Linux CI builds pass; both original December 24
workstation targets completed with separately prepared tables and were accepted
as [proofs #3935 and #3936](validation-char3-qpa-2026-12-24/README.md). These
are two individual signed solves, with the table/cache state documented, not a
matched performance comparison or a guarantee for later targets.
