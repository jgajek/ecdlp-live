# Midnight record sprint on the RTX 4090 workstation

The site's all-time clock starts at **00:00:00 UTC**, when the new drand round is released, and stops when the complete submission reaches the site. Our fresh-process workstation measurements are about 33 ms for each 36-bit CPU curve. At the December 11, 2026 snapshot, the all-time records were 205 ms for `ecdlp-36` and 225 ms for `ss-36`. Those two curves are the only current record candidates supported by our measured solve times. The client checks the live record again just before each attempt.

`record-sprint` is a Windows-only, opt-in command. It waits for the **next** UTC midnight, checks two independent NTP servers for workstation clock offset, reads the live all-time records, warms separate HTTPS connections for the beacon and each submission, and solves the two 36-bit curves concurrently on the CPU. Each recovered scalar is checked against the original derived public key. The command signs and verifies the handle-bound proof, saves it durably, then submits only if its offset-adjusted ready time plus a network margin is below that curve's all-time record. The site still decides the official result from actual arrival time; network jitter or another competitor can defeat an otherwise eligible attempt.

From the source checkout on the workstation, or from an extracted Windows release with the fixture path adjusted to a signed beacon file you copied there:

```powershell
./ecdlp.exe record-sprint --handle YOUR_HANDLE --check-readiness
./ecdlp.exe record-sprint --handle YOUR_HANDLE --dry-run-beacon fixtures/beacon-2026-12-08.json --out-dir sprint-rehearsal
./ecdlp.exe record-sprint --handle YOUR_HANDLE --out-dir sprint-live
```

The readiness check does no solving or submission. The rehearsal uses a historical signed beacon and makes **no network requests**; it saves two locally verified proofs. The live command needs to be running before 23:59:30 UTC, with the workstation awake and online. Its default four CPU threads per curve matched the small-curve workstation comparison. Keep other CPU-heavy jobs idle during the midnight attempt. There is no default handle and no background submission unless this explicit live command is running.

The live command prints and saves one `*-outcome.json` per curve in the selected output directory. `under-prior-record` means the site's receipt reported a time below the record fetched before midnight; check the live all-time leaderboard afterward to confirm that another competitor did not post a faster time first. `saved-after-record-deadline` means a valid proof was retained locally without submitting. `accepted-outside-record` means the site accepted an eligible attempt but its arrival time did not beat the previous record. `submission-unconfirmed` retains the proof and error for manual reconciliation; check the [daily leaderboard](https://ecdlp.live/api/leaderboard?scope=daily) before retrying the **same** proof. No re-signing occurs on retry.

The NTP correction does not change Windows system time. It measures remote-minus-local offsets from `time.google.com` and `time.windows.com` 30 seconds before the anchor and refuses to race if the sources disagree by more than 50 ms or if the workstation is more than two seconds off. The site's pre-beacon check remains authoritative. Record timing depends on beacon publication, network path, CPU load and other competitors; a successful rehearsal does not guarantee a record.

Post-v0.7.10 development prepares the fixed beacon-verification points before waiting for midnight and checks each signature with a joint pairing equation. Its [300 complete signed-solve measurements](benchmarks-2026-12-11-joint-beacon.md) record the observed timing change and all proof audits. The full incoming beacon checks remain in place.
