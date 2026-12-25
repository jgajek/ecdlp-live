# December 25 UTC characteristic-three signed solves

The RTX 4090 workstation's i9-14900K used the native QPA backend and
precomputed public factor-base logs to complete both original signed daily
targets. The site accepted each proof and credited `jgajek` with daily first
blood. Both used the pinned v0.7.94 executable and 16 CPU threads.

| Curve | Complete local compute | Site clock | Accepted proof |
| --- | ---: | ---: | --- |
| `char3-163` | 24.156 s | 24.819 s | [#3961](https://ecdlp.live/proof/3961) |
| `char3-97` | 2.805 s | 28.542 s | [#3962](https://ecdlp.live/proof/3962) |

The site clock begins at midnight UTC and includes the order of attempts and
submission. This run launched `char3-163` first; its proof arrived at 00:00:25.
`char3-97` then completed and arrived at 00:00:29. The next sprint has
`char3-97` first; that ordering has not yet produced a live result. Public
factor-base construction is excluded from the local compute values. The
factor-base and generator-log hashes, executable identity, raw proof hashes,
receipts and public bundle hashes are pinned in [manifest.json](manifest.json).

Run the audit with a verifier-capable client:

```powershell
python scripts/audit_char3_daily.py --artifact docs/benchmarks/daily-2026-12-25 --binary target/release/ecdlp.exe
```

The audit checks each artifact hash, native proof verification, the saved
signed beacon, receipt, and the site's independent offline bundle. These are
two complete solves, not a median or a prediction of the next target.
