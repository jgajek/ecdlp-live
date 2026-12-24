# Windows Char3 sprint rehearsal, December 24, 2026

The new [recurring Windows runner](../../scripts/workstation-char3-sprint.ps1)
was staged separately on the RTX 4090 workstation with a pinned QPA candidate,
both verified public factor bases, the existing submitting daily configuration,
and an archived signed December 24 beacon. `-ValidateOnly` accepted the two
factor-base and generator-log hashes and computed the December 25 signed round
as 35117812. The candidate executable SHA-256 was
`903805592cb030c966cd1e1b027dd11d800cdc37bf3ade56c28439a906c68079`.

With `-DryRunBeacon` and `-DryRunDate 2026-12-24`, the runner completed
Char3-163 first in **12.895 s** of client compute at 16 CPU threads, then
Char3-97 in **2.911 s** at 16 threads. The two [saved](char3-163-35089012-jgajek.json)
[proofs](char3-97-35089012-jgajek.json) verify against the released binary
and match the original accepted #3936/#3935 target and signatures. The
[workstation log](char3-sprint.log) confirms that neither rehearsal proof was
submitted. A second run reused both saved proofs, reverified them without
recomputing, and still made no submission. The log and proof hashes are checked
by `scripts/audit_char3_sprint_2026_12_24.py`.

This validates the staged runner's historical solve and restart path. It does
not measure the live midnight beacon wait, network submission or site record
clock. The next live round will test those paths.
